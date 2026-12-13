//! Confines a statement to the selected source.
//!
//! DuckDB's own parser (`json_serialize_sql`) produces the statement tree,
//! so this module never parses SQL text itself. It accepts exactly one
//! query whose every table reference is unqualified and names either the
//! stable relation or a CTE that is in scope where it is used. Its aim is to
//! admit all of DuckDB's query grammar that cannot reach outside the source,
//! so the caller chooses how to query:
//!
//! - Type descriptions (`*_TYPE_INFO`) and UNPIVOT are walked like any node.
//! - The pure table functions in [`TABLE_FUNCTIONS`] are allowed, and their
//!   arguments are checked like any expression. Every other table function
//!   (`read_csv`, `read_parquet`, `query`, `duckdb_tables`, ...) is refused,
//!   because it can name files or tables by string.
//! - `DESCRIBE` and `SUMMARIZE`, time travel, and any node type this module
//!   does not recognize are refused. The PIVOT statement cannot be
//!   serialized, so it is refused before this check; conditional aggregation
//!   does the same work.
//!
//! Failing closed on unknown nodes means a newer DuckDB may refuse a
//! statement it could run; it never admits one this module did not check.
//!
//! The executor attaches the analytical database under a catalog that is not
//! on the search path, so an unqualified name can resolve only to the
//! relation, a CTE, or a system view. Qualified names are refused here, and
//! external access is disabled and locked there.
//!
//! CTE scoping follows DuckDB (verified on 1.5.3): a CTE is visible to the
//! CTEs declared after it in the same `WITH`, to the statement body, and to
//! nested subqueries. It is not visible to its own body unless it is
//! recursive, nor to an earlier sibling. In `WITH a AS (SELECT * FROM b),
//! b AS (...)`, DuckDB resolves `b` inside `a` to the catalog, so this module
//! refuses it.

use serde_json::{Map, Value};

const QUERY_NODES: [&str; 4] = [
    "SELECT_NODE",
    "SET_OPERATION_NODE",
    "RECURSIVE_CTE_NODE",
    "CTE_NODE",
];

/// Table functions that compute rows from their arguments alone.
pub(super) const TABLE_FUNCTIONS: [&str; 3] = ["unnest", "generate_series", "range"];

/// Node types that hold only other nodes or expressions.
const STRUCTURAL: [&str; 12] = [
    "JOIN",
    "SUBQUERY",
    "EMPTY",
    "EXPRESSION_LIST",
    "ORDER_MODIFIER",
    "LIMIT_MODIFIER",
    "LIMIT_PERCENT_MODIFIER",
    "DISTINCT_MODIFIER",
    "ORDER_DEFAULT",
    "ASCENDING",
    "DESCENDING",
    // UNPIVOT: its source is an ordinary table reference, walked below.
    "PIVOT",
];

/// Checks the output of `json_serialize_sql`. The error names what was
/// refused and what to do instead.
pub(super) fn check(serialized: &Value, relation: &str) -> Result<(), String> {
    if serialized["error"] == Value::Bool(true) {
        let message = serialized["error_message"].as_str().unwrap_or("unknown");
        return Err(if serialized["error_type"] == "not implemented" {
            "only a read-only query is allowed (SELECT, FROM-first, VALUES, or UNPIVOT). The PIVOT statement is not available; use conditional aggregation such as sum(x) FILTER (WHERE k = 'a')".to_owned()
        } else {
            message.to_owned()
        });
    }
    let statements = serialized["statements"]
        .as_array()
        .ok_or("DuckDB returned no statement tree")?;
    if statements.len() != 1 {
        return Err(format!(
            "submit exactly one query, not {}",
            statements.len()
        ));
    }
    walk(&statements[0], &[], relation)
}

fn walk(value: &Value, scope: &[String], relation: &str) -> Result<(), String> {
    match value {
        Value::Array(items) => items
            .iter()
            .try_for_each(|item| walk(item, scope, relation)),
        Value::Object(map) if map.contains_key("class") => children(map, scope, relation, None),
        Value::Object(map) => match map.get("type").and_then(Value::as_str) {
            Some(kind) if QUERY_NODES.contains(&kind) => query_node(map, kind, scope, relation),
            Some("BASE_TABLE") => table(map, scope, relation),
            Some("TABLE_FUNCTION") => table_function(map, scope, relation),
            Some("SHOW_REF") => Err(
                "DESCRIBE and SUMMARIZE are not allowed; dataset_catalog lists the columns"
                    .to_owned(),
            ),
            Some(kind) if STRUCTURAL.contains(&kind) || kind.ends_with("_TYPE_INFO") => {
                children(map, scope, relation, None)
            }
            Some(kind) => Err(format!("{kind} is not allowed in a dataset query")),
            None => children(map, scope, relation, None),
        },
        _ => Ok(()),
    }
}

fn children(
    map: &Map<String, Value>,
    scope: &[String],
    relation: &str,
    skip: Option<&str>,
) -> Result<(), String> {
    map.iter()
        .filter(|(key, _)| Some(key.as_str()) != skip)
        .try_for_each(|(_, child)| walk(child, scope, relation))
}

fn query_node(
    map: &Map<String, Value>,
    kind: &str,
    scope: &[String],
    relation: &str,
) -> Result<(), String> {
    let mut inner = scope.to_vec();
    if kind == "RECURSIVE_CTE_NODE" {
        // The recursive term reads the CTE being defined.
        if let Some(name) = map.get("cte_name").and_then(Value::as_str) {
            inner.push(name.to_ascii_lowercase());
        }
    }
    if let Some(entries) = map
        .get("cte_map")
        .and_then(|ctes| ctes.get("map"))
        .and_then(Value::as_array)
    {
        for entry in entries {
            let name = entry["key"]
                .as_str()
                .ok_or("a CTE has no name in DuckDB's statement tree")?;
            // The body sees only earlier CTEs; the name is visible after it.
            walk(&entry["value"], &inner, relation)?;
            inner.push(name.to_ascii_lowercase());
        }
    }
    children(map, &inner, relation, Some("cte_map"))
}

fn table(map: &Map<String, Value>, scope: &[String], relation: &str) -> Result<(), String> {
    let text = |key: &str| map.get(key).and_then(Value::as_str).unwrap_or_default();
    let name = text("table_name");
    let qualified = [text("catalog_name"), text("schema_name"), name]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(".");
    if !text("catalog_name").is_empty() || !text("schema_name").is_empty() {
        return Err(format!(
            "{qualified} is outside the selected source; read the relation {relation}"
        ));
    }
    if !map.get("at_clause").is_none_or(Value::is_null) {
        return Err("time travel (AT) is not allowed".to_owned());
    }
    let lower = name.to_ascii_lowercase();
    if lower == relation || scope.contains(&lower) {
        Ok(())
    } else {
        Err(format!(
            "{name} is not the selected source; read the relation {relation}"
        ))
    }
}

fn table_function(
    map: &Map<String, Value>,
    scope: &[String],
    relation: &str,
) -> Result<(), String> {
    let function = &map["function"];
    let name = function["function_name"].as_str().unwrap_or_default();
    let schema = function["schema"].as_str().unwrap_or_default();
    let catalog = function["catalog"].as_str().unwrap_or_default();
    if !schema.is_empty() || !catalog.is_empty() || !TABLE_FUNCTIONS.contains(&name) {
        return Err(format!(
            "{name} is not allowed: a query reads only the relation {relation}, and the table functions {}",
            TABLE_FUNCTIONS.join(", ")
        ));
    }
    children(map, scope, relation, None)
}
