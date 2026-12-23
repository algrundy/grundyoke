//! Discovery isolation between threads (decision 0018 §4), exercised through
//! the same `Coordinator` calls Wallace's MCP tools make.
//!
//! One state holds two threads, each with saved results, views, and a saved
//! query, plus unthreaded work an operator recorded before threads. Results
//! are made by real `dataset_query` calls over a published revision, and one
//! view by the human summary path, so ownership is followed through the
//! saving attempt's run exactly as in production.

use std::collections::BTreeSet;
use std::sync::Arc;

use anyhow::Result;
use sact::{Capability, Operation, TableDefinition};
use serde_json::{Value, json};

use crate::datasets::{self, Publication};
use crate::{Actor, Coordinator, Prompt, Run};

const COUNTS: &str = "SELECT NAME AS label, count(*) AS n FROM dataset GROUP BY ALL ORDER BY ALL";

pub(crate) fn open(state: &std::path::Path) -> Result<Arc<Coordinator>> {
    Ok(Arc::new(Coordinator::open(
        state,
        "missing.wasm".into(),
        1024,
        crate::HostConfig {
            execution_slots: 1,
            compiled_cache_bytes: 1,
            max_input_bytes: 1024,
            limits: crate::DEFAULT_LIMITS,
        },
    )?))
}

fn wallace(c: &Coordinator, thread: i64, prompt: &str) -> Result<Run> {
    Ok(c.begin_prompt(
        Actor::Wallace,
        prompt,
        false,
        &Prompt {
            thread: Some(thread),
            model: Some("test"),
            preamble: "fixed",
            rerun_of: None,
        },
    )?
    .0)
}

/// Publishes a three-row reference revision through CPM's publication path.
pub(crate) fn publish(c: &Coordinator, run: &Run) -> Result<i64> {
    let mut db = c.lock()?;
    db.execute(
        "INSERT INTO attempts(run_id, capability, version, arguments, effect) VALUES(?1, 'publish_table', '0', '{}', 'write_dataset')",
        [run.id],
    )?;
    let attempt = db.last_insert_rowid();
    let definition: TableDefinition = serde_json::from_value(json!({
        "name": "committees",
        "fields": [
            {"name": "ID", "type": "text", "max_length": 3, "required": true},
            {"name": "NAME", "type": "text", "max_length": 10, "required": false}
        ],
        "key": "ID"
    }))?;
    let tx = db.transaction()?;
    let (id, _, _) = datasets::record_check(
        &tx,
        &definition,
        attempt,
        "human",
        &json!({}),
        &json!({}),
        true,
    )?;
    let definition = datasets::definition(&tx, id)?;
    let publication = Publication {
        definition: &definition,
        scope: "1980".to_owned(),
        source_sha256: &"a".repeat(64),
        source_url: "test",
        member: "cm.txt",
        normalizer: "test-normalizer",
        limit: None,
        operation: Operation::Append,
        actor: "human",
        full_granted: true,
        attempt,
    };
    let authorized = datasets::authorize(&publication)?;
    let receipt = datasets::publish(&tx, &c.state, &publication, authorized, |visit| {
        for (line, record) in ["C01|Alpha", "C02|Beta", "C03|Alpha"].iter().enumerate() {
            visit(
                line as u64 + 1,
                record.split('|').map(str::to_owned).collect(),
            )?;
        }
        Ok(3)
    })?;
    tx.commit()?;
    Ok(receipt["revision_id"].as_i64().expect("a revision ID"))
}

/// Saves the counts of `revision` and returns (result ID, attempt ID).
async fn save(c: &Arc<Coordinator>, run: &Run, revision: i64) -> Result<(i64, i64)> {
    let out = c
        .query_dataset(
            run,
            json!({"revision": revision, "sql": COUNTS, "save": true}),
        )
        .await?;
    Ok((
        out["result"]["saved"]["result_id"]
            .as_i64()
            .expect("a result ID"),
        out["attempt_id"].as_i64().expect("an attempt ID"),
    ))
}

fn view(c: &Coordinator, run: &Run, result: i64) -> Result<i64> {
    let out = c.call(
        run,
        Capability::ViewSave,
        json!({"title": "counts", "result": result, "kind": "bar", "label": "label", "value": "n"}),
    )?;
    Ok(out["result"]["view_id"].as_i64().expect("a view ID"))
}

