//! Operator-registered Vact components: artifacts, registration, discovery,
//! and supervised calls.
//!
//! ## Ownership
//!
//! CPM owns the durable record: artifact rows, approved releases, attempts,
//! and receipts. Bytes live under `<state>/artifacts/<algorithm>/<hex>` and
//! are published there before any SQL row refers to them. `cruntime::vact`
//! verifies releases and executes calls but writes nothing durable.
//!
//! ## A call
//!
//! 1. Admission, one short transaction: resolve the tool to an approved
//!    release, pin that release and the input artifact, evaluate
//!    `policies/local-components.star`, and insert a `queued` attempt.
//! 2. Wait for a runtime execution slot with no database lock held.
//! 3. Mark the attempt `running` (short transaction), then execute outside
//!    the lock.
//! 4. Publish output bytes by digest, then commit outputs, receipt, and the
//!    attempt's final status in one short transaction.
//!
//! Steps 3 and 4 first check that the attempt and its run are still open, so
//! work that finishes after a cancellation records nothing.
//!
//! A process that stops between steps leaves a `queued` or `running`
//! attempt; the next writer marks it `interrupted`.

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};
use cruntime::vact::{
    self, Completed, ComponentFailure, ComponentRelease, ContentDigest, ContractId, InputArtifact,
    Invocation, Keyring,
};
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use sact::contract::Execution;
use sact::{ComponentArgs, ComponentTool, DERIVE_ARTIFACT, component_tool_name};
use serde_json::{Value, json};
use tempfile::NamedTempFile;

use crate::documents;
use crate::local::{Actor, Coordinator, Run, database_path, ensure_unsettled, finish_attempt};

impl Coordinator {
    /// Copies a local file into the artifact store and records it. Returns
    /// the digest a caller passes as a component input.
    pub fn add_artifact(&self, path: &Path) -> Result<Value> {
        let mut file = File::open(path).with_context(|| format!("open {}", path.display()))?;
        let (digest, bytes) = put_reader(&self.state, &mut file)?;
        let label = vact::label(&digest);
        let origin = format!(
            "operator file {}",
            path.file_name().unwrap_or_default().to_string_lossy()
        );
        let db = self.lock()?;
        db.execute(
            "INSERT OR IGNORE INTO artifacts(digest, bytes, origin) VALUES(?1, ?2, ?3)",
            params![label, bytes, origin],
        )?;
        Ok(json!({"digest": label, "bytes": bytes}))
    }

    /// Verifies a signed `grundyctl` release and approves it on the operator's
    /// authority. Registration is data: no rebuild of Grundyoke is involved.
    pub fn register_release(
        &self,
        release_path: &Path,
        objects: &Path,
        keyring_path: &Path,
    ) -> Result<Value> {
        let release_json = fs::read_to_string(release_path)
            .with_context(|| format!("read release {}", release_path.display()))?;
        let keyring = Keyring::from_json(
            &fs::read_to_string(keyring_path)
                .with_context(|| format!("read keyring {}", keyring_path.display()))?,
        )?;
        self.record_release(&release_json, objects, &keyring, None)
    }

