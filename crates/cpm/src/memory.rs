//! Thread context and notes (0018). Only admission builds context. Reruns
//! copy the stored bytes and never reconstruct them from today's timeline.
use crate::diagnostics::ensure_argument;
use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, OptionalExtension, params};
use sact::thread::{Budgets, Note, NoteRead, Temperament};
use sact::{Capability, Profile};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::path::Path;

pub(crate) fn digest(text: &str) -> String {
    format!("{:x}", Sha256::digest(text.as_bytes()))
}
pub(crate) fn temperament(profile: &Profile) -> Result<(&str, Temperament)> {
    let source = profile
        .temperament
        .as_deref()
        .unwrap_or(include_str!("../../../profiles/neutral.toml"));
    ensure!(source.len() <= 8192, "temperament exceeds 8192 bytes");
    let t: Temperament = toml::from_str(source).context("invalid temperament TOML")?;
    ensure!(
        t.version == 1
            && t.alpha.is_finite()
            && t.alpha > 0.
            && t.decay > 0.
            && t.decay <= 1.
            && t.lambda.is_finite()
            && t.lambda >= 0.
            && (0.0..=1.0).contains(&t.deference)
            && t.style.as_ref().is_none_or(|s| s.chars().count() <= 512),
        "invalid temperament parameters or version"
    );
    Ok((source, t))
}

fn installed(db: &Connection) -> Result<bool> {
    Ok(db
        .prepare("SELECT 1 FROM sqlite_master WHERE type='table' AND name='prompt_inputs'")?
        .exists([])?)
}

pub fn replay_target(state: &Path, id: i64) -> Result<(i64, String)> {
    let db = crate::components::read_only(state)?;
    ensure!(installed(&db)?, "no recorded prompt inputs");
    db.query_row(
        "SELECT r.thread_id,r.objective FROM runs r JOIN prompt_inputs i ON i.run_id=r.id
        WHERE r.id=? AND r.actor='wallace' AND r.status!='running'",
        [id],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )
    .optional()?
    .with_context(|| format!("run {id} has no finished replayable prompt"))
}

pub(crate) fn receipt(db: &Connection, id: i64, full: bool) -> Result<Value> {
    if !installed(db)? {
        return Ok(Value::Null);
    }
    let Some(mut input)=db.query_row("SELECT rerun_of,context_digest,temperament_digest,style_digest,context,temperament
        FROM prompt_inputs WHERE run_id=?",[id],|r|Ok(json!({
            "rerun_of":r.get::<_,Option<i64>>(0)?,"context_digest":r.get::<_,String>(1)?,
            "temperament_digest":r.get::<_,String>(2)?,"style_digest":r.get::<_,Option<String>>(3)?,
            "context":r.get::<_,String>(4)?,"temperament":r.get::<_,String>(5)?
        }))).optional()? else{return Ok(Value::Null)};
    let context: Value = serde_json::from_str(input["context"].as_str().unwrap())?;
    input["leaving"] = context["leaving"].clone();
    input["evicted"] = context["evicted"].clone();
    input["older_before"] = context["older_before"].clone();
    for key in ["full", "reduced", "notes"] {
        input["tiers"][key] = json!(
            context[key]
                .as_array()
                .into_iter()
                .flatten()
                .map(|v| v[if key == "notes" { "note_id" } else { "run_id" }].clone())
                .collect::<Vec<_>>()
        );
    }
    input["observed"] = observed(db, id)?;
    if full {
        input["choices"]=serde_json::from_str(&db.query_row("SELECT json_group_array(json(decision)) FROM (SELECT decision FROM tool_choices WHERE run_id=? ORDER BY turn)",[id],|r|r.get::<_,String>(0))?)?;
        input["context"] = context;
    } else {
        input.as_object_mut().unwrap().remove("context");
        input.as_object_mut().unwrap().remove("temperament");
    }
    input["notes_written"] = serde_json::from_str(&db.query_row(
        "SELECT json_group_array(n.id) FROM thread_notes n
        JOIN attempts a ON n.attempt_id=a.id WHERE a.run_id=?",
        [id],
        |r| r.get::<_, String>(0),
    )?)?;
    Ok(input)
}

