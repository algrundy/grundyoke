//! Threads, profiles, and prompt-run admission (decision 0018, slice 1).
//!
//! A **prompt run** is one prompt and the run that answers it. It records the
//! prompt (`runs.objective`), its thread, the profile it was admitted under,
//! the model it ran on, and the digest of Wallace's preamble. A **thread** is
//! a circuit of prompt runs, ordered over time. Its title, labels, and
//! profile are read from append-only `thread_events`, so the thread's history
//! shows what was true when each prompt run started (invariant 12).
//!
//! Entry points:
//!
//! - [`admit`], called by `Coordinator::begin_prompt` inside the writer, records
//!   a prompt run, creating its thread when none is given.
//! - [`thread_new`] and [`thread_change`] are human operations. They take the
//!   state directory's writer lock briefly, as `cpm::recover` does, and fail
//!   with the usual "another Grundyoke process" error while a run is active.
//! - [`thread_list`] and [`thread_inspect`] are read-only. They never take the
//!   writer lock. Analytics are computed here, not in a client, so every
//!   surface reports the same numbers from the same records.
//!
//! Context and notes live in `memory.rs`. Discovery isolation (decision 0018
//! §4) is [`discovery_scope`] and [`made_in`], applied by `dataset_catalog`,
//! `view_catalog`, `query_save`, and saved-query resolution. Thread
//! membership grants no permission.

use std::path::Path;

use anyhow::{Context, Result, bail, ensure};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use sact::thread::{MAX_LABELS_PER_CHANGE, clean_label, clean_title};
use sact::{
    DEFAULT_THREAD_LIST, DEFAULT_THREAD_RUNS, MAX_THREAD_LIST, MAX_THREAD_RUNS, Profile,
    ThreadChangeArgs, ThreadInspectArgs, ThreadListArgs, ThreadNewArgs,
};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

/// Threads are created and changed only by humans (invariant 13).
const HUMAN: &str = "human";
const PROMPT_CHARS: usize = 300;
const ANSWER_CHARS: usize = 600;
const MAX_HISTORY: i64 = 500;

/// Columns `runs` gained with threads, for states created before them.
const RUN_COLUMNS: [(&str, &str); 5] = [
    ("thread_id", "INTEGER REFERENCES threads(id)"),
    ("profile_sha256", "TEXT REFERENCES profiles(sha256)"),
    ("model", "TEXT"),
    ("model_override", "INTEGER"),
    ("preamble_sha256", "TEXT REFERENCES preambles(sha256)"),
];

/// Adds the prompt-run columns to an older `runs` table, then the index and
/// the trigger that keep a run in its thread.
pub(crate) fn migrate(db: &Connection) -> Result<()> {
    for (column, definition) in RUN_COLUMNS {
        if !has_column(db, column)? {
            db.execute_batch(&format!(
                "ALTER TABLE runs ADD COLUMN {column} {definition}"
            ))?;
        }
    }
    db.execute_batch(
        "CREATE INDEX IF NOT EXISTS runs_by_thread ON runs(thread_id, id);
         CREATE TRIGGER IF NOT EXISTS runs_stay_in_their_thread
         BEFORE UPDATE OF thread_id, profile_sha256, model, model_override, preamble_sha256 ON runs
         WHEN OLD.thread_id IS NOT NEW.thread_id OR OLD.profile_sha256 IS NOT NEW.profile_sha256
           OR OLD.model IS NOT NEW.model OR OLD.model_override IS NOT NEW.model_override
           OR OLD.preamble_sha256 IS NOT NEW.preamble_sha256
         BEGIN SELECT RAISE(ABORT, 'a prompt run keeps its thread and admission record'); END;",
    )?;
    Ok(())
}

fn has_column(db: &Connection, column: &str) -> Result<bool> {
    Ok(db.query_row(
        "SELECT count(*) > 0 FROM pragma_table_info('runs') WHERE name = ?1",
        [column],
        |row| row.get(0),
    )?)
}

/// Whether this state records prompt runs. A read-only observer may open a
/// state that no writer has migrated yet; it then reports every run as
/// unthreaded rather than failing.
pub(crate) fn migrated(db: &Connection) -> Result<bool> {
    has_column(db, "thread_id")
}

/// The thread whose saved work a run may discover (decision 0018 §4).
///
/// A Wallace run discovers only the saved results, views, and saved queries
/// made in its own thread. `None` means discovery is not scoped: operator
/// runs (`human`, `mcp_client`) and the read-only observer are not in a
/// thread and see every thread's work and the unthreaded work recorded
/// before threads. Every Wallace prompt run is admitted into a thread, so a
/// Wallace run without one is refused rather than shown everything.
pub(crate) fn discovery_scope(
    db: &Connection,
    run: i64,
    actor: crate::Actor,
) -> Result<Option<i64>> {
    if !matches!(actor, crate::Actor::Wallace) {
        return Ok(None);
    }
    let thread: Option<i64> =
        db.query_row("SELECT thread_id FROM runs WHERE id=?1", [run], |row| {
            row.get(0)
        })?;
    thread
        .map(Some)
        .context("a Wallace run without a thread cannot discover saved work")
}