    pub(crate) fn record_release(
        &self,
        release_json: &str,
        objects: &Path,
        keyring: &Keyring,
        origin: Option<crate::sources::Origin<'_>>,
    ) -> Result<Value> {
        let verified = vact::verify_release(release_json, objects, keyring)?;
        self.host
            .check_component(&verified.component_bytes)
            .context("the release's component does not compile or link against this host")?;
        let release = &verified.release;
        let descriptor = &release.descriptor;
        ensure!(
            descriptor.catalog.display_name.trim() != release.component_id,
            "component display name must differ from its ID"
        );
        let key_name = keyring.name(&release.descriptor_ref.signing_key_id)?;
        let objects = [
            (
                &verified.descriptor_bytes,
                release.descriptor_ref.object.digest(),
                "descriptor",
            ),
            (
                &verified.wit_bytes,
                descriptor.wit_contract.digest(),
                "WIT contract",
            ),
            (
                &verified.component_bytes,
                descriptor.artifact.digest(),
                "component",
            ),
        ];
        for (bytes, digest, _) in &objects {
            put_bytes(&self.state, bytes, digest)?;
        }

        let tool = component_tool_name(&release.component_id);
        ensure!(
            sact::Capability::from_name(&tool).is_none(),
            "tool name {tool} is already a built-in"
        );
        let descriptor_digest = vact::label(release.descriptor_ref.object.digest());
        let mut db = self.lock()?;
        let tx = db.transaction()?;
        if let Some((key, name)) = owner(&tx, &release.component_id)? {
            ensure!(
                key == verified.signing_public_key,
                "{} belongs to {name} ({})",
                release.component_id,
                vact::fingerprint(&key)?
            );
        }
        if let Some((id, existing)) = tx
            .query_row(
                "SELECT id, descriptor_digest FROM component_releases WHERE component_id=?1 AND version=?2",
                params![release.component_id, release.version],
                |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?)),
            )
            .optional()?
        {
            ensure!(
                existing == descriptor_digest,
                "{}@{} is already registered with descriptor {existing}; a release version cannot change",
                release.component_id,
                release.version
            );
            let summary = release_summary(&tx, id)?;
            return Ok(json!({"already_registered": true, "release": summary}));
        }
        if let Some(other) = tx
            .query_row(
                "SELECT component_id FROM component_releases WHERE tool=?1 AND component_id<>?2 LIMIT 1",
                params![tool, release.component_id],
                |row| row.get::<_, String>(0),
            )
            .optional()?
        {
            bail!("tool name {tool} is already used by component {other}");
        }
        for (bytes, digest, label) in &objects {
            tx.execute(
                "INSERT OR IGNORE INTO artifacts(digest, bytes, origin) VALUES(?1, ?2, ?3)",
                params![
                    vact::label(digest),
                    bytes.len() as u64,
                    format!("{label} of {}@{}", release.component_id, release.version)
                ],
            )?;
        }
        let approval = match &origin {
            None => Some("operator".to_owned()),
            Some(o) => o
                .auto_run
                .map(|id| format!("source:{} auto-approve (set by run {id})", o.name)),
        };
        tx.execute(
            "INSERT INTO component_releases(component_id, version, tool, abi, effect,
                descriptor_digest, artifact_digest, wit_digest, signing_key_id,
                signing_public_key, release, approved_by,approved_at,status,source,registered_by_attempt,index_digest,signing_key_name)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12,
               CASE WHEN ?12 IS NOT NULL THEN strftime('%Y-%m-%dT%H:%M:%fZ','now') END,
               CASE WHEN ?12 IS NULL THEN 'staged' ELSE 'approved' END,?13,?14,?15,?16)",
            params![
                release.component_id,
                release.version,
                tool,
                descriptor.abi.as_str(),
                DERIVE_ARTIFACT,
                descriptor_digest,
                vact::label(descriptor.artifact.digest()),
                vact::label(descriptor.wit_contract.digest()),
                release.descriptor_ref.signing_key_id,
                verified.signing_public_key,
                release_json,
                approval,
                origin.as_ref().map(|o|o.name),
                origin.as_ref().map(|o|o.attempt),
                origin.as_ref().map(|o|o.index),
                key_name,
            ],
        )?;
        let summary = release_summary(&tx, tx.last_insert_rowid())?;
        tx.commit()?;
        Ok(json!({"already_registered": false, "release": summary}))
    }

    /// Tools for approved component releases.
    pub fn registered_tools(&self) -> Result<Vec<ComponentTool>> {
        let db = self.lock()?;
        let mut statement = db.prepare(
            "SELECT r.tool, r.release,
                (SELECT group_concat(v.version, ', ') FROM component_releases v
                 WHERE v.tool=r.tool AND v.status='approved' AND v.abi=?1)
             FROM component_releases r
             WHERE r.id=(SELECT v.id FROM component_releases v
                         WHERE v.tool=r.tool AND v.status='approved' AND v.abi=?1
                         ORDER BY julianday(v.approved_at) DESC, v.id DESC LIMIT 1)
             ORDER BY r.tool",
        )?;
        // Releases built for a retired ABI (such as `valle:vact@1.0.0`) stay
        // recorded but are no longer offered as tools.
        let rows = statement.query_map([capability_abi()], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })?;
        let mut tools = Vec::new();
        for row in rows {
            let (name, release, versions) = row?;
            let release: ComponentRelease = serde_json::from_str(&release)?;
            let descriptor = &release.descriptor;
            let list = |contracts: &std::collections::BTreeSet<ContractId>| {
                contracts
                    .iter()
                    .map(ContractId::as_str)
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            let accepts = descriptor
                .accepts
                .iter()
                .map(|contract| contract.as_str().to_owned())
                .collect();
            tools.push(ComponentTool {
                contract: ComponentTool::registered_contract(
                    &name,
                    DERIVE_ARTIFACT,
                    Execution::Component,
                    accepts,
                ),
                name,
                description: format!(
                    "{}: {} Input: the digest of one Grundyoke artifact with contract {}. Output: {} written as a new artifact; the call returns a committed receipt with the output digest, input digest, and exact release, not the data itself. Release {}@{} ({}), approved versions: {}.",
                    descriptor.catalog.display_name,
                    descriptor.catalog.description,
                    list(&descriptor.accepts),
                    list(&descriptor.emits),
                    release.component_id,
                    release.version,
                    descriptor.abi.as_str(),
                    versions,
                ),
                effect: DERIVE_ARTIFACT,
            });
        }
        Ok(tools)
    }

    /// Supervises one component call. See the module documentation for the
    /// transaction boundaries.
    pub async fn invoke(
        self: &Arc<Self>,
        run: &Run,
        tool: String,
        arguments: Value,
    ) -> Result<Value> {
        let (run_id, actor) = (run.id, run.actor);
        let admitted = self
            .blocking(move |this, db| this.admit(db, run_id, actor, &tool, arguments))
            .await?;
        let attempt_id = admitted.attempt_id;

        let slot = self.host.acquire().await;
        let acquired = epoch_ms();
        let active = slot.active_at_start;
        self.blocking(move |_, db| start(db, attempt_id, acquired, active))
            .await?;

        let descriptor = &admitted.release.descriptor;
        let component_path = artifact_path(&self.state, descriptor.artifact.digest());
        let wit_path = artifact_path(&self.state, descriptor.wit_contract.digest());
        let result = self
            .host
            .run(
                &slot,
                Invocation {
                    descriptor,
                    component_path: &component_path,
                    wit_path: &wit_path,
                    input: admitted.input,
                    job_id: format!("grundyoke-attempt-{attempt_id}"),
                    execution_id: attempt_id.to_string(),
                    trace_id: format!("grundyoke-run-{run_id}"),
                    binding_id: admitted.tool,
                },
            )
            .await;
        let released = epoch_ms();
        drop(slot);
        self.blocking(move |this, db| this.complete(db, attempt_id, released, result))
            .await
    }

    fn admit(
        &self,
        db: &mut Connection,
        run_id: i64,
        actor: Actor,
        tool: &str,
        arguments: Value,
    ) -> Result<Admitted> {
        let tx = db.transaction()?;
        let active: bool = tx.query_row(
            "SELECT status='running' FROM runs WHERE id=?1",
            [run_id],
            |row| row.get(0),
        )?;
        ensure!(active, "this run has ended");
        let args = serde_json::from_value::<ComponentArgs>(arguments.clone());
        let requested_version = args.as_ref().ok().and_then(|args| args.version.clone());
        // Prefer an approved release; an unapproved match is still selected so
        // the policy records why it was refused.
        let found = tx
            .query_row(
                "SELECT id, version, status, effect, release, abi FROM component_releases
                 WHERE tool=?1 AND (?2 IS NULL OR version=?2)
                 ORDER BY abi=?3 DESC, status='approved' DESC, julianday(approved_at) DESC, id DESC LIMIT 1",
                params![tool, requested_version, capability_abi()],
                |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, String>(4)?,
                        row.get::<_, String>(5)?,
                    ))
                },
            )
            .optional()?;
        let Some((release_id, version, status, effect, release, abi)) = found else {
            let registered = tx
                .prepare("SELECT 1 FROM component_releases WHERE tool=?1")?
                .exists([tool])?;
            // Nothing runs, and the call is still recorded.
            let (status, error) = match &requested_version {
                Some(version) if registered => (
                    "failed",
                    json!({"error": format!("no registered release of {tool} has version {version}"),
                           "error_kind": "invalid_arguments"}),
                ),
                _ => (
                    "denied",
                    json!({"error": format!("unknown Grundyoke capability {tool}")}),
                ),
            };
            let message = error["error"].as_str().unwrap_or_default().to_owned();
            let attempt_id = crate::diagnostics::record_refused(
                &tx,
                run_id,
                tool,
                &arguments,
                self.component_policy_sha256.as_str(),
                status,
                &error,
            )?;
            tx.commit()?;
            bail!("attempt {attempt_id} {status}: {message}");
        };
        tx.execute(
            "INSERT INTO attempts(run_id, capability, version, arguments, effect, policy_sha256, status)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, 'queued')",
            params![
                run_id,
                tool,
                version,
                arguments.to_string(),
                effect,
                self.component_policy_sha256
            ],
        )?;
        let attempt_id = tx.last_insert_rowid();

        let mut decision = match crules::decide_component(actor.name(), &effect, &status) {
            Ok(decision) => decision,
            Err(error) => {
                let error = format!("policy evaluation: {error:#}");
                finish_attempt(&tx, attempt_id, "failed", &json!({"error": error}))?;
                tx.commit()?;
                bail!("attempt {attempt_id} failed: {error}");
            }
        };
        if status == "staged" {
            let (source, time): (String, String) = tx.query_row(
                "SELECT source,registered_at FROM component_releases WHERE id=?",
                [release_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?;
            decision.allowed = false;
            decision.reason = format!(
                "staged by source {source} at {time}. Run grundyoke source approve {source} --release {}@{version}",
                serde_json::from_str::<Value>(&release)?["component_id"]
                    .as_str()
                    .context("missing component ID")?
            );
        }
        tx.execute(
            "UPDATE attempts SET decision=?1 WHERE id=?2",
            params![decision.reason, attempt_id],
        )?;
        if !decision.allowed {
            finish_attempt(
                &tx,
                attempt_id,
                "denied",
                &json!({"error": decision.reason}),
            )?;
            tx.commit()?;
            bail!("attempt {attempt_id} denied: {}", decision.reason);
        }
        let pinned = (|| -> Result<_> {
            ensure!(
                abi == capability_abi(),
                "{tool}@{version} was built for the retired ABI {abi}; rebuild it against \
                 capability-sdk ({}) and register it with grundyctl under a new version",
                capability_abi()
            );
            let release: ComponentRelease = serde_json::from_str(&release)?;
            let args =
                args.map_err(|error| crate::diagnostics::InvalidArguments(error.to_string()))?;
            let digest = vact::parse_label(&args.input).map_err(|_| {
                crate::diagnostics::InvalidArguments(
                    "input must be an artifact digest such as blake3:<64 hex>".into(),
                )
            })?;
            let bytes: u64 = tx
                .query_row(
                    "SELECT bytes FROM artifacts WHERE digest=?1",
                    [vact::label(&digest)],
                    |row| row.get(0),
                )
                .optional()?
                .ok_or_else(|| {
                    crate::diagnostics::InvalidArguments(format!(
                        "Grundyoke holds no artifact {}",
                        args.input
                    ))
                })?;
            let accepts = &release.descriptor.accepts;
            let contract = match args.contract {
                Some(contract) => ContractId::declared(contract)?,
                None if accepts.len() == 1 => accepts.iter().next().cloned().expect("one contract"),
                None => {
                    return Err(crate::diagnostics::InvalidArguments(format!(
                        "contract is required; this release accepts {}",
                        accepts
                            .iter()
                            .map(ContractId::as_str)
                            .collect::<Vec<_>>()
                            .join(", ")
                    ))
                    .into());
                }
            };
            crate::diagnostics::ensure_argument!(
                accepts.contains(&contract),
                "this release does not accept {}",
                contract.as_str()
            );
            Ok((release, digest, bytes, contract))
        })();
        let (release, digest, bytes, contract) = match pinned {
            Ok(pinned) => pinned,
            Err(error) => {
                finish_attempt(
                    &tx,
                    attempt_id,
                    "failed",
                    &crate::diagnostics::error_output(&error),
                )?;
                tx.commit()?;
                bail!("attempt {attempt_id} failed: {error:#}");
            }
        };

        tx.execute(
            "INSERT INTO component_calls(attempt_id, release_id, input_digest, input_bytes, input_contract)
             VALUES(?1, ?2, ?3, ?4, ?5)",
            params![attempt_id, release_id, vact::label(&digest), bytes, contract.as_str()],
        )?;
        tx.commit()?;
        Ok(Admitted {
            attempt_id,
            tool: tool.to_owned(),
            input: InputArtifact {
                path: artifact_path(&self.state, &digest),
                digest,
                size_bytes: bytes,
                contract,
            },
            release,
        })
    }

    fn complete(
        &self,
        db: &mut Connection,
        attempt_id: i64,
        released: i64,
        result: Result<Completed, ComponentFailure>,
    ) -> Result<Value> {
        // Output bytes are published before the transaction that refers to
        // them. A crash in between leaves an unreferenced file, never a
        // receipt that points at missing bytes.
        let published = result
            .map_err(|failure| json!({"code": failure.code, "message": failure.message, "retryable": failure.retryable}))
            .and_then(|completed| {
                for output in &completed.outputs {
                    if output.contract.as_str() == sact::document::TEXT_CONTRACT {
                        documents::parse(&output.bytes).map_err(|error| {
                            json!({"code": "invalid_document_text", "message": error.to_string(), "retryable": false})
                        })?;
                    }
                }
                let outputs = completed
                    .outputs
                    .iter()
                    .map(|output| {
                        let (digest, bytes) = put_reader(&self.state, &mut output.bytes.as_ref())?;
                        Ok((output, digest, bytes))
                    })
                    .collect::<Result<Vec<_>>>()
                    .map_err(|error| json!({"code": "output_publication_failed", "message": format!("{error:#}"), "retryable": true}))?;
                Ok((completed.compiled_cache, completed.fuel_consumed, completed.limits.clone(), outputs
                    .into_iter()
                    .map(|(output, digest, bytes)| (output.contract.clone(), output.emitted_records, digest, bytes))
                    .collect::<Vec<_>>()))
            });

        // A cancellation recorded meanwhile keeps its status. Output bytes
        // stay in the content-addressed store without an output row.
        let tx = db.transaction()?;
        ensure_unsettled(&tx, attempt_id, "running")?;
        tx.execute(
            "UPDATE component_calls SET released_at=strftime('%Y-%m-%dT%H:%M:%fZ', ?1 / 1000.0, 'unixepoch')
             WHERE attempt_id=?2",
            params![released, attempt_id],
        )?;
        match published {
            Err(error) => {
                tx.execute(
                    "UPDATE component_calls SET finished_at=strftime('%Y-%m-%dT%H:%M:%fZ','now'),
                        failure_code=?1 WHERE attempt_id=?2",
                    params![error["code"].as_str(), attempt_id],
                )?;
                let output = json!({
                    "error": error,
                    "error_kind": "component_failure",
                    "component": failed_component(&tx, attempt_id, error["code"].as_str().unwrap_or_default())?,
                });
                finish_attempt(&tx, attempt_id, "failed", &output)?;
                tx.commit()?;
                bail!(
                    "attempt {attempt_id} failed: {}: {}",
                    error["code"].as_str().unwrap_or_default(),
                    error["message"].as_str().unwrap_or_default()
                )
            }
            Ok((cache, fuel, limits, outputs)) => {
                for (ordinal, (contract, records, digest, bytes)) in outputs.iter().enumerate() {
                    let label = vact::label(digest);
                    tx.execute(
                        "INSERT OR IGNORE INTO artifacts(digest, bytes, origin) VALUES(?1, ?2, ?3)",
                        params![label, bytes, format!("output of attempt {attempt_id}")],
                    )?;
                    tx.execute(
                        "INSERT INTO component_outputs VALUES(?1, ?2, ?3, ?4, ?5, ?6)",
                        params![
                            attempt_id,
                            ordinal as i64,
                            contract.as_str(),
                            label,
                            bytes,
                            records
                        ],
                    )?;
                }
                tx.execute(
                    "UPDATE component_calls SET finished_at=strftime('%Y-%m-%dT%H:%M:%fZ','now'),
                        compiled_cache=?1, fuel_consumed=?2, limits=?3 WHERE attempt_id=?4",
                    params![
                        cache.as_str(),
                        fuel,
                        serde_json::to_string(&limits)?,
                        attempt_id
                    ],
                )?;
                let output =
                    json!({"attempt_id": attempt_id, "receipt": receipt(&tx, attempt_id)?});
                finish_attempt(&tx, attempt_id, "completed", &output)?;
                tx.commit()?;
                Ok(output)
            }
        }
    }

    /// Runs a short database step on the blocking pool so no async worker
    /// waits on the SQLite mutex. Callers queue on an async gate first, so a
    /// burst of calls waits as futures instead of parking one blocking-pool
    /// thread each on the mutex.
    pub(crate) async fn blocking<T: Send + 'static>(
        self: &Arc<Self>,
        step: impl FnOnce(&Self, &mut Connection) -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let _turn = self
            .db_gate
            .acquire()
            .await
            .context("CPM database gate closed")?;
        let this = Arc::clone(self);
        tokio::task::spawn_blocking(move || {
            let mut db = this.lock()?;
            step(&this, &mut db)
        })
        .await
        .context("CPM worker ended unexpectedly")?
    }
}