pub fn thread_note(state: &Path, thread: i64, note: &Note) -> Result<Value> {
    let mut prepared = crate::local::prepare_state(state)?;
    let tx = prepared.db.transaction()?;
    let decision = crules::decide("human", "write_notes", false, false)?;
    ensure!(decision.allowed, "{}", decision.reason);
    let saved = append(&tx, thread, None, note)?;
    tx.commit()?;
    Ok(saved)
}

fn append(db: &Connection, thread: i64, attempt: Option<i64>, note: &Note) -> Result<Value> {
    ensure_argument!(
        db.prepare("SELECT 1 FROM threads WHERE id=?")?
            .exists([thread])?,
        "no thread {thread}"
    );
    let text = note.text.trim();
    ensure_argument!(
        !text.is_empty() && text.chars().count() <= 1000,
        "note must be 1 to 1000 characters"
    );
    ensure_argument!(
        attempt.is_none() || note.run.is_some(),
        "Wallace must cite a run"
    );
    if let Some(id) = note.run {
        ensure_argument!(
            db.prepare("SELECT 1 FROM runs WHERE id=? AND thread_id=?")?
                .exists([id, thread])?,
            "citation must belong to this thread: {id} is not one of its run IDs \
             (an attempt ID is not a run ID); omit run unless citing an earlier run"
        );
    }
    if let Some(id) = note.supersedes {
        ensure_argument!(
            db.prepare(
                "SELECT 1 FROM thread_notes WHERE id=?1 AND thread_id=?2
            AND NOT EXISTS(SELECT 1 FROM thread_notes WHERE supersedes=?1)"
            )?
            .exists([id, thread])?,
            "can only supersede a current note in this thread"
        );
    }
    let author = if attempt.is_some() {
        "wallace"
    } else {
        "human"
    };
    db.execute("INSERT INTO thread_notes(thread_id,author,text,cited_run,supersedes,attempt_id) VALUES(?,?,?,?,?,?)",
        params![thread,author,text,note.run,note.supersedes,attempt])?;
    Ok(
        json!({"note_id":db.last_insert_rowid(),"thread_id":thread,"author":author,"run":note.run,"supersedes":note.supersedes}),
    )
}

pub(crate) fn tool(
    db: &Connection,
    run: i64,
    attempt: i64,
    cap: Capability,
    args: Value,
) -> Result<Value> {
    let thread: i64 = db
        .query_row(
            "SELECT thread_id FROM runs WHERE id=? AND actor='wallace' AND status='running'",
            [run],
            |r| r.get(0),
        )
        .context("note tools require an active Wallace thread")?;
    if matches!(cap, Capability::NoteWrite) {
        let mut note: Note = crate::diagnostics::parsed(serde_json::from_value(args))?;
        // Wallace is never told the ID of the run it is in, so a note that
        // cites nothing earlier cites that run.
        note.run = note.run.or(Some(run));
        return append(db, thread, Some(attempt), &note);
    }
    let args: NoteRead = crate::diagnostics::parsed(serde_json::from_value(args))?;
    // A rerun can read its original notebook and its own new entries.
    let watermark: i64 = db.query_row(
        "SELECT json_extract(context,'$.note_watermark') FROM prompt_inputs WHERE run_id=?",
        [run],
        |r| r.get(0),
    )?;
    note_page(
        db,
        thread,
        args.history,
        args.before,
        5,
        watermark,
        Some(run),
    )
}

pub(crate) fn notes(
    db: &Connection,
    thread: i64,
    history: bool,
    before: Option<i64>,
    limit: i64,
) -> Result<Value> {
    note_page(db, thread, history, before, limit, i64::MAX, None)
}