/// Every result ID a run's `dataset_catalog` lists, paging by `offset`, and
/// every revision ID it lists on the first page.
fn listed_results(c: &Coordinator, run: &Run) -> Result<(BTreeSet<i64>, Vec<usize>, Value)> {
    let (mut ids, mut pages, mut offset) = (BTreeSet::new(), Vec::new(), 0);
    let mut first = Value::Null;
    loop {
        let out =
            c.call(run, Capability::DatasetCatalog, json!({"offset": offset}))?["result"].take();
        let page = out["results"].as_array().expect("results").clone();
        if first.is_null() {
            first = out;
        }
        if page.is_empty() {
            return Ok((ids, pages, first));
        }
        pages.push(page.len());
        for result in &page {
            assert!(
                ids.insert(result["result_id"].as_i64().unwrap()),
                "listed twice"
            );
        }
        offset += page.len();
    }
}

/// Every view ID a `view_catalog` caller lists, following `next_before`.
fn listed_views(call: impl Fn(Value) -> Result<Value>) -> Result<(BTreeSet<i64>, Vec<usize>)> {
    let (mut ids, mut pages, mut before) = (BTreeSet::new(), Vec::new(), Value::Null);
    loop {
        let out = call(json!({"before": before}))?;
        let page = out["views"].as_array().expect("views");
        pages.push(page.len());
        for view in page {
            assert!(
                ids.insert(view["view_id"].as_i64().unwrap()),
                "listed twice"
            );
        }
        before = out["next_before"].clone();
        if before.is_null() {
            return Ok((ids, pages));
        }
    }
}

#[tokio::test]
async fn catalogs_list_only_the_active_threads_saved_work() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let state = dir.path();
    let profile = serde_json::from_value(json!({"model": "test"}))?;
    let (a, b) = (1, 2);
    crate::thread_new(state, &profile)?;
    crate::thread_new(state, &profile)?;
    // A human summary of thread A: the first attempt fails (no runs yet), the
    // second saves a result and a view whose owning run is in thread A.
    let chart = serde_json::from_value(json!({"chart": "status"}))?;
    assert!(crate::thread_save_view(state, a, &chart).is_err());
    let summary = crate::thread_save_view(state, a, &chart)?;
    let summary_result = summary["result_id"].as_i64().unwrap();
    let summary_view = summary["view_id"].as_i64().unwrap();

    let c = open(state)?;
    // Unthreaded work, as an operator recorded it before threads.
    let legacy = c.begin(Actor::Human, "legacy", true)?;
    let revision = publish(&c, &legacy)?;
    let (legacy_result, legacy_attempt) = save(&c, &legacy, revision).await?;
    let legacy_view = view(&c, &legacy, legacy_result)?;
    c.call(
        &legacy,
        Capability::QuerySave,
        json!({"attempt": legacy_attempt, "name": "counts"}),
    )?;
    c.finish(&legacy, true, "done")?;

    // Interleave the two threads so a filter applied after paging would mix them.
    let run_a = wallace(&c, a, "count names in A")?;
    let run_b = wallace(&c, b, "count names in B")?;
    let (mut results_a, mut results_b) = (BTreeSet::from([summary_result]), BTreeSet::new());
    let (mut attempt_a, mut attempt_b) = (0, 0);
    for _ in 0..21 {
        let (result, attempt) = save(&c, &run_a, revision).await?;
        results_a.insert(result);
        attempt_a = attempt;
        let (result, attempt) = save(&c, &run_b, revision).await?;
        results_b.insert(result);
        attempt_b = attempt;
    }
    let (mut views_a, mut views_b) = (BTreeSet::from([summary_view]), BTreeSet::new());
    let (latest_a, latest_b) = (*results_a.last().unwrap(), *results_b.last().unwrap());
    for _ in 0..26 {
        views_a.insert(view(&c, &run_a, latest_a)?);
        views_b.insert(view(&c, &run_b, latest_b)?);
    }
    let saved_a = c.call(
        &run_a,
        Capability::QuerySave,
        json!({"attempt": attempt_a, "name": "counts"}),
    )?;
    let saved_b = c.call(
        &run_b,
        Capability::QuerySave,
        json!({"attempt": attempt_b, "name": "counts"}),
    )?;

    // dataset_catalog: each thread lists exactly its own results, filtered
    // before paging, and the shared revision.
    for (run, own, thread, saved) in [
        (&run_a, &results_a, a, &saved_a),
        (&run_b, &results_b, b, &saved_b),
    ] {
        let (ids, pages, first) = listed_results(&c, run)?;
        assert_eq!(&ids, own);
        assert_eq!(pages[0], 20, "a full first page of this thread's work");
        assert_eq!(first["revisions"][0]["revision_id"], revision);
        assert_eq!(first["scope"]["thread_id"], thread);
        let queries = first["saved_queries"].as_array().unwrap();
        assert_eq!(queries.len(), 1);
        assert_eq!(
            queries[0]["saved_query_id"],
            saved["result"]["saved_query_id"]
        );
    }

    // view_catalog: lists and cursors stay inside the thread.
    let (ids, pages) =
        listed_views(|args| Ok(c.call(&run_a, Capability::ViewCatalog, args)?["result"].take()))?;
    assert_eq!((ids, pages), (views_a.clone(), vec![25, 2]));
    let (ids, _) =
        listed_views(|args| Ok(c.call(&run_b, Capability::ViewCatalog, args)?["result"].take()))?;
    assert_eq!(ids, views_b);
    assert!(
        c.call(&run_a, Capability::ViewCatalog, json!({"thread": b}))
            .is_err()
    );
    for other in [*views_b.first().unwrap(), legacy_view] {
        let error = c
            .call(&run_a, Capability::ViewCatalog, json!({"view": other}))
            .unwrap_err();
        assert!(format!("{error:#}").contains(&format!("no saved view {other}")));
    }
    c.call(
        &run_a,
        Capability::ViewCatalog,
        json!({"view": summary_view}),
    )?;

    // Saved queries: a name resolves within the thread, and another thread's
    // attempt cannot be saved.
    let rerun = c
        .query_dataset(
            &run_a,
            json!({"revision": revision, "saved_query": "counts"}),
        )
        .await?;
    assert_eq!(
        rerun["result"]["query"]["saved_query"]["saved_query_id"],
        saved_a["result"]["saved_query_id"]
    );
    let error = c
        .call(
            &run_a,
            Capability::QuerySave,
            json!({"attempt": attempt_b, "name": "stolen"}),
        )
        .unwrap_err();
    assert!(format!("{error:#}").contains("in this thread"));

    // Existing run scoping is unchanged.
    assert!(
        c.call(&run_a, Capability::RunList, json!({"thread": b}))
            .is_err()
    );
    assert!(
        c.call(&run_a, Capability::RunInspect, json!({"run": run_b.id}))
            .is_err()
    );

    // Operators are not scoped: every thread's work and the unthreaded work.
    let operator = c.begin(Actor::McpClient, "inspect", false)?;
    let (all, _, _) = listed_results(&c, &operator)?;
    let expected: BTreeSet<i64> = results_a
        .iter()
        .chain(&results_b)
        .copied()
        .chain([legacy_result])
        .collect();
    assert!(all.is_superset(&expected));
    let (grouped, _) = listed_views(|args| {
        let mut args = args;
        args["thread"] = json!(a);
        crate::observe(state, "view_catalog", args)
    })?;
    assert_eq!(
        grouped, views_a,
        "the desktop's per-thread grouping is unchanged"
    );
    let (every, _) = listed_views(|args| crate::observe(state, "view_catalog", args))?;
    assert!(every.contains(&legacy_view) && every.contains(views_b.first().unwrap()));
    crate::observe(state, "dataset_catalog", json!({"result": legacy_result}))?;
    c.finish(&operator, true, "done")?;
    Ok(())
}