/// What failed, for diagnostics: the release, its source, the kind of
/// failure and a fixed remedy for that kind.
fn failed_component(db: &Connection, attempt_id: i64, code: &str) -> Result<Value> {
    let source = if crate::sources::installed(db)? {
        "r.source"
    } else {
        "NULL"
    };
    let (component_id, version, artifact, source): (String, String, String, Option<String>) = db
        .query_row(
            &format!(
                "SELECT r.component_id, r.version, r.artifact_digest, {source}
                 FROM component_calls c JOIN component_releases r ON r.id=c.release_id
                 WHERE c.attempt_id=?1"
            ),
            [attempt_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )?;
    let (kind, remedy) = failure_kind(code);
    Ok(
        json!({"component_id": component_id, "version": version, "artifact_digest": artifact,
              "source": source, "kind": kind, "remedy": remedy}),
    )
}

fn failure_kind(code: &str) -> (&'static str, &'static str) {
    match code {
        "fuel_exhausted" => (
            "limit",
            "Give it a smaller input, or approve a release with more fuel within the host ceiling.",
        ),
        "invocation_timeout" => (
            "timeout",
            "Give it a smaller input, or approve a release with a longer deadline within the host ceiling.",
        ),
        "component_trap" => (
            "trap",
            "The component crashed. Report it to its publisher with the input digest.",
        ),
        "unfinished_output" | "invalid_document_text" => (
            "bad_output",
            "The component produced unusable output. It needs a fixed release.",
        ),
        "output_publication_failed" => (
            "host",
            "Grundyoke could not store the output. Check free space and permissions, then retry.",
        ),
        "artifact_verification_failed"
        | "compile_failed"
        | "compiled_cache_poisoned"
        | "component_instantiation_failed"
        | "input_changed"
        | "invalid_invocation_limit" => (
            "host",
            "Grundyoke could not load or start it. Check the registered release and its files.",
        ),
        _ => (
            "guest",
            "The component reported this itself. Check that the input matches its contract.",
        ),
    }
}

/// Marks a queued call as running once it holds an execution slot.
fn start(db: &mut Connection, attempt_id: i64, acquired: i64, active: usize) -> Result<()> {
    let tx = db.transaction()?;
    ensure_unsettled(&tx, attempt_id, "queued")?;
    tx.execute(
        "UPDATE attempts SET status='running' WHERE id=?1",
        [attempt_id],
    )?;
    tx.execute(
        "UPDATE component_calls SET started_at=strftime('%Y-%m-%dT%H:%M:%fZ', ?1 / 1000.0, 'unixepoch'),
            active_at_start=?2 WHERE attempt_id=?3",
        params![acquired, active as i64, attempt_id],
    )?;
    tx.commit()?;
    Ok(())
}

/// The component ABI this host links against.
fn capability_abi() -> &'static str {
    cruntime::vact::ABI
}