fn note_page(
    db: &Connection,
    thread: i64,
    history: bool,
    before: Option<i64>,
    limit: i64,
    watermark: i64,
    writer: Option<i64>,
) -> Result<Value> {
    if !installed(db)? {
        return Ok(json!({"notes":[],"next_before":null}));
    }
    let mut stmt=db.prepare("WITH visible AS (
        SELECT * FROM thread_notes WHERE thread_id=?1 AND
        (id<=?5 OR attempt_id IN (SELECT id FROM attempts WHERE run_id=?6)))
        SELECT json_object('note_id',n.id,'text',n.text,'author',n.author,'run',n.cited_run,
        'supersedes',n.supersedes,'replaced_by',later.id,'created_at',n.created_at,'attempt_id',n.attempt_id,
        'written_in',a.run_id,'model',r.model,'profile_sha256',r.profile_sha256,'rerun_of',i.rerun_of)
        FROM visible n LEFT JOIN visible later ON later.supersedes=n.id
        LEFT JOIN attempts a ON a.id=n.attempt_id LEFT JOIN runs r ON r.id=a.run_id
        LEFT JOIN prompt_inputs i ON i.run_id=a.run_id
        WHERE n.thread_id=?1 AND (?2 OR later.id IS NULL) AND (?3 IS NULL OR n.id<?3) ORDER BY n.id DESC LIMIT ?4")?;
    let mut items = stmt
        .query_map(
            params![thread, history, before, limit + 1, watermark, writer],
            |r| r.get::<_, String>(0),
        )?
        .map(|s| Ok(serde_json::from_str::<Value>(&s?)?))
        .collect::<Result<Vec<_>>>()?;
    let mut next = Value::Null;
    if items.len() > limit as usize {
        items.pop();
        next = items.last().unwrap()["note_id"].clone();
    }
    Ok(json!({"notes":items,"next_before":next}))
}

fn fits(remaining: &mut usize, item: &Value) -> bool {
    let size = item.to_string().chars().count() + 1;
    if size > *remaining {
        return false;
    }
    *remaining -= size;
    true
}

fn references(db: &Connection, id: i64) -> Result<Vec<Value>> {
    let mut stmt = db.prepare(
        "SELECT capability,output FROM attempts WHERE run_id=? AND status='completed' ORDER BY id",
    )?;
    let mut refs = Vec::new();
    for row in stmt.query_map([id], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
    })? {
        let (name, text) = row?;
        if matches!(
            Capability::from_name(&name),
            Some(
                Capability::DatasetCatalog
                    | Capability::ViewCatalog
                    | Capability::ResultPage
                    | Capability::RunInspect
                    | Capability::RunList
            )
        ) {
            continue;
        }
        for item in crate::runs::references(&name, &serde_json::from_str(&text)?) {
            if matches!(
                item["kind"].as_str(),
                Some("revision_id" | "link_id" | "result_id" | "view_id")
            ) && !refs.contains(&item)
            {
                refs.push(item);
            }
        }
    }
    Ok(refs)
}

