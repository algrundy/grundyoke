//! Operator-approved Sact bindings and their durable invocation records.

use std::{fs, path::Path, sync::Arc};

use anyhow::{Context, Result, bail, ensure};
use cruntime::{
    service::{self, ServiceBinding, ServiceOutput},
    vact::{self, InputArtifact},
};
use rusqlite::{Connection, OptionalExtension, params};
use sact::{Capability, ComponentArgs, ComponentTool, INVOKE_SERVICE};
use serde_json::{Value, json};

use crate::{
    Actor, Coordinator, Run,
    components::{artifact_path, put_bytes},
    local::finish_attempt,
};

impl Coordinator {
    pub fn register_service(&self, path: &Path) -> Result<Value> {
        let config = fs::read(path).context("read external service binding")?;
        let mut binding: ServiceBinding =
            serde_json::from_slice(&config).context("parse external service binding")?;
        binding.validate()?;
        ensure!(
            !Capability::ALL
                .iter()
                .any(|tool| tool.name() == binding.tool),
            "tool name {} is reserved",
            binding.tool
        );
        let directory = path.parent().context("service config has no directory")?;
        binding.token_file = directory
            .join(&binding.token_file)
            .canonicalize()
            .context("resolve Sact token file")?;
        binding.storage.resource_file = directory
            .join(&binding.storage.resource_file)
            .canonicalize()
            .context("resolve Sact MinIO resource file")?;
        let config = serde_json::to_string(&binding)?;
        let digest = vact::label(&vact::blake3(config.as_bytes()));

        let mut db = self.lock()?;
        let tx = db.transaction()?;
        let component_exists: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM component_releases WHERE tool=?1)",
            [&binding.tool],
            |row| row.get(0),
        )?;
        ensure!(
            !component_exists,
            "tool name {} is already used by a component",
            binding.tool
        );
        let existing = tx
            .query_row(
                "SELECT config_digest FROM service_bindings WHERE tool=?1 AND version=?2",
                params![binding.tool, binding.version.as_str()],
                |row| row.get::<_, String>(0),
            )
            .optional()?;
        if let Some(existing) = &existing {
            ensure!(
                existing == &digest,
                "{}@{} already pins binding {existing}; register changes with a new version",
                binding.tool,
                binding.version.as_str(),
            );
        } else {
            tx.execute(
                "INSERT INTO service_bindings(tool,version,config_digest,config) VALUES(?1,?2,?3,?4)",
                params![binding.tool, binding.version.as_str(), digest, config],
            )?;
        }
        tx.commit()?;
        Ok(json!({
            "already_registered": existing.is_some(),
            "tool": binding.tool,
            "service_id": binding.service_id,
            "version": binding.version,
            "binding_digest": digest
        }))
    }

    pub async fn invoke_registered(
        self: &Arc<Self>,
        run: &Run,
        tool: String,
        arguments: Value,
    ) -> Result<Value> {
        let lookup = tool.clone();
        let external = self
            .blocking(move |_, db| has_service_tool(db, &lookup))
            .await?;
        if !external {
            return self.invoke(run, tool, arguments).await;
        }

        let (run_id, actor) = (run.id, run.actor);
        let admitted = self
            .blocking(move |this, db| this.admit_service(db, run_id, actor, &tool, arguments))
            .await?;
        let attempt = admitted.attempt;
        let slot = self.host.acquire().await;
        self.blocking(move |_, db| {
            db.execute(
                "UPDATE attempts SET status='running' WHERE id=?1",
                [attempt],
            )?;
            Ok(())
        })
        .await?;

        let result = service::invoke(
            &admitted.binding,
            admitted.input,
            &admitted.job_key,
            format!("grundyoke-run-{run_id}"),
        )
        .await;
        // Publish verified local bytes before committing references to them.
        let result = match result {
            Ok(outputs) => {
                let state = self.state.clone();
                tokio::task::spawn_blocking(move || retain_outputs(&state, outputs))
                    .await
                    .context("external service artifact writer stopped")
                    .and_then(|result| result)
            }
            Err(error) => Err(error),
        };
        drop(slot);

        self.blocking(move |_, db| {
            let tx = db.transaction()?;
            match result {
                Ok(outputs) => {
                    for output in &outputs {
                        tx.execute(
                            "INSERT OR IGNORE INTO artifacts(digest,bytes,origin) VALUES(?1,?2,?3)",
                            params![
                                output.0,
                                output.1,
                                format!("external service attempt {attempt}")
                            ],
                        )?;
                    }
                    let view = outputs
                        .into_iter()
                        .map(|(digest, bytes, published)| {
                            json!({
                                "digest": digest,
                                "bytes": bytes,
                                "published": published,
                            })
                        })
                        .collect::<Vec<_>>();
                    let output = json!({
                        "attempt_id": attempt,
                        "receipt": {
                            "service": {
                                "id": admitted.binding.service_id,
                                "version": admitted.binding.version,
                                "deployment_id": admitted.binding.deployment_id,
                                "binding": admitted.binding.binding_id,
                                "binding_digest": admitted.binding_digest,
                            },
                            "input": {
                                "digest": admitted.input_label,
                                "contract": admitted.binding.input_contract,
                            },
                            "idempotency_key": admitted.job_key,
                            "outputs": view,
                        }
                    });
                    finish_attempt(&tx, attempt, "completed", &output)?;
                    tx.commit()?;
                    Ok(output)
                }
                Err(error) => {
                    let message = format!("{error:#}");
                    finish_attempt(&tx, attempt, "failed", &json!({"error": message}))?;
                    tx.commit()?;
                    bail!("attempt {attempt} failed: {message}");
                }
            }
        })
        .await
    }

    fn admit_service(
        &self,
        db: &mut Connection,
        run_id: i64,
        actor: Actor,
        tool: &str,
        arguments: Value,
    ) -> Result<AdmittedService> {
        let tx = db.transaction()?;
        let active: bool = tx.query_row(
            "SELECT status='running' FROM runs WHERE id=?1",
            [run_id],
            |row| row.get(0),
        )?;
        ensure!(active, "this run has ended");
        let args = serde_json::from_value::<ComponentArgs>(arguments.clone());
        let version = args.as_ref().ok().and_then(|args| args.version.as_deref());
        let (binding_id, version, config_digest, config, status) = tx
            .query_row(
                "SELECT id,version,config_digest,config,status FROM service_bindings
             WHERE tool=?1 AND (?2 IS NULL OR version=?2)
             ORDER BY status='approved' DESC, id DESC LIMIT 1",
                params![tool, version],
                |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, String>(4)?,
                    ))
                },
            )
            .optional()?
            .with_context(|| format!("unknown registered service version for {tool}"))?;
        tx.execute(
            "INSERT INTO attempts(run_id,capability,version,arguments,effect,policy_sha256,status)
             VALUES(?1,?2,?3,?4,?5,?6,'queued')",
            params![
                run_id,
                tool,
                version,
                arguments.to_string(),
                INVOKE_SERVICE,
                self.service_policy_sha256
            ],
        )?;
        let attempt = tx.last_insert_rowid();
        let prepared = (|| -> Result<_> {
            let binding: ServiceBinding = serde_json::from_str(&config)?;
            let args = args.context("invalid external service arguments")?;
            if let Some(contract) = args.contract {
                ensure!(
                    contract == binding.input_contract.as_str(),
                    "service does not accept {contract}"
                );
            }
            let digest = vact::parse_label(&args.input)?;
            let input_label = vact::label(&digest);
            let size_bytes: u64 = tx
                .query_row(
                    "SELECT bytes FROM artifacts WHERE digest=?1",
                    [&input_label],
                    |row| row.get(0),
                )
                .optional()?
                .with_context(|| format!("Grundyoke holds no artifact {input_label}"))?;
            ensure!(
                (1..=binding.max_input_bytes).contains(&size_bytes),
                "service input is empty or exceeds its byte limit"
            );
            let decision = crules::decide_service(actor.name(), INVOKE_SERVICE, &status)?;
            let input = InputArtifact {
                path: artifact_path(&self.state, &digest),
                digest,
                size_bytes,
                contract: binding.input_contract.clone(),
            };
            Ok((binding, input, input_label, decision))
        })();
        let (binding, input, input_label, decision) = match prepared {
            Ok(prepared) => prepared,
            Err(error) => {
                let message = format!("{error:#}");
                finish_attempt(&tx, attempt, "failed", &json!({"error": message}))?;
                tx.commit()?;
                bail!("attempt {attempt} failed: {message}");
            }
        };
        tx.execute(
            "UPDATE attempts SET decision=?1 WHERE id=?2",
            params![decision.reason, attempt],
        )?;
        if !decision.allowed {
            finish_attempt(&tx, attempt, "denied", &json!({"error": decision.reason}))?;
            tx.commit()?;
            bail!("attempt {attempt} denied: {}", decision.reason);
        }
        // Keep the service's idempotency key stable across the project rename.
        let job_key = format!(
            "codiak-{}",
            blake3::hash(format!("{config_digest}/{input_label}").as_bytes()).to_hex()
        );
        tx.execute(
            "INSERT INTO service_calls(attempt_id,binding_id,input_digest,idempotency_key) VALUES(?1,?2,?3,?4)",
            params![attempt, binding_id, input_label, job_key],
        )?;
        tx.commit()?;
        Ok(AdmittedService {
            attempt,
            binding,
            binding_digest: config_digest,
            input,
            input_label,
            job_key,
        })
    }
}