fn epoch_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as i64)
}

struct Admitted {
    attempt_id: i64,
    tool: String,
    input: InputArtifact,
    release: ComponentRelease,
}

fn owner(db: &Connection, component: &str) -> Result<Option<(String, String)>> {
    let name = if crate::sources::installed(db)? {
        "coalesce(signing_key_name,signing_key_id)"
    } else {
        "signing_key_id"
    };
    Ok(db.query_row(&format!("SELECT signing_public_key,{name} FROM component_releases WHERE component_id=? ORDER BY id LIMIT 1"),[component],|r|Ok((r.get(0)?,r.get(1)?))).optional()?)
}

pub(crate) fn release_summary(db: &Connection, id: i64) -> Result<Value> {
    let json: String = db.query_row(
        "SELECT json_object('release_id', id, 'component_id', component_id, 'version', version,
            'tool', tool, 'abi', abi, 'effect', effect, 'status', status,
            'descriptor', descriptor_digest, 'artifact', artifact_digest, 'wit_contract', wit_digest,
            'signing_key_id', signing_key_id, 'approved_by', approved_by, 'approved_at', approved_at)
         FROM component_releases WHERE id=?1",
        [id],
        |row| row.get(0),
    )?;
    let mut result: Value = serde_json::from_str(&json)?;
    if let Some((key, name)) = owner(
        db,
        result["component_id"]
            .as_str()
            .context("missing component")?,
    )? {
        result["owner"] = json!({"name":name,"fingerprint":vact::fingerprint(&key)?});
    }
    if crate::sources::installed(db)? {
        let extra:String=db.query_row("SELECT json_object('source',source,'registered_by_attempt',registered_by_attempt,'index_digest',index_digest,'registered_at',registered_at,'display_name',json_extract(release,'$.descriptor.catalog.display_name'),'signing_key_name',coalesce(signing_key_name,signing_key_id)) FROM component_releases WHERE id=?",[id],|r|r.get(0))?;
        result
            .as_object_mut()
            .unwrap()
            .extend(serde_json::from_str::<serde_json::Map<String, Value>>(
                &extra,
            )?);
    }
    Ok(result)
}