/// An SQL condition: the attempt in `attempt_column` belongs to a run of
/// `scope`'s thread. Saved work belongs to the thread of the run whose
/// attempt saved it, including a human summary run's `view_save`. With no
/// scope the condition is always true, so a state that predates threads
/// still lists everything to an operator. The thread is an integer, so it
/// is written into the statement directly.
pub(crate) fn made_in(attempt_column: &str, scope: Option<i64>) -> String {
    match scope {
        None => "1".to_owned(),
        Some(thread) => format!(
            "{attempt_column} IN (SELECT scoped.id FROM attempts scoped
                 JOIN runs owner ON owner.id=scoped.run_id WHERE owner.thread_id={thread})"
        ),
    }
}

/// What a submitter asks for when it starts a prompt run.
pub struct Prompt<'a> {
    /// The thread to run in. `None` creates a thread for this prompt.
    pub thread: Option<i64>,
    pub rerun_of: Option<i64>,
    /// A model. Without a thread it becomes the new thread's profile; with a
    /// thread it overrides the thread profile's model for this run only.
    pub model: Option<&'a str>,
    /// Wallace's fixed instructions, recorded by digest.
    pub preamble: &'a str,
}

/// What a prompt run was admitted under.
#[derive(Debug, Clone)]
pub struct Admission {
    pub thread: i64,
    pub thread_created: bool,
    pub objective: String,
    pub context: String,
    pub temperament: sact::thread::Temperament,
    pub profile_sha256: String,
    pub model: String,
    pub model_override: bool,
    pub preamble_sha256: String,
}

/// Records a prompt run in `tx` and returns its run ID and admission.
pub(crate) fn admit(
    tx: &Transaction<'_>,
    actor: &str,
    objective: &str,
    full_granted: bool,
    prompt: &Prompt<'_>,
) -> Result<(i64, Admission)> {
    let (thread, thread_created, profile_sha256, profile, model_override) = match prompt.thread {
        Some(thread) => {
            let (sha256, profile) = current_profile(tx, thread)?;
            let model_override = match prompt.model {
                Some(model) if model != profile.model => {
                    checked(Profile {
                        model: model.to_owned(),
                        ..Default::default()
                    })?;
                    Some(model.to_owned())
                }
                _ => None,
            };
            (thread, false, sha256, profile, model_override)
        }
        None => {
            let model = prompt
                .model
                .context("give a model to start a new thread, or the ID of a thread to run in")?;
            let profile = checked(Profile {
                model: model.to_owned(),
                ..Default::default()
            })?;
            let (thread, sha256) = create(tx, None, &[], &profile)?;
            (thread, true, sha256, profile, None)
        }
    };
    let preamble_sha256 = hex(Sha256::digest(prompt.preamble.as_bytes()));
    tx.execute(
        "INSERT OR IGNORE INTO preambles(sha256, source) VALUES(?1, ?2)",
        params![preamble_sha256, prompt.preamble],
    )?;
    let model = model_override
        .clone()
        .unwrap_or_else(|| profile.model.clone());
    tx.execute(
        "INSERT INTO runs(actor, objective, full_granted, thread_id, profile_sha256, model,
                          model_override, preamble_sha256)
         VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            actor,
            objective,
            full_granted,
            thread,
            profile_sha256,
            model,
            model_override.is_some(),
            preamble_sha256
        ],
    )?;
    let id = tx.last_insert_rowid();
    let (context, temperament) =
        crate::memory::capture(tx, id, thread, objective, &profile, prompt.rerun_of)?;
    Ok((
        id,
        Admission {
            objective: objective.into(),
            context,
            temperament,
            thread,
            thread_created,
            profile_sha256,
            model,
            model_override: model_override.is_some(),
            preamble_sha256,
        },
    ))
}

fn checked(profile: Profile) -> Result<Profile> {
    profile.validate().map_err(anyhow::Error::msg)?;
    crate::memory::temperament(&profile)?;
    Ok(profile)
}

/// Stores a profile by the SHA-256 of its canonical JSON (sorted keys).
fn store_profile(tx: &Connection, profile: &Profile) -> Result<String> {
    let document = serde_json::to_string(&serde_json::to_value(profile)?)?;
    let sha256 = hex(Sha256::digest(document.as_bytes()));
    tx.execute(
        "INSERT OR IGNORE INTO profiles(sha256, document) VALUES(?1, ?2)",
        params![sha256, document],
    )?;
    Ok(sha256)
}

fn create(
    tx: &Connection,
    title: Option<&str>,
    labels: &[String],
    profile: &Profile,
) -> Result<(i64, String)> {
    tx.execute("INSERT INTO threads(created_by) VALUES(?1)", [HUMAN])?;
    let thread = tx.last_insert_rowid();
    let sha256 = store_profile(tx, profile)?;
    event(tx, thread, "profile", &sha256)?;
    if let Some(title) = title {
        event(tx, thread, "title", title)?;
    }
    for label in labels {
        event(tx, thread, "label_added", label)?;
    }
    Ok((thread, sha256))
}

