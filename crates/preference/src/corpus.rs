//! A read-only view of a Parquet trace corpus, read in place by an in-memory DuckDB.
//!
//! No DuckDB file is created. Each `Corpus` holds a private in-memory
//! connection with one temp view, `trace`, defined over
//! `read_parquet(<glob>, union_by_name = true)`. With `union_by_name`, batch
//! files whose columns are in a different order (or that were written by an
//! older sim that lacks an optional column) still line up by name.

use std::collections::BTreeMap;

use duckdb::types::Value;
use duckdb::{Connection, params_from_iter};
use time::OffsetDateTime;

use crate::{Error, Posterior, PosteriorConfig, Result, State, Verdict};

/// The trace columns, in schema order. The corpus must provide all of them.
const COLUMNS: &str = "run_id, seq, from_tool, from_outcome, to_tool, observed_at, run_verdict, run_cost, model_id, env_id, seed";

const MICROS_PER_DAY: f64 = 86_400_000_000.0;

pub struct Corpus {
    conn: Connection,
    glob: String,
}

impl Corpus {
    /// Binds the Parquet files that match `glob`, which can be a path, a
    /// glob, or anything else `read_parquet` accepts. Fails if no file
    /// matches, if a schema column is missing, or if any row has a NULL
    /// `model_id`, `to_tool` or `observed_at`.
    pub fn open(glob: &str) -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        let literal = format!("'{}'", glob.replace('\'', "''"));
        conn.execute_batch(&format!(
            "CREATE TEMP VIEW trace AS SELECT * FROM read_parquet({literal}, union_by_name = true)"
        ))?;
        // DuckDB raises a binder error here if a column is missing.
        conn.prepare(&format!("SELECT {COLUMNS} FROM trace LIMIT 0"))?
            .execute([])?;

        let nulls: [i64; 3] = conn.query_row(
            "SELECT count(*) FILTER (WHERE model_id IS NULL),
                    count(*) FILTER (WHERE to_tool IS NULL),
                    count(*) FILTER (WHERE observed_at IS NULL)
             FROM trace",
            [],
            |r| Ok([r.get(0)?, r.get(1)?, r.get(2)?]),
        )?;
        for (column, rows) in ["model_id", "to_tool", "observed_at"]
            .into_iter()
            .zip(nulls)
        {
            if rows > 0 {
                return Err(Error::NullRequired {
                    column,
                    rows: rows as u64,
                });
            }
        }
        Ok(Corpus {
            conn,
            glob: glob.to_owned(),
        })
    }

    pub fn glob(&self) -> &str {
        &self.glob
    }

    /// The posterior for one model: `config.model_id`, and nothing else.
    pub fn posterior(&self, state: &State, config: &PosteriorConfig) -> Result<Posterior> {
        self.compute(state, config, std::slice::from_ref(&config.model_id))
    }

    /// Pools `config.model_id` with the models listed in `also`, treating
    /// them as one model. Use it only when it is known that these models
    /// behave alike. A pooled posterior describes none of its models if they
    /// differ.
    pub fn posterior_pooled(
        &self,
        state: &State,
        config: &PosteriorConfig,
        also: &[String],
    ) -> Result<Posterior> {
        let mut models = vec![config.model_id.clone()];
        models.extend(also.iter().filter(|m| **m != config.model_id).cloned());
        self.compute(state, config, &models)
    }

    fn compute(
        &self,
        state: &State,
        config: &PosteriorConfig,
        models: &[String],
    ) -> Result<Posterior> {
        config.validate()?;

        // Parameters are positional, so they are pushed in the order in which
        // their `?` appears in the SQL.
        let mut params: Vec<Value> = Vec::new();
        let mut weight = String::from("pow(?, (? - epoch_us(observed_at)) / ?)");
        params.extend([
            Value::Double(config.decay),
            Value::BigInt(config.now_us()),
            Value::Double(MICROS_PER_DAY),
        ]);
        if config.lambda != 0.0 {
            weight.push_str(" * pow(1.0 / run_cost, ?)");
            params.push(Value::Double(config.lambda));
        }

        let opt = |s: Option<&str>| s.map_or(Value::Null, |s| Value::Text(s.to_owned()));
        let mut filter = String::from(
            "from_tool IS NOT DISTINCT FROM ? AND from_outcome IS NOT DISTINCT FROM ? AND run_verdict = ?",
        );
        params.push(opt(state.from_tool.as_deref()));
        params.push(opt(state.from_outcome.map(|o| o.as_str())));
        params.push(Value::Text(Verdict::Success.as_str().to_owned()));

        filter.push_str(&format!(
            " AND model_id IN ({})",
            vec!["?"; models.len()].join(", ")
        ));
        params.extend(models.iter().map(|m| Value::Text(m.clone())));

        if let Some(env) = &config.env_id {
            filter.push_str(" AND env_id = ?");
            params.push(Value::Text(env.clone()));
        }
        filter.push_str(" AND epoch_us(observed_at) <= ?");
        params.push(Value::BigInt(config.now_us()));

        let sql = format!(
            "SELECT to_tool,
                    sum({weight})::DOUBLE,
                    count(*) FILTER (WHERE run_cost IS NULL OR run_cost <= 0)
             FROM trace WHERE {filter}
             GROUP BY to_tool"
        );

        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(params_from_iter(params), |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, f64>(1)?,
                r.get::<_, i64>(2)?,
            ))
        })?;

        let mut observed = BTreeMap::new();
        let mut bad_cost = 0;
        for row in rows {
            let (tool, w, bad) = row?;
            bad_cost += bad;
            observed.insert(tool, w);
        }
        if config.lambda != 0.0 && bad_cost > 0 {
            return Err(Error::InvalidRunCost {
                lambda: config.lambda,
                rows: bad_cost as u64,
            });
        }
        Ok(config.assemble(observed))
    }

    /// Every distinct `to_tool` the model has ever been seen to call, with
    /// any verdict, sorted. `preference-inspect` uses this when no tool list
    /// is given. A caller that knows the real tool set should pass that
    /// instead.
    pub fn tools(&self, model_id: &str) -> Result<Vec<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT DISTINCT to_tool FROM trace WHERE model_id = ? ORDER BY to_tool")?;
        let tools = stmt
            .query_map([model_id], |r| r.get(0))?
            .collect::<duckdb::Result<_>>()?;
        Ok(tools)
    }

    /// The model's latest `observed_at`, or `None` if the model has no rows.
    pub fn latest_observation(&self, model_id: &str) -> Result<Option<OffsetDateTime>> {
        let us: Option<i64> = self.conn.query_row(
            "SELECT max(epoch_us(observed_at)) FROM trace WHERE model_id = ?",
            [model_id],
            |r| r.get(0),
        )?;
        Ok(us.map(|us| {
            OffsetDateTime::from_unix_timestamp_nanos(us as i128 * 1_000)
                .expect("DuckDB timestamps are in range")
        }))
    }

    /// The distinct `model_id` values in the corpus, sorted.
    pub fn models(&self) -> Result<Vec<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT DISTINCT model_id FROM trace ORDER BY model_id")?;
        let models = stmt
            .query_map([], |r| r.get(0))?
            .collect::<duckdb::Result<_>>()?;
        Ok(models)
    }
}
