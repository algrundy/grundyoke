//! Saved presentations. A successful view_save receipt is the durable view.

use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, OptionalExtension, params};
use sact::{MAX_VIEW_ROWS, ViewCatalogArgs, ViewKind, ViewSaveArgs};
use serde_json::{Value, json};

pub(crate) fn save(db: &Connection, args: &ViewSaveArgs, run: i64, attempt: i64) -> Result<Value> {
    let title = args.title.trim();
    ensure!(
        !title.is_empty() && title.chars().count() <= 120,
        "view title must contain 1 to 120 characters"
    );
    let (rows, columns, digest, coverage): (u64, String, String, String) = db
        .query_row(
            "SELECT rows, columns, digest, coverage_note FROM query_results WHERE id=?1",
            [args.result],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .optional()?
        .with_context(|| format!("no saved result {}", args.result))?;
    ensure!(
        (1..=MAX_VIEW_ROWS).contains(&rows),
        "a view requires 1 to {MAX_VIEW_ROWS} rows; save a bounded result with dataset_query"
    );
    let columns: Vec<Value> = serde_json::from_str(&columns)?;
    let column = |name: &str| {
        columns
            .iter()
            .find(|column| column["name"].as_str() == Some(name))
            .with_context(|| format!("saved result {} has no column {name:?}", args.result))
    };
    let spec = match args.kind {
        ViewKind::Bar => {
            ensure!(
                args.source.is_none() && args.target.is_none() && args.detail.is_none(),
                "bar charts take label and value columns"
            );
            let label = args
                .label
                .as_deref()
                .context("a bar chart needs a label column")?;
            let value = args
                .value
                .as_deref()
                .context("a bar chart needs a numeric value column")?;
            column(label)?;
            let kind = column(value)?["sql_type"]
                .as_str()
                .context("saved result column has no SQL type")?;
            let base = kind.split('(').next().unwrap_or(kind);
            ensure!(
                base.ends_with("INT") || matches!(base, "DECIMAL" | "FLOAT" | "DOUBLE" | "REAL"),
                "the bar value column must be numeric, found {kind}"
            );
            json!({"kind": "bar", "label": label, "value": value})
        }
        ViewKind::Connections => {
            ensure!(
                args.label.is_none() && args.value.is_none(),
                "connection graphs take source, target, and optional detail columns"
            );
            let source = args
                .source
                .as_deref()
                .context("a connection graph needs a source column")?;
            let target = args
                .target
                .as_deref()
                .context("a connection graph needs a target column")?;
            column(source)?;
            column(target)?;
            if let Some(detail) = &args.detail {
                column(detail)?;
            }
            json!({"kind": "connections", "source": source, "target": target, "detail": args.detail})
        }
    };
    Ok(json!({
        "view_id": attempt,
        "run_id": run,
        "title": title,
        "spec": spec,
        "result_id": args.result,
        "digest": digest,
        "rows": rows,
        "coverage_note": coverage,
    }))
}

pub(crate) fn catalog(db: &Connection, args: &ViewCatalogArgs) -> Result<Value> {
    const PAGE_SIZE: usize = 25;
    if let Some(id) = args.view {
        ensure!(
            id > 0 && args.before.is_none(),
            "supply a positive view ID without before"
        );
        let output: String = db
            .query_row(
                "SELECT json_extract(output, '$.result') FROM attempts
                 WHERE id=?1 AND capability='view_save' AND status='completed'",
                [id],
                |row| row.get(0),
            )
            .optional()?
            .with_context(|| format!("no saved view {id}"))?;
        return Ok(serde_json::from_str(&output)?);
    }
    let mut statement = db.prepare(
        "SELECT json_extract(output, '$.result') FROM attempts
         WHERE capability='view_save' AND status='completed' AND (?1 IS NULL OR id<?1)
         ORDER BY id DESC LIMIT ?2",
    )?;
    let mut views = statement
        .query_map(params![args.before, PAGE_SIZE + 1], |row| {
            row.get::<_, String>(0)
        })?
        .map(|row| Ok(serde_json::from_str::<Value>(&row?)?))
        .collect::<Result<Vec<_>>>()?;
    let next_before = if views.len() > PAGE_SIZE {
        views.pop();
        views.last().and_then(|view| view["view_id"].as_i64())
    } else {
        None
    };
    Ok(json!({"views": views, "next_before": next_before}))
}