/// The committed receipt: exact release identity, pinned input, outputs, and
/// execution facts.
fn receipt(db: &Connection, attempt_id: i64) -> Result<Value> {
    let json: String = db.query_row(
        "SELECT json_object(
            'release', json_object('release_id', r.id, 'component_id', r.component_id,
                'version', r.version, 'abi', r.abi, 'descriptor', r.descriptor_digest,
                'artifact', r.artifact_digest, 'wit_contract', r.wit_digest,
                'signing_key_id', r.signing_key_id),
            'input', json_object('digest', c.input_digest, 'bytes', c.input_bytes,
                'contract', c.input_contract),
            'outputs', (SELECT json_group_array(json(item)) FROM (
                SELECT json_object('contract', o.contract, 'digest', o.digest, 'bytes', o.bytes,
                    'emitted_records', o.emitted_records,
                    'path', 'artifacts/' || replace(o.digest, ':', '/')) AS item
                FROM component_outputs o WHERE o.attempt_id = c.attempt_id ORDER BY o.ordinal)),
            'compiled_cache', c.compiled_cache, 'fuel_consumed', c.fuel_consumed,
            'limits', json(c.limits), 'active_at_start', c.active_at_start,
            'admitted_at', c.admitted_at, 'started_at', c.started_at,
            'released_at', c.released_at, 'finished_at', c.finished_at)
         FROM component_calls c JOIN component_releases r ON r.id = c.release_id
         WHERE c.attempt_id = ?1",
        [attempt_id],
        |row| row.get(0),
    )?;
    Ok(serde_json::from_str(&json)?)
}