/// Decision 0018 §4: "Another thread's result is used only when its ID is
/// given explicitly." That exception is tested apart from discovery. It
/// covers results only: views are not opened across threads.
#[tokio::test]
async fn an_explicit_result_id_from_another_thread_is_usable() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let state = dir.path();
    let profile = serde_json::from_value(json!({"model": "test"}))?;
    crate::thread_new(state, &profile)?;
    crate::thread_new(state, &profile)?;
    let c = open(state)?;
    let legacy = c.begin(Actor::Human, "legacy", true)?;
    let revision = publish(&c, &legacy)?;
    let (unthreaded, _) = save(&c, &legacy, revision).await?;
    c.finish(&legacy, true, "done")?;
    let run_b = wallace(&c, 2, "B")?;
    let (foreign, _) = save(&c, &run_b, revision).await?;
    c.finish(&run_b, true, "done")?;

    let run_a = wallace(&c, 1, "A")?;
    for result in [foreign, unthreaded] {
        let detail = c.call(
            &run_a,
            Capability::DatasetCatalog,
            json!({"result": result}),
        )?;
        assert_eq!(detail["result"]["saved_result"]["result_id"], result);
        let page = c.call(&run_a, Capability::ResultPage, json!({"result": result}))?;
        assert_eq!(page["result"]["rows_total"], 2);
        let read = c
            .query_dataset(
                &run_a,
                json!({"result": result, "sql": "SELECT count(*) AS k FROM dataset"}),
            )
            .await?;
        assert_eq!(read["result"]["rows"][0][0], 2);
        // A view over it is this thread's view, and still pins the result.
        let id = view(&c, &run_a, result)?;
        let opened = c.call(&run_a, Capability::ViewCatalog, json!({"view": id}))?;
        assert_eq!(opened["result"]["result_id"], result);
    }
    // Using the ID does not make it discoverable.
    let listed = c.call(&run_a, Capability::DatasetCatalog, json!({}))?;
    assert_eq!(listed["result"]["results"], json!([]));
    Ok(())
}