fn assemble(db: &Connection, thread: i64, objective: &str, b: Budgets) -> Result<String> {
    let mut full = vec![];
    let mut reduced: Vec<Value> = vec![];
    let mut pad = vec![];
    let mut leaving = vec![];
    let mut older = None;
    let mut remaining = b.notes.saturating_sub(2);
    let mut note_before = None;
    let page = notes(db, thread, false, None, 1024)?;
    for n in page["notes"].as_array().unwrap() {
        let item =
            json!({"note_id":n["note_id"],"author":n["author"],"text":n["text"],"run":n["run"]});
        if !fits(&mut remaining, &item) {
            note_before = n["note_id"].as_i64();
            break;
        }
        pad.push(item);
    }
    let watermark = page["notes"][0]["note_id"].as_i64().unwrap_or(0);
    if let Some(id) = note_before {
        leaving.push(json!({"notes_through":id,"read":"note_read"}));
    }
    // A full notepad can displace old entries when the next note arrives.
    // Warn while the current note can still be read, even before overflow.
    if let Some(last) = pad.last()
        && (note_before.is_some() || remaining < last.to_string().chars().count())
    {
        leaving.push(json!({"note":last["note_id"]}));
    }
    let mut remaining = b.full.saturating_sub(2);
    let mut short = b.reduced.saturating_sub(2);
    // Reserve the known part of this prompt. The response length cannot
    // be known at admission, so notices are forecasts, never token claims.
    let mut forecast = remaining;
    let current_fits_full = fits(
        &mut forecast,
        &json!({"run_id":0,"prompt":objective,"status":"completed","answer":"","references":[]}),
    );
    if !current_fits_full {
        forecast = 0;
    }
    let mut compact = false;
    let mut stmt=db.prepare("SELECT id,objective,status,result,model FROM runs WHERE thread_id=? AND actor='wallace' AND status!='running' ORDER BY id DESC")?;
    let mut rows = stmt.query([thread])?;
    while let Some(row) = rows.next()? {
        let id: i64 = row.get(0)?;
        let status: String = row.get(2)?;
        let mut item = json!({"run_id":id,"status":status,"references":references(db,id)?});
        if !compact {
            let mut entry = item.clone();
            entry["model"] = json!(row.get::<_, Option<String>>(4)?);
            entry["prompt"] = json!(row.get::<_, String>(1)?);
            let result = row.get::<_, Option<String>>(3)?;
            if status == "completed" {
                entry["answer"] = json!(result.map(|s| crate::threads::answer(&s)));
            } else {
                entry["failure"] = json!(result);
            }
            if fits(&mut remaining, &entry) {
                if !fits(&mut forecast, &entry) {
                    forecast = 0;
                    leaving.push(json!({"run":id}));
                }
                full.push(entry);
                continue;
            }
            compact = true;
            if full.is_empty() {
                leaving.push(json!({"run":id,"tier":"no longer fits in full"}));
            }
        }
        // Preserve the prompt in the reduced tier as space allows.
        let prompt: String = row.get(1)?;
        item["prompt"] = json!(prompt);
        if !fits(&mut short, &item) {
            older = Some(id);
            break;
        }
        reduced.push(item);
    }
    // Simulate the reduced tier after projected full-tier evictions.
    let mut next = b.reduced.saturating_sub(2);
    // When this prompt alone exceeds the full tier, its compact entry
    // leads the reduced tier at the next admission.
    if !current_fits_full
        && !fits(
            &mut next,
            &json!({"run_id":0,"prompt":objective,"status":"completed","references":[]}),
        )
    {
        next = 0;
    }
    for entry in &full {
        if leaving.iter().any(|v| v["run"] == entry["run_id"]) {
            let compact = json!({"prompt":entry["prompt"],"status":entry["status"],
                "references":entry["references"],"run_id":entry["run_id"]});
            if !fits(&mut next, &compact) {
                next = 0;
            }
        }
    }
    for entry in &reduced {
        if !fits(&mut next, entry) {
            next = 0;
            leaving.push(json!({"reduced_run":entry["run_id"]}));
        }
    }
    // Compare against the last fresh admission. A replay has its own
    // frozen timeline and does not advance this baseline.
    let previous: Option<String> = db
        .query_row(
            "SELECT context FROM prompt_inputs i JOIN runs r ON r.id=i.run_id
        WHERE r.thread_id=? AND i.rerun_of IS NULL ORDER BY i.run_id DESC LIMIT 1",
            [thread],
            |r| r.get(0),
        )
        .optional()?;
    let mut evicted = vec![];
    if let Some(previous) = previous {
        let prior: Value = serde_json::from_str(&previous)?;
        for (tier, field, current) in [
            ("full", "run_id", &full),
            ("reduced", "run_id", &reduced),
            ("notes", "note_id", &pad),
        ] {
            for old in prior[tier].as_array().into_iter().flatten() {
                let id = &old[field];
                if !current.iter().any(|item| &item[field] == id) {
                    evicted.push(json!({"from":tier,"id":id}));
                }
            }
        }
    }
    Ok(json!({"thread":thread,"evicted":evicted,"note_watermark":watermark,"notes":pad,"older_notes_through":note_before,"full":full,"reduced":reduced,
        "older_before":older.map(|id|id+1),"leaving":leaving}).to_string())
}