/// Lists registered releases without taking the writer lock.
pub fn releases(state: &Path) -> Result<Value> {
    let db = read_only(state)?;
    let mut statement = db.prepare("SELECT id FROM component_releases ORDER BY id")?;
    let ids = statement
        .query_map([], |row| row.get::<_, i64>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let releases = ids
        .into_iter()
        .map(|id| release_summary(&db, id))
        .collect::<Result<Vec<_>>>()?;
    Ok(json!({"releases": releases}))
}

/// Outcome of looking up a recorded artifact by digest.
pub enum ArtifactLookup {
    /// Verified artifact bytes matching the recorded digest and length.
    Found(Vec<u8>),
    /// The recorded length exceeds the caller's limit.
    TooLarge { bytes: u64 },
    /// Valid digest syntax, but CPM holds no recorded artifact with this digest.
    NotFound,
    /// Malformed digest syntax (expected `<algorithm>:<hex>`).
    InvalidDigest(String),
}

/// Looks up and verifies a recorded artifact by digest without taking the
/// writer lock. Checks the recorded length against the limit before opening
/// or buffering the artifact.
pub fn lookup_artifact(state: &Path, digest: &str, max_bytes: u64) -> Result<ArtifactLookup> {
    let parsed = match vact::parse_label(digest) {
        Ok(parsed) => parsed,
        Err(error) => return Ok(ArtifactLookup::InvalidDigest(format!("{error:#}"))),
    };
    let db = read_only(state)?;
    let label = vact::label(&parsed);
    let Some(bytes) = db
        .query_row(
            "SELECT bytes FROM artifacts WHERE digest=?1",
            [&label],
            |row| row.get::<_, u64>(0),
        )
        .optional()?
    else {
        return Ok(ArtifactLookup::NotFound);
    };
    if bytes > max_bytes {
        return Ok(ArtifactLookup::TooLarge { bytes });
    }
    let content = vact::read_capped(&artifact_path(state, &parsed), bytes)?;
    vact::verify_bytes(&content, &parsed, bytes)?;
    Ok(ArtifactLookup::Found(content))
}

/// Reads a recorded artifact and verifies it against its digest, without
/// taking the writer lock.
pub fn read_artifact(state: &Path, digest: &str) -> Result<Vec<u8>> {
    match lookup_artifact(state, digest, u64::MAX)? {
        ArtifactLookup::Found(bytes) => Ok(bytes),
        ArtifactLookup::TooLarge { bytes } => {
            bail!("artifact is too large to read ({bytes} bytes)")
        }
        ArtifactLookup::NotFound => {
            let parsed = vact::parse_label(digest)?;
            bail!("Grundyoke holds no artifact {}", vact::label(&parsed));
        }
        ArtifactLookup::InvalidDigest(message) => bail!("{message}"),
    }
}

/// Reads a recorded artifact through an open connection and verifies it.
pub(crate) fn read_recorded(state: &Path, db: &Connection, digest: &str) -> Result<Vec<u8>> {
    read_recorded_bounded(state, db, digest, u64::MAX)
}

pub(crate) fn read_recorded_bounded(
    state: &Path,
    db: &Connection,
    digest: &str,
    max_bytes: u64,
) -> Result<Vec<u8>> {
    let digest = vact::parse_label(digest)?;
    let bytes: u64 = db
        .query_row(
            "SELECT bytes FROM artifacts WHERE digest=?1",
            [vact::label(&digest)],
            |row| row.get(0),
        )
        .optional()?
        .with_context(|| format!("Grundyoke holds no artifact {}", vact::label(&digest)))?;
    ensure!(
        bytes <= max_bytes,
        "artifact is too large to read ({bytes} bytes, limit {max_bytes})"
    );
    let content = vact::read_capped(&artifact_path(state, &digest), bytes)?;
    vact::verify_bytes(&content, &digest, bytes)?;
    Ok(content)
}

pub(crate) fn read_only(state: &Path) -> Result<Connection> {
    let db = Connection::open_with_flags(database_path(state)?, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    db.busy_timeout(Duration::from_secs(5))?;
    Ok(db)
}

pub(crate) fn artifact_path(state: &Path, digest: &ContentDigest) -> PathBuf {
    let label = vact::label(digest);
    let (algorithm, hex) = label.split_once(':').expect("labels contain a colon");
    state.join("artifacts").join(algorithm).join(hex)
}

/// Streams bytes into the store under their BLAKE3 digest.
pub(crate) fn put_reader(state: &Path, reader: &mut impl Read) -> Result<(ContentDigest, u64)> {
    let incoming = state.join("artifacts").join(".incoming");
    fs::create_dir_all(&incoming)?;
    let mut temp = NamedTempFile::new_in(&incoming)?;
    let mut hasher = blake3::Hasher::new();
    let mut buffer = [0; 64 * 1024];
    let mut bytes = 0_u64;
    loop {
        let read = reader.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        temp.write_all(&buffer[..read])?;
        bytes += read as u64;
    }
    let digest = ContentDigest::blake3(hasher.finalize().to_hex().to_string())?;
    publish(state, temp, &digest, bytes)?;
    Ok((digest, bytes))
}

/// Stores already-verified bytes under their declared digest, which keeps a
/// non-BLAKE3 digest's algorithm.
pub(crate) fn put_bytes(state: &Path, bytes: &[u8], digest: &ContentDigest) -> Result<()> {
    vact::verify_bytes(bytes, digest, bytes.len() as u64)?;
    let incoming = state.join("artifacts").join(".incoming");
    fs::create_dir_all(&incoming)?;
    let mut temp = NamedTempFile::new_in(&incoming)?;
    temp.write_all(bytes)?;
    publish(state, temp, digest, bytes.len() as u64)
}

fn publish(state: &Path, temp: NamedTempFile, digest: &ContentDigest, bytes: u64) -> Result<()> {
    temp.as_file().sync_all()?;
    let mut permissions = temp.as_file().metadata()?.permissions();
    permissions.set_readonly(true);
    temp.as_file().set_permissions(permissions)?;
    let path = artifact_path(state, digest);
    let directory = path.parent().expect("artifact paths have a parent");
    fs::create_dir_all(directory)?;
    if let Err(error) = temp.persist_noclobber(&path) {
        ensure!(
            error.error.kind() == std::io::ErrorKind::AlreadyExists,
            "publish artifact {}: {}",
            vact::label(digest),
            error.error
        );
        let existing = vact::read_capped(&path, bytes)
            .and_then(|content| vact::verify_bytes(&content, digest, bytes));
        existing.with_context(|| {
            format!(
                "stored artifact {} no longer matches its digest",
                vact::label(digest)
            )
        })?;
    }
    File::open(directory)?.sync_all()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn artifacts_are_content_addressed_and_idempotent() -> Result<()> {
        let state = tempfile::tempdir()?;
        let (digest, bytes) = put_reader(state.path(), &mut &b"cik,name\n1,a\n"[..])?;
        assert_eq!(bytes, 13);
        assert_eq!(digest, vact::blake3(b"cik,name\n1,a\n"));
        let path = artifact_path(state.path(), &digest);
        assert!(path.ends_with(format!("artifacts/blake3/{}", digest.hex())));
        put_reader(state.path(), &mut &b"cik,name\n1,a\n"[..])?;
        assert!(put_bytes(state.path(), b"other", &digest).is_err());
        Ok(())
    }

    /// Admits one component call without a real release, up to `queued`.
    fn queued_call(c: &Coordinator) -> Result<(Run, i64)> {
        let run = c.begin(Actor::Human, "late work", false)?;
        let (input, bytes) = put_reader(&c.state, &mut &b"a,b\n"[..])?;
        let label = vact::label(&input);
        let db = c.lock()?;
        db.execute(
            "INSERT OR IGNORE INTO artifacts(digest, bytes, origin) VALUES(?1, ?2, 'test')",
            params![label, bytes],
        )?;
        db.execute(
            "INSERT OR IGNORE INTO component_releases(id, component_id, version, tool, abi, effect,
                 descriptor_digest, artifact_digest, wit_digest, signing_key_id, signing_public_key,
                 release, approved_by, approved_at)
             VALUES(1, 'test.late', '1', 'test_late', 'x', 'derive_artifact', ?1, ?1, ?1, 'k', 'k',
                 '{}', 'operator', '2026-12-27')",
            [&label],
        )?;
        db.execute(
            "INSERT INTO attempts(run_id, capability, version, arguments, effect, status)
             VALUES(?1, 'test_late', '1', '{}', 'derive_artifact', 'queued')",
            [run.id],
        )?;
        let attempt = db.last_insert_rowid();
        db.execute(
            "INSERT INTO component_calls(attempt_id, release_id, input_digest, input_bytes, input_contract)
             VALUES(?1, 1, ?2, ?3, 'document.csv')",
            params![attempt, label, bytes],
        )?;
        Ok((run, attempt))
    }

    fn finished_work() -> Completed {
        Completed {
            outputs: vec![vact::ComponentOutput {
                contract: ContractId::declared("document.json").unwrap(),
                bytes: b"[]".to_vec().into(),
                emitted_records: 1,
            }],
            compiled_cache: vact::CacheUse::Miss,
            fuel_consumed: 1,
            limits: vact::DEFAULT_LIMITS,
        }
    }

    #[test]
    fn work_that_finishes_after_cancellation_records_nothing() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let c = crate::thread_isolation::open(dir.path())?;
        let outputs = |c: &Coordinator| -> Result<i64> {
            Ok(c.lock()?
                .query_row("SELECT count(*) FROM component_outputs", [], |r| r.get(0))?)
        };

        // The same steps record an outcome when nothing intervenes.
        let (_, attempt) = queued_call(&c)?;
        start(&mut *c.lock()?, attempt, 0, 1)?;
        c.complete(&mut *c.lock()?, attempt, 0, Ok(finished_work()))?;
        assert_eq!(outputs(&c)?, 1);

        // Cancelled while it ran: the receipt is unchanged, with no output row.
        let (run, attempt) = queued_call(&c)?;
        start(&mut *c.lock()?, attempt, 0, 1)?;
        assert!(crate::cancel(
            dir.path(),
            run.id,
            "stopped by the operator"
        )?);
        let before = crate::inspect(dir.path(), run.id)?;
        assert_eq!(before["attempts"][0]["status"], "cancelled");
        for late in [
            Ok(finished_work()),
            Err(ComponentFailure {
                code: "timeout".into(),
                message: "too slow".into(),
                retryable: true,
            }),
        ] {
            let error = c
                .complete(&mut *c.lock()?, attempt, 0, late)
                .unwrap_err()
                .to_string();
            assert!(error.contains("recorded cancelled"), "{error}");
        }
        assert!(finish_attempt(&*c.lock()?, attempt, "completed", &json!({})).is_err());
        assert!(c.finish(&run, true, "done").is_err());
        assert_eq!(crate::inspect(dir.path(), run.id)?, before);
        assert_eq!(outputs(&c)?, 1);

        // Cancelled while it waited for a slot: it never starts.
        let (run, attempt) = queued_call(&c)?;
        assert!(crate::cancel(
            dir.path(),
            run.id,
            "stopped by the operator"
        )?);
        assert!(start(&mut *c.lock()?, attempt, 0, 1).is_err());
        assert_eq!(
            crate::inspect(dir.path(), run.id)?["attempts"][0]["status"],
            "cancelled"
        );
        Ok(())
    }
}