fn event(tx: &Connection, thread: i64, kind: &str, value: &str) -> Result<i64> {
    tx.execute(
        "INSERT INTO thread_events(thread_id, actor, kind, value) VALUES(?1, ?2, ?3, ?4)",
        params![thread, HUMAN, kind, value],
    )?;
    Ok(tx.last_insert_rowid())
}

fn ensure_thread(db: &Connection, thread: i64) -> Result<()> {
    let exists: bool = db.query_row(
        "SELECT count(*) > 0 FROM threads WHERE id = ?1",
        [thread],
        |row| row.get(0),
    )?;
    ensure!(exists, "no thread {thread}; thread_list shows threads");
    Ok(())
}

fn current_profile(db: &Connection, thread: i64) -> Result<(String, Profile)> {
    ensure_thread(db, thread)?;
    let (sha256, document): (String, String) = db
        .query_row(
            "SELECT p.sha256, p.document FROM thread_events e JOIN profiles p ON p.sha256 = e.value
             WHERE e.thread_id = ?1 AND e.kind = 'profile' ORDER BY e.id DESC LIMIT 1",
            [thread],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?
        .with_context(|| format!("thread {thread} has no profile"))?;
    let profile = serde_json::from_str(&document)
        .with_context(|| format!("read profile {sha256} of thread {thread}"))?;
    Ok((sha256, profile))
}

fn current_title(db: &Connection, thread: i64) -> Result<Option<String>> {
    Ok(db
        .query_row(
            "SELECT value FROM thread_events WHERE thread_id = ?1 AND kind = 'title'
             ORDER BY id DESC LIMIT 1",
            [thread],
            |row| row.get(0),
        )
        .optional()?)
}

/// A label is current when its latest event added it.
fn current_labels(db: &Connection, thread: i64) -> Result<Vec<String>> {
    let mut statement = db.prepare(
        "SELECT e.value FROM thread_events e
         WHERE e.thread_id = ?1 AND e.kind = 'label_added'
           AND e.id = (SELECT max(id) FROM thread_events
                       WHERE thread_id = e.thread_id AND value = e.value
                         AND kind IN ('label_added', 'label_removed'))
         ORDER BY e.value",
    )?;
    let labels = statement
        .query_map([thread], |row| row.get(0))?
        .collect::<rusqlite::Result<Vec<String>>>()?;
    Ok(labels)
}

fn labels_of(raw: &[String]) -> Result<Vec<String>> {
    ensure!(
        raw.len() <= MAX_LABELS_PER_CHANGE,
        "give at most {MAX_LABELS_PER_CHANGE} labels in one change"
    );
    let mut labels = Vec::with_capacity(raw.len());
    for label in raw {
        let label = clean_label(label).map_err(anyhow::Error::msg)?;
        ensure!(!labels.contains(&label), "label {label:?} is given twice");
        labels.push(label);
    }
    Ok(labels)
}

/// Creates a thread with its first profile (human operation, writer).
pub fn thread_new(state: &Path, args: &ThreadNewArgs) -> Result<Value> {
    let title = args
        .title
        .as_deref()
        .map(clean_title)
        .transpose()
        .map_err(anyhow::Error::msg)?;
    let labels = labels_of(&args.labels)?;
    let profile = checked(Profile {
        budgets: args.budgets.clone(),
        temperament: args.temperament.clone(),
        model: args
            .model
            .clone()
            .context("give the model of the thread's first profile")?,
    })?;
    let mut prepared = crate::local::prepare_state(state)?;
    let tx = prepared.db.transaction()?;
    let (thread, _) = create(&tx, title.as_deref(), &labels, &profile)?;
    tx.commit()?;
    header(&prepared.db, thread)
}

/// Appends title, label, and profile changes to a thread (human operation,
/// writer). The changes commit together or not at all.
pub fn thread_change(state: &Path, thread: i64, args: &ThreadChangeArgs) -> Result<Value> {
    let title = args
        .title
        .as_deref()
        .map(clean_title)
        .transpose()
        .map_err(anyhow::Error::msg)?;
    let add = labels_of(&args.add_labels)?;
    let remove = labels_of(&args.remove_labels)?;
    if let Some(both) = add.iter().find(|label| remove.contains(label)) {
        bail!("label {both:?} is both added and removed");
    }
    let profile_change =
        args.model.is_some() || args.budgets.is_some() || args.temperament.is_some();
    ensure!(
        title.is_some() || !add.is_empty() || !remove.is_empty() || profile_change,
        "give a title, labels to add or remove, or a model"
    );
    let mut prepared = crate::local::prepare_state(state)?;
    let tx = prepared.db.transaction()?;
    ensure_thread(&tx, thread)?;
    let mut events = Vec::new();
    if let Some(title) = title {
        ensure!(
            current_title(&tx, thread)?.as_deref() != Some(title.as_str()),
            "thread {thread} already has that title"
        );
        events.push(event(&tx, thread, "title", &title)?);
    }
    let labels = current_labels(&tx, thread)?;
    for label in &add {
        ensure!(
            !labels.contains(label),
            "thread {thread} already has label {label:?}"
        );
        events.push(event(&tx, thread, "label_added", label)?);
    }
    for label in &remove {
        ensure!(
            labels.contains(label),
            "thread {thread} has no label {label:?}"
        );
        events.push(event(&tx, thread, "label_removed", label)?);
    }
    if profile_change {
        let (current, mut profile) = current_profile(&tx, thread)?;
        if let Some(model) = &args.model {
            profile.model = model.clone();
        }
        if let Some(budgets) = &args.budgets {
            profile.budgets = Some(budgets.clone());
        }
        if let Some(source) = &args.temperament {
            profile.temperament = Some(source.clone());
        }
        let profile = checked(profile)?;
        let sha256 = store_profile(&tx, &profile)?;
        ensure!(
            sha256 != current,
            "thread {thread} already uses that profile"
        );
        events.push(event(&tx, thread, "profile", &sha256)?);
    }
    tx.commit()?;
    let mut report = header(&prepared.db, thread)?;
    report["event_ids"] = json!(events);
    Ok(report)
}

/// A thread's current title, labels, and profile.
fn header(db: &Connection, thread: i64) -> Result<Value> {
    let created: (String, String) = db
        .query_row(
            "SELECT created_by, created_at FROM threads WHERE id = ?1",
            [thread],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?
        .with_context(|| format!("no thread {thread}; thread_list shows threads"))?;
    let (sha256, profile) = current_profile(db, thread)?;
    Ok(json!({
        "thread_id": thread,
        "created_by": created.0,
        "created_at": created.1,
        "title": current_title(db, thread)?,
        "labels": current_labels(db, thread)?,
        "profile": {"sha256": sha256, "document": profile},
    }))
}

/// Lists threads, newest first, with their current state and a summary of
/// their prompt runs (read-only).
pub fn thread_list(state: &Path, args: &ThreadListArgs) -> Result<Value> {
    // A newly launched desktop has a state directory before its first writer.
    // Preserve errors for missing directories, inaccessible files and bad filters.
    if state.is_dir() && !crate::local::database_path(state)?.try_exists()? {
        validate_list(args)?;
        return Ok(
            json!({"threads": [], "next_before": null, "unthreaded_runs": 0,
            "unthreaded": {"runs": 0}, "note": "no runs have been recorded yet"}),
        );
    }
    list(&crate::components::read_only(state)?, args)
}

/// One thread: its current state, its history, its prompt runs in order,
/// and analytics over all of them (read-only).
pub fn thread_inspect(state: &Path, args: &ThreadInspectArgs) -> Result<Value> {
    inspect(&crate::components::read_only(state)?, args)
}

fn validate_list(args: &ThreadListArgs) -> Result<(u32, Option<String>)> {
    let limit = args.limit.unwrap_or(DEFAULT_THREAD_LIST);
    ensure!(
        (1..=MAX_THREAD_LIST).contains(&limit),
        "limit must be between 1 and {MAX_THREAD_LIST}"
    );
    let label = args
        .label
        .as_deref()
        .map(clean_label)
        .transpose()
        .map_err(anyhow::Error::msg)?;
    Ok((limit, label))
}

pub(crate) fn list(db: &Connection, args: &ThreadListArgs) -> Result<Value> {
    let (limit, label) = validate_list(args)?;
    if !migrated(db)? {
        let count: i64 = db.query_row("SELECT count(*) FROM runs", [], |r| r.get(0))?;
        return Ok(json!({
            "unthreaded":{"runs":count}, "unthreaded_runs":count,
            "as_of": crate::runs::now(db)?,
            "threads": [],
            "next_before": null,
            "note": "this state has not recorded threads yet; every run is unthreaded",
        }));
    }
    let mut statement = db.prepare(
        "SELECT t.id FROM threads t
         WHERE (?1 IS NULL OR t.id < ?1)
           AND (?2 IS NULL OR EXISTS (
                SELECT 1 FROM thread_events e
                WHERE e.thread_id = t.id AND e.value = ?2 AND e.kind = 'label_added'
                  AND e.id = (SELECT max(id) FROM thread_events
                              WHERE thread_id = t.id AND value = ?2
                                AND kind IN ('label_added', 'label_removed'))))
         ORDER BY t.id DESC LIMIT ?3",
    )?;
    let ids = statement
        .query_map(params![args.before, label, limit], |row| row.get(0))?
        .collect::<rusqlite::Result<Vec<i64>>>()?;
    let mut threads = Vec::with_capacity(ids.len());
    for id in &ids {
        let mut entry = header(db, *id)?;
        let summary = db.query_row(
            "SELECT count(*), min(started_at), max(started_at),
                    (SELECT objective FROM runs WHERE thread_id = ?1 ORDER BY id LIMIT 1),
                    (SELECT id FROM runs WHERE thread_id = ?1 ORDER BY id DESC LIMIT 1),
                    (SELECT status FROM runs WHERE thread_id = ?1 ORDER BY id DESC LIMIT 1)
             FROM runs WHERE thread_id = ?1",
            [id],
            |row| {
                Ok(json!({
                    "runs": row.get::<_, i64>(0)?,
                    "first_run_at": row.get::<_, Option<String>>(1)?,
                    "last_run_at": row.get::<_, Option<String>>(2)?,
                    "first_prompt": row.get::<_, Option<String>>(3)?.map(|text| clip(&text, PROMPT_CHARS)),
                    "latest_run": row.get::<_, Option<i64>>(4)?.map(|run| json!({
                        "run_id": run,
                        "status": row.get::<_, Option<String>>(5).ok().flatten(),
                    })),
                }))
            },
        )?;
        merge(&mut entry, summary);
        entry["last_activity"]=json!(db.query_row(
            "SELECT max(at) FROM (SELECT datetime(created_at) at FROM thread_events WHERE thread_id=?1
             UNION ALL SELECT coalesce(finished_at,started_at) FROM runs WHERE thread_id=?1)",[id],|r|r.get::<_,String>(0))?);
        threads.push(entry);
    }
    let unthreaded: i64 = db.query_row(
        "SELECT count(*) FROM runs WHERE thread_id IS NULL",
        [],
        |row| row.get(0),
    )?;
    let next_before = (ids.len() == limit as usize)
        .then(|| ids.last().copied())
        .flatten();
    Ok(json!({
        "as_of": crate::runs::now(db)?,
        "timezone": "UTC",
        "filters": {"label": label, "before": args.before, "limit": limit},
        "threads": threads,
        "next_before": next_before,
        "unthreaded_runs": unthreaded, "unthreaded":{"runs":unthreaded},
    }))
}

pub(crate) fn inspect(db: &Connection, args: &ThreadInspectArgs) -> Result<Value> {
    let offset = args.run_offset.unwrap_or(0);
    let limit = args.run_limit.unwrap_or(DEFAULT_THREAD_RUNS);
    ensure!(
        (1..=MAX_THREAD_RUNS).contains(&limit),
        "run_limit must be between 1 and {MAX_THREAD_RUNS}"
    );
    ensure!(
        migrated(db)?,
        "this state has not recorded threads yet; every run is unthreaded"
    );
    let mut report = header(db, args.thread)?;
    let (_, profile) = current_profile(db, args.thread)?;
    report["effective_temperament"] = json!(crate::memory::temperament(&profile)?.0);
    report["effective_budgets"] = json!(profile.budgets.unwrap_or_default());
    report["as_of"] = json!(crate::runs::now(db)?);
    report["timezone"] = json!("UTC");
    report["history"] = history(db, args.thread)?;
    report["notepad"] = crate::memory::notes(db, args.thread, false, None, 100)?;
    report["note_history"] = crate::memory::notes(db, args.thread, true, None, 100)?;

    let total: i64 = db.query_row(
        "SELECT count(*) FROM runs WHERE thread_id = ?1",
        [args.thread],
        |row| row.get(0),
    )?;
    let mut statement = db.prepare(
        "SELECT r.id, r.objective, r.status, r.model, r.model_override, r.profile_sha256,
                r.started_at, r.finished_at,
                (julianday(r.finished_at) - julianday(r.started_at)) * 86400.0,
                (SELECT count(*) FROM attempts a WHERE a.run_id = r.id), r.result
         FROM runs r WHERE r.thread_id = ?1 ORDER BY r.id LIMIT ?2 OFFSET ?3",
    )?;
    let rows = statement
        .query_map(params![args.thread, limit, offset], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, Option<String>>(3)?,
                row.get::<_, Option<bool>>(4)?,
                row.get::<_, Option<String>>(5)?,
                row.get::<_, String>(6)?,
                row.get::<_, Option<String>>(7)?,
                row.get::<_, Option<f64>>(8)?,
                row.get::<_, i64>(9)?,
                row.get::<_, Option<String>>(10)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut runs = Vec::with_capacity(rows.len());
    for (
        id,
        prompt,
        status,
        model,
        model_override,
        profile,
        started,
        finished,
        seconds,
        attempts,
        result,
    ) in rows
    {
        let outcome = match (status.as_str(), result) {
            ("completed", Some(text)) => json!({"answer": clip(&answer(&text), ANSWER_CHARS)}),
            (_, Some(text)) => json!({"error": clip(&text, ANSWER_CHARS)}),
            (_, None) => Value::Null,
        };
        runs.push(json!({
            "run_id": id,
            "actor":db.query_row("SELECT actor FROM runs WHERE id=?1",[id],|r|r.get::<_,String>(0))?,
            "tools":serde_json::from_str::<Value>(&db.query_row("SELECT json_group_array(DISTINCT capability) FROM attempts WHERE run_id=?1",[id],|r|r.get::<_,String>(0))?)?,
            "prompt": clip(&prompt, PROMPT_CHARS),
            "status": status,
            "model": model,
            "model_override": model_override,
            "profile_sha256": profile,
            "started_at": started,
            "finished_at": finished,
            "elapsed_seconds": seconds.map(round),
            "attempts": attempts,
            "outcome": outcome,
            "input":crate::memory::receipt(db,id,false)?,
            "saved_results": saved_results(db, id)?,
            "views": views(db, id)?,
        }));
    }
    let next = (i64::from(offset) + runs.len() as i64) < total;
    report["runs_total"] = json!(total);
    report["run_offset"] = json!(offset);
    report["next_run_offset"] = json!(next.then(|| offset + runs.len() as u32));
    report["runs"] = json!(runs);
    report["analytics"] = analytics(db, args.thread)?;
    Ok(report)
}

/// Every event of the thread, oldest first, with the model of each profile.
fn history(db: &Connection, thread: i64) -> Result<Value> {
    let mut statement = db.prepare(
        "SELECT e.id, e.kind, e.value, e.actor, e.created_at, p.document
         FROM thread_events e LEFT JOIN profiles p ON e.kind = 'profile' AND p.sha256 = e.value
         WHERE e.thread_id = ?1 ORDER BY e.id LIMIT ?2",
    )?;
    let events = statement
        .query_map(params![thread, MAX_HISTORY + 1], |row| {
            let document: Option<String> = row.get(5)?;
            let mut event = json!({
                "event_id": row.get::<_, i64>(0)?,
                "kind": row.get::<_, String>(1)?,
                "value": row.get::<_, String>(2)?,
                "actor": row.get::<_, String>(3)?,
                "at": row.get::<_, String>(4)?,
            });
            if let Some(document) = document {
                event["profile"] = serde_json::from_str(&document).unwrap_or(Value::Null);
            }
            Ok(event)
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let truncated = events.len() as i64 > MAX_HISTORY;
    Ok(json!({
        "events": events.into_iter().take(MAX_HISTORY as usize).collect::<Vec<_>>(),
        "truncated": truncated,
    }))
}

/// Counts over every prompt run of the thread. Each count can be followed to
/// its records: `run_list` with this thread and a status lists the runs, and
/// `run_inspect` lists a run's attempts by tool.
pub(crate) fn analytics(db: &Connection, thread: i64) -> Result<Value> {
    let mut by_status = Map::new();
    let mut statement = db.prepare(
        "SELECT status, count(*) FROM runs WHERE thread_id = ?1 GROUP BY status ORDER BY status",
    )?;
    for row in statement.query_map([thread], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
    })? {
        let (status, count) = row?;
        by_status.insert(status, json!(count));
    }
    let mut by_model = Map::new();
    let mut statement = db.prepare(
        "SELECT coalesce(model, 'unrecorded'), count(*) FROM runs WHERE thread_id = ?1
         GROUP BY 1 ORDER BY 1",
    )?;
    for row in statement.query_map([thread], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
    })? {
        let (model, count) = row?;
        by_model.insert(model, json!(count));
    }
    let mut by_tool = Map::new();
    let mut statement = db.prepare(
        "SELECT a.capability, a.status, count(*) FROM attempts a JOIN runs r ON r.id = a.run_id
         WHERE r.thread_id = ?1 GROUP BY 1, 2 ORDER BY 1, 2",
    )?;
    for row in statement.query_map([thread], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, i64>(2)?,
        ))
    })? {
        let (tool, status, count) = row?;
        let entry = by_tool
            .entry(tool)
            .or_insert_with(|| json!({"total": 0, "by_status": {}}));
        entry["total"] = json!(entry["total"].as_i64().unwrap_or(0) + count);
        entry["by_status"][status] = json!(count);
    }
    let (attempts, timed, tool_seconds): (i64, i64, Option<f64>) = db.query_row(
        "SELECT count(*), count(a.finished_at),
                sum((julianday(a.finished_at) - julianday(a.started_at)) * 86400.0)
         FROM attempts a JOIN runs r ON r.id = a.run_id WHERE r.thread_id = ?1",
        [thread],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    )?;
    let (runs, finished, run_seconds, first, last): (
        i64,
        i64,
        Option<f64>,
        Option<String>,
        Option<String>,
    ) = db.query_row(
        "SELECT count(*), count(finished_at),
                sum((julianday(finished_at) - julianday(started_at)) * 86400.0),
                min(started_at), max(started_at)
         FROM runs WHERE thread_id = ?1",
        [thread],
        |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
            ))
        },
    )?;
    let saved_results: i64 = db.query_row(
        "SELECT count(*) FROM query_results q JOIN attempts a ON a.id = q.attempt_id
         JOIN runs r ON r.id = a.run_id WHERE r.thread_id = ?1",
        [thread],
        |row| row.get(0),
    )?;
    let views: i64 = db.query_row(
        "SELECT count(*) FROM attempts a JOIN runs r ON r.id = a.run_id
         WHERE r.thread_id = ?1 AND a.capability = 'view_save' AND a.status = 'completed'",
        [thread],
        |row| row.get(0),
    )?;
    let mut statement = db.prepare(
        "SELECT e.id, e.created_at, p.document FROM thread_events e
         JOIN profiles p ON p.sha256 = e.value
         WHERE e.thread_id = ?1 AND e.kind = 'profile' ORDER BY e.id",
    )?;
    let profiles = statement
        .query_map([thread], |row| {
            Ok(json!({
                "event_id": row.get::<_, i64>(0)?,
                "at": row.get::<_, String>(1)?,
                "profile": serde_json::from_str::<Value>(&row.get::<_, String>(2)?)
                    .unwrap_or(Value::Null),
            }))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(json!({
        "runs": runs,
        "runs_by_status": by_status,
        "runs_by_model": by_model,
        "first_run_at": first,
        "last_run_at": last,
        "finished_runs": finished,
        "recorded_run_seconds": run_seconds.map(round),
        "attempts": attempts,
        "attempts_by_tool": by_tool,
        "timed_attempts": timed,
        "recorded_tool_seconds": tool_seconds.map(round),
        "saved_results": saved_results,
        "views": views,
        "profiles": profiles,
        "how_to_follow": "run_list with this thread and a status lists those runs; run_inspect lists a run's attempts",
    }))
}

fn saved_results(db: &Connection, run: i64) -> Result<Value> {
    let mut statement = db.prepare(
        "SELECT q.id, q.rows, q.label FROM query_results q JOIN attempts a ON a.id = q.attempt_id
         WHERE a.run_id = ?1 ORDER BY q.id",
    )?;
    let results = statement
        .query_map([run], |row| {
            Ok(json!({
                "result_id": row.get::<_, i64>(0)?,
                "rows": row.get::<_, i64>(1)?,
                "label": row.get::<_, Option<String>>(2)?,
            }))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(json!(results))
}

fn views(db: &Connection, run: i64) -> Result<Value> {
    let mut statement = db.prepare(
        "SELECT json_extract(output, '$.result.view_id'), json_extract(output, '$.result.title')
         FROM attempts WHERE run_id = ?1 AND capability = 'view_save' AND status = 'completed'
         ORDER BY id",
    )?;
    let views = statement
        .query_map([run], |row| {
            Ok(json!({
                "view_id": row.get::<_, Option<i64>>(0)?,
                "title": row.get::<_, Option<String>>(1)?,
            }))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(json!(views))
}

/// A completed Wallace run records `{"answer": ...}`.
pub(crate) fn answer(text: &str) -> String {
    serde_json::from_str::<Value>(text)
        .ok()
        .and_then(|value| {
            value
                .get("answer")
                .and_then(Value::as_str)
                .map(str::to_owned)
        })
        .unwrap_or_else(|| text.to_owned())
}

fn merge(target: &mut Value, source: Value) {
    if let (Some(target), Value::Object(source)) = (target.as_object_mut(), source) {
        target.extend(source);
    }
}

fn round(seconds: f64) -> f64 {
    (seconds * 1000.0).round() / 1000.0
}

fn clip(text: &str, limit: usize) -> String {
    crate::runs::clip(text, limit)
}

fn hex(bytes: impl AsRef<[u8]>) -> String {
    bytes
        .as_ref()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> Result<Connection> {
        let db = Connection::open_in_memory()?;
        db.execute_batch("PRAGMA foreign_keys=ON;")?;
        db.execute_batch(include_str!("schema.sql"))?;
        migrate(&db)?;
        Ok(db)
    }

    fn prompt<'a>(thread: Option<i64>, model: Option<&'a str>) -> Prompt<'a> {
        Prompt {
            thread,
            model,
            preamble: "You are Wallace.",
            rerun_of: None,
        }
    }

    #[test]
    fn a_prompt_without_a_thread_starts_one_and_later_prompts_join_it() -> Result<()> {
        let mut db = state()?;
        let tx = db.transaction()?;
        let (first, admitted) = admit(
            &tx,
            "wallace",
            "which committees?",
            false,
            &prompt(None, Some("m1")),
        )?;
        assert!(admitted.thread_created);
        assert_eq!(admitted.model, "m1");
        let (second, joined) = admit(
            &tx,
            "wallace",
            "with names",
            false,
            &prompt(Some(admitted.thread), None),
        )?;
        assert!(!joined.thread_created);
        assert_eq!(joined.thread, admitted.thread);
        assert_eq!(joined.profile_sha256, admitted.profile_sha256);
        let (third, overridden) = admit(
            &tx,
            "wallace",
            "again",
            false,
            &prompt(Some(admitted.thread), Some("m2")),
        )?;
        assert!(overridden.model_override);
        assert_eq!(overridden.model, "m2");
        assert_eq!(overridden.profile_sha256, admitted.profile_sha256);
        tx.commit()?;

        let report = inspect(
            &db,
            &ThreadInspectArgs {
                thread: admitted.thread,
                run_offset: None,
                run_limit: None,
            },
        )?;
        let ids: Vec<_> = report["runs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|run| run["run_id"].clone())
            .collect();
        assert_eq!(ids, [json!(first), json!(second), json!(third)]);
        assert_eq!(report["runs"][0]["prompt"], "which committees?");
        assert_eq!(report["runs"][2]["model_override"], true);
        assert_eq!(
            report["analytics"]["runs_by_model"],
            json!({"m1": 2, "m2": 1})
        );
        assert_eq!(report["analytics"]["runs_by_status"], json!({"running": 3}));
        assert!(
            admit(
                &db.transaction()?,
                "wallace",
                "x",
                false,
                &prompt(None, None)
            )
            .unwrap_err()
            .to_string()
            .contains("give a model")
        );
        assert!(
            admit(
                &db.transaction()?,
                "wallace",
                "x",
                false,
                &prompt(Some(99), None)
            )
            .is_err()
        );
        Ok(())
    }

    #[test]
    fn a_run_keeps_its_thread_and_thread_events_are_kept() -> Result<()> {
        let mut db = state()?;
        let tx = db.transaction()?;
        let (run, admitted) = admit(&tx, "wallace", "q", false, &prompt(None, Some("m1")))?;
        tx.commit()?;
        db.execute("INSERT INTO threads(created_by) VALUES('human')", [])?;
        assert!(
            db.execute("UPDATE runs SET thread_id = 2 WHERE id = ?1", [run])
                .is_err()
        );
        assert!(
            db.execute("UPDATE runs SET model = 'other' WHERE id = ?1", [run])
                .is_err()
        );
        db.execute("UPDATE runs SET status = 'completed' WHERE id = ?1", [run])?;
        assert!(
            db.execute(
                "DELETE FROM thread_events WHERE thread_id = ?1",
                [admitted.thread]
            )
            .is_err()
        );
        assert!(
            db.execute("UPDATE thread_events SET value = 'x'", [])
                .is_err()
        );
        Ok(())
    }

    #[test]
    fn labels_and_profiles_are_read_from_the_latest_events() -> Result<()> {
        let db = state()?;
        let profile = Profile {
            model: "m1".into(),
            ..Default::default()
        };
        let (thread, first) = create(
            &db,
            Some("FEC labels"),
            &["fec".into(), "labels".into()],
            &profile,
        )?;
        event(&db, thread, "label_removed", "labels")?;
        event(&db, thread, "label_added", "labels")?;
        event(&db, thread, "label_removed", "fec")?;
        assert_eq!(current_labels(&db, thread)?, ["labels"]);
        let second = store_profile(
            &db,
            &Profile {
                model: "m2".into(),
                ..Default::default()
            },
        )?;
        assert_ne!(first, second);
        assert_eq!(
            first,
            store_profile(&db, &profile)?,
            "a profile is content-addressed"
        );
        event(&db, thread, "profile", &second)?;
        assert_eq!(current_profile(&db, thread)?.1.model, "m2");
        let listed = list(
            &db,
            &ThreadListArgs {
                label: Some("labels".into()),
                ..Default::default()
            },
        )?;
        assert_eq!(listed["threads"][0]["thread_id"], thread);
        assert_eq!(listed["threads"][0]["title"], "FEC labels");
        assert_eq!(listed["threads"][0]["runs"], 0);
        let none = list(
            &db,
            &ThreadListArgs {
                label: Some("fec".into()),
                ..Default::default()
            },
        )?;
        assert_eq!(none["threads"], json!([]));
        let report = inspect(
            &db,
            &ThreadInspectArgs {
                thread,
                run_offset: None,
                run_limit: None,
            },
        )?;
        assert_eq!(report["history"]["events"].as_array().unwrap().len(), 8);
        assert_eq!(report["analytics"]["profiles"][1]["profile"]["model"], "m2");
        Ok(())
    }

    #[test]
    fn fresh_directory_lists_no_threads_without_creating_state() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let report = thread_list(dir.path(), &ThreadListArgs::default())?;
        assert_eq!(report["unthreaded"]["runs"], 0);
        assert_eq!(report["threads"], json!([]));
        assert!(dir.path().read_dir()?.next().is_none());
        assert!(
            thread_list(
                dir.path(),
                &ThreadListArgs {
                    limit: Some(0),
                    ..Default::default()
                }
            )
            .is_err()
        );
        Ok(())
    }

    #[test]
    fn an_unmigrated_state_lists_no_threads() -> Result<()> {
        let db = Connection::open_in_memory()?;
        db.execute_batch(
            "CREATE TABLE runs (id INTEGER PRIMARY KEY, actor TEXT, objective TEXT, full_granted INTEGER,
                status TEXT, result TEXT, started_at TEXT, finished_at TEXT);",
        )?;
        let listed = list(&db, &ThreadListArgs::default())?;
        assert_eq!(listed["threads"], json!([]));
        Ok(())
    }
}