pub(crate) fn capture(
    db: &Connection,
    id: i64,
    thread: i64,
    objective: &str,
    profile: &Profile,
    replay: Option<i64>,
) -> Result<(String, Temperament)> {
    let (source, t) = temperament(profile)?;
    let context = if let Some(original) = replay {
        let (data,hash):(String,String)=db.query_row("SELECT i.context,i.context_digest FROM prompt_inputs i JOIN runs r ON i.run_id=r.id
            WHERE r.id=? AND r.thread_id=? AND r.objective=? AND r.actor='wallace' AND r.status!='running'",
            params![original,thread,objective],|r|Ok((r.get(0)?,r.get(1)?))).context("rerun needs the exact original prompt in its thread")?;
        ensure!(digest(&data) == hash, "stored context digest mismatch");
        data
    } else {
        assemble(
            db,
            thread,
            objective,
            profile.budgets.clone().unwrap_or_default(),
        )?
    };
    db.execute("INSERT INTO prompt_inputs(run_id,rerun_of,context,context_digest,temperament,temperament_digest,style_digest)
        VALUES(?,?,?,?,?,?,?)",params![id,replay,context,digest(&context),source,digest(source),t.style.as_deref().map(digest)])?;
    Ok((context, t))
}

impl crate::Coordinator {
    pub fn handoff_due(&self, run: &crate::Run) -> Result<bool> {
        Ok(self.lock()?.query_row("SELECT json_array_length(context,'$.leaving')>0 AND NOT EXISTS(
            SELECT 1 FROM attempts WHERE run_id=?1 AND capability='note_write' AND status='completed')
            FROM prompt_inputs WHERE run_id=?1",[run.id],|r|r.get(0))?)
    }
    pub fn check_handoff(&self, run: &crate::Run) -> Result<()> {
        ensure!(
            !self.handoff_due(run)?,
            "missing handoff: Wallace did not record a note before context rolled"
        );
        Ok(())
    }
    /// Only read-only built-ins governed entirely by the local effect policy
    /// participate. Argument-sensitive policy and registered tools stay out.
    pub fn permitted_choices(&self, run: &crate::Run) -> Result<Vec<String>> {
        let mut names = vec![];
        for cap in Capability::ALL {
            if matches!(cap.effect(), "read_source" | "read_records")
                && crules::decide(run.actor.name(), cap.effect(), false, run.full_granted)?.allowed
            {
                names.push(cap.name().to_owned());
            }
        }
        Ok(names)
    }
    pub fn last_action(&self, run: &crate::Run) -> Result<Option<(String, bool)>> {
        Ok(self.lock()?.query_row("SELECT capability,status='completed' FROM attempts WHERE run_id=? ORDER BY id DESC LIMIT 1",
            [run.id],|r|Ok((r.get(0)?,r.get(1)?))).optional()?)
    }
    /// Records what the model reported for one turn of `run`. A count the
    /// provider did not report stays empty.
    pub fn record_turn(
        &self,
        run: &crate::Run,
        turn: usize,
        input_tokens: Option<u64>,
        output_tokens: Option<u64>,
        finish_reason: Option<&str>,
    ) -> Result<()> {
        let count = |tokens: Option<u64>| tokens.and_then(|n| i64::try_from(n).ok());
        self.lock()?.execute(
            "INSERT INTO model_turns(run_id,turn,input_tokens,output_tokens,finish_reason)
             VALUES(?,?,?,?,?)",
            params![
                run.id,
                turn,
                count(input_tokens),
                count(output_tokens),
                finish_reason
            ],
        )?;
        Ok(())
    }
    pub fn record_choice(&self, run: &crate::Run, turn: usize, decision: Value) -> Result<()> {
        self.lock()?.execute(
            "INSERT INTO tool_choices(run_id,turn,decision) VALUES(?,?,?)",
            params![run.id, turn, decision.to_string()],
        )?;
        Ok(())
    }
}

fn observed(db: &Connection, id: i64) -> Result<Value> {
    let mut stmt=db.prepare("SELECT capability,count(*),sum(status!='completed') FROM attempts WHERE run_id=? GROUP BY capability ORDER BY capability")?;
    let counts = stmt
        .query_map([id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, u32>(1)?,
                r.get::<_, u32>(2)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let total = counts.iter().map(|x| x.1).sum::<u32>();
    let entropy = counts
        .iter()
        .map(|x| {
            let p = x.1 as f64 / total as f64;
            -p * p.log2()
        })
        .sum::<f64>();
    Ok(
        json!({"attempts":total,"distinct_tools":counts.len(),"tool_entropy_bits":entropy,
        "noncompleted_attempts":counts.iter().map(|x|x.2).sum::<u32>(),
        "verification_rate":null,"abandon_rate":null,"cost_per_verified_claim":null,
        "unavailable":"no verified claim or abandonment labels in these receipts"}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Actor, Coordinator, Prompt};
    fn open(dir: &Path) -> Result<Coordinator> {
        Coordinator::open(
            dir,
            1024,
            crate::HostConfig {
                execution_slots: 1,
                compiled_cache_bytes: 1,
                max_input_bytes: 1024,
                limits: crate::DEFAULT_LIMITS,
            },
        )
    }
    fn start(
        c: &Coordinator,
        thread: Option<i64>,
        text: &str,
        replay: Option<i64>,
    ) -> Result<(crate::Run, crate::Admission)> {
        c.begin_prompt(
            Actor::Wallace,
            text,
            false,
            &Prompt {
                thread,
                model: Some("test"),
                preamble: "fixed",
                rerun_of: replay,
            },
        )
    }
    #[test]
    fn notes_and_inputs_preserve_lineage_and_scope() -> Result<()> {
        let d = tempfile::tempdir()?;
        let state = d.path();
        let c = open(state)?;
        let (first, a) = start(&c, None, "what? ", None)?;
        let t = Some(a.thread);
        c.finish(&first, false, "offline")?;
        let (second, b) = start(&c, t, "more", None)?;
        assert!(b.context.contains("offline"));
        let note = c.call(
            &second,
            Capability::NoteWrite,
            json!({"text":"unverified","run":first.id}),
        )?;
        let id = &note["result"]["note_id"];
        assert!(
            c.call(
                &second,
                Capability::NoteWrite,
                json!({"text":"bad","run":999})
            )
            .is_err()
        );
        assert!(
            c.call(&second, Capability::NoteRead, json!({"thread":2}))
                .is_err()
        );
        c.finish(&second, true, r#"{"answer":"ok"}"#)?;
        let (other, isolated) = start(&c, None, "other", None)?;
        assert!(!isolated.context.contains("unverified"));
        assert!(
            c.call(
                &other,
                Capability::NoteWrite,
                json!({"text":"bad","run":other.id,"supersedes":id})
            )
            .is_err()
        );
        assert!(
            c.call(&other, Capability::RunInspect, json!({"run":second.id}))
                .is_err()
        );
        c.finish(&other, true, "done")?;
        assert!(start(&c, Some(isolated.thread), "more", Some(second.id)).is_err());
        let (again, copy) = start(&c, t, "more", Some(second.id))?;
        assert_eq!(copy.context, b.context);
        let before = c.call(&again, Capability::NoteRead, json!({"history":true}))?;
        assert_eq!(before["result"]["notes"], json!([]));
        c.call(
            &again,
            Capability::NoteWrite,
            json!({"text":"corrected","run":first.id,"supersedes":id}),
        )?;
        let current = c.call(&again, Capability::NoteRead, json!({}))?;
        assert_eq!(current["result"]["notes"][0]["rerun_of"], second.id);
        assert_eq!(current["result"]["notes"].as_array().unwrap().len(), 1);
        let history = c.call(&again, Capability::NoteRead, json!({"history":true}))?;
        assert_eq!(history["result"]["notes"].as_array().unwrap().len(), 1);
        c.finish(&again, true, "done")?;
        let (next, input) = start(&c, t, "new", None)?;
        let history = c.call(&next, Capability::NoteRead, json!({"history":true}))?;
        assert_eq!(history["result"]["notes"].as_array().unwrap().len(), 2);
        assert!(input.context.contains("corrected"));
        assert!(!input.context.contains("unverified"));
        c.finish(&next, true, "done")?;
        let db = c.lock()?;
        assert!(db.execute("DELETE FROM thread_notes", []).is_err());
        assert!(
            db.execute("UPDATE prompt_inputs SET context='{}'", [])
                .is_err()
        );
        assert!(
            db.execute("UPDATE thread_notes SET text='edited'", [])
                .is_err()
        );
        Ok(())
    }
    #[test]
    fn reduced_only_history_forecasts_the_next_prompt() -> Result<()> {
        let dir = tempfile::tempdir()?;
        crate::thread_new(
            dir.path(),
            &serde_json::from_value(json!({"model":"test",
            "budgets":{"full":0,"reduced":100,"notes":200}}))?,
        )?;
        let c = open(dir.path())?;
        let (first, _) = start(&c, Some(1), "first", None)?;
        c.finish(&first, true, "one")?;
        let (_, a) = start(&c, Some(1), "second", None)?;
        let context: Value = serde_json::from_str(&a.context)?;
        assert_eq!(context["reduced"][0]["run_id"], first.id);
        assert!(
            context["leaving"]
                .as_array()
                .unwrap()
                .contains(&json!({"reduced_run":first.id}))
        );
        Ok(())
    }

    #[test]
    fn a_note_without_a_citation_cites_the_current_run() -> Result<()> {
        let d = tempfile::tempdir()?;
        let dir = d.path();
        crate::thread_new(dir, &serde_json::from_value(json!({"model":"test"}))?)?;
        let c = open(dir)?;
        let (run, _) = start(&c, Some(1), "first", None)?;
        let saved = c.call(&run, Capability::NoteWrite, json!({"text":"keep"}))?;
        assert_eq!(saved["result"]["run"], run.id);
        let refused = c.call(&run, Capability::NoteWrite, json!({"text":"keep","run":99}));
        assert!(format!("{:#}", refused.unwrap_err()).contains("omit run"));
        Ok(())
    }

    #[test]
    fn pressure_requires_a_committed_note_and_preserves_pointers() -> Result<()> {
        let d = tempfile::tempdir()?;
        let dir = d.path();
        crate::thread_new(
            dir,
            &serde_json::from_value(
                json!({"model":"test","budgets":{"full":160,"reduced":130,"notes":200}}),
            )?,
        )?;
        let c = open(dir)?;
        let (r, _) = start(&c, Some(1), "😀", None)?;
        c.finish(&r, true, "one")?;
        let (r, a) = start(&c, Some(1), "what happened next?", None)?;
        let v: Value = serde_json::from_str(&a.context)?;
        assert_eq!(v["full"][0]["run_id"], 1);
        assert!(c.check_handoff(&r).is_err());
        c.call(&r, Capability::NoteWrite, json!({"text":"keep","run":1}))?;
        c.check_handoff(&r)?;
        c.finish(&r, true, "second")?;
        let (r, a) = start(&c, Some(1), "again", None)?;
        let v: Value = serde_json::from_str(&a.context)?;
        assert_eq!(v["reduced"][0]["run_id"], 1);
        assert_eq!(v["evicted"][0], json!({"from":"full","id":1}));
        assert_eq!(v["notes"][0]["text"], "keep");
        c.finish(&r, false, "failed")?;
        let (_, a) = start(&c, Some(1), "again", None)?;
        let v: Value = serde_json::from_str(&a.context)?;
        assert_eq!(v["older_before"], 2);
        Ok(())
    }
}