struct AdmittedService {
    attempt: i64,
    binding: ServiceBinding,
    binding_digest: String,
    input: InputArtifact,
    input_label: String,
    job_key: String,
}

pub(crate) fn check_service_tool_available(db: &Connection, tool: &str) -> Result<()> {
    ensure!(
        !has_service_tool(db, tool)?,
        "tool name {tool} is already used by a service"
    );
    Ok(())
}

fn has_service_tool(db: &Connection, tool: &str) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM service_bindings WHERE tool=?1)",
        [tool],
        |row| row.get(0),
    )?)
}

pub(crate) fn service_tools(db: &Connection) -> Result<Vec<ComponentTool>> {
    let mut statement = db.prepare(
        "SELECT config FROM service_bindings
         WHERE id IN (SELECT max(id) FROM service_bindings WHERE status='approved' GROUP BY tool)
         ORDER BY tool",
    )?;
    let rows = statement.query_map([], |row| row.get::<_, String>(0))?;
    rows.map(|row| {
        let binding: ServiceBinding = serde_json::from_str(&row?)?;
        Ok(ComponentTool {
            contract: ComponentTool::registered_contract(
                &binding.tool,
                INVOKE_SERVICE,
                sact::contract::Execution::Service,
                vec![binding.input_contract.as_str().to_owned()],
            ),
            name: binding.tool,
            description: format!(
                "{} Input: the digest of one {} artifact. Output: {}. Returns a receipt. Service {}@{}.",
                binding.description, binding.input_contract.as_str(), binding.output_contract.as_str(),
                binding.service_id.as_str(), binding.version.as_str()
            ),
            effect: INVOKE_SERVICE,
        })
    }).collect()
}

fn retain_outputs(state: &Path, outputs: Vec<ServiceOutput>) -> Result<Vec<(String, u64, Value)>> {
    outputs
        .into_iter()
        .map(|output| {
            let object = &output.published.object;
            put_bytes(state, &output.bytes, object.digest())?;
            Ok((
                vact::label(object.digest()),
                object.size_bytes(),
                serde_json::to_value(output.published)?,
            ))
        })
        .collect()
}
