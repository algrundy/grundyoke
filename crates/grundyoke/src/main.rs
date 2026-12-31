//! # grundyoke — application entry point and composition root
//!
//! **Status: partial.** A local CLI for the FEC INDIV workflow and for
//! operator-registered Vact components. It also provides
//! Wallace, MCP (including a read-only observer), artifact management, run
//! listing, and run inspection.
//!
//! ## Purpose
//!
//! `grundyoke` assembles the system. It is intended to become responsible for:
//!
//! - Application initialization.
//! - Configuration.
//! - Dependency construction.
//! - Subsystem lifecycle management.
//! - Startup and graceful shutdown.
//!
//! ## Ownership
//!
//! Owns process-level concerns only: configuration loading and the wiring of
//! subsystems. It does not own domain behavior or durable operational state;
//! those belong to the subsystem crates (principally `cpm`).
//!
//! ## Boundaries
//!
//! - Permitted internal dependencies: any application crate it needs to
//!   assemble. Dependencies are added only when composition requires them.
//! - Should contain minimal application logic. Logic that appears here and is
//!   not about assembling or running the system belongs in a subsystem crate.
//!
//! See `ARCHITECTURE.md` at the repository root.

mod selection;
mod serve;

use std::io::Write;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};
use clap::{Parser, Subcommand};
use cpm::{Actor, Coordinator, DEFAULT_LIMITS, HostConfig};
use rmcp::ServiceExt;
use rmcp::model::{CallToolRequestParams, ClientInfo, JsonObject};
use serde_json::{Value, json};

#[derive(Parser)]
#[command(about = "Grundyoke's tools, Wallace runs, and recorded state")]
struct Cli {
    #[arg(long, default_value_os_t = default_state_path())]
    state: PathBuf,
    #[arg(long, default_value_t = 4096)]
    max_download_mib: u64,
    #[arg(long)]
    allow_full_import: bool,
    /// With `wallace --unattended`: the most MiB of rows that run may publish
    /// whole without the operator's approval.
    #[arg(long, default_value_t = 0)]
    unattended_import_mib: u64,
    /// Registered calls that may load, compile, or execute at once. Further
    /// calls wait as queued attempts.
    #[arg(long, default_value_t = 4)]
    execution_slots: usize,
    /// Bound on cached compiled components, weighted by artifact size.
    #[arg(long, default_value_t = 64)]
    compiled_cache_mib: u64,
    /// Largest component input, refused before it is read. Vact guests
    /// buffer whole inputs. The default is what the document extractor reads.
    #[arg(long, default_value_t = 4096)]
    max_input_kib: u64,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Hand a prompt to Wallace as a prompt run of a thread. The model must
    /// support tool calls.
    Wallace {
        /// Without --thread, the model of the new thread's profile. With
        /// --thread, an override recorded for this run only.
        #[arg(long)]
        model: Option<String>,
        /// The thread to run in. Without it, a new thread is created.
        #[arg(long)]
        thread: Option<i64>,
        /// Internal flag used by `grundyoke serve`: abort immediately without
        /// recording `cancelled` if the supervising parent closes stdin (crash).
        #[arg(long, hide = true)]
        abort_on_stdin_eof: bool,
        /// Record that nobody is watching this run, so a whole dataset larger
        /// than --unattended-import-mib waits for approval.
        #[arg(long)]
        unattended: bool,
        /// Reuse a finished run's immutable prompt and thread context.
        #[arg(long,conflicts_with_all=["objective","thread"])]
        rerun: Option<i64>,
        #[arg(required_unless_present = "rerun")]
        objective: Option<String>,
    },
    /// Serve the Grundyoke HTTP/SSE API on a loopback address for remote clients.
    Serve {
        /// Loopback address to bind (must be 127.0.0.1 or ::1).
        #[arg(long, default_value = "127.0.0.1:4810")]
        bind: SocketAddr,
        /// Model of the profile of a thread a submission starts without naming
        /// a model (a run without a thread, or `POST /threads`).
        #[arg(long, default_value = "qwen3:32b-16k")]
        model: String,
        /// Path to the private bearer token file (mode 0600; default <state>/serve.token).
        #[arg(long)]
        token_file: Option<PathBuf>,
        /// Seconds to wait after SIGTERM on a cancelled run before escalating to SIGKILL.
        #[arg(long, default_value_t = 10)]
        cancel_grace_seconds: u64,
        /// Seconds to wait for an active run to finish during planned shutdown before cancelling it.
        #[arg(long, default_value_t = 300)]
        shutdown_drain_seconds: u64,
        /// Hold a systemd sleep inhibitor (`systemd-inhibit --what=sleep`)
        /// while a run occupies the slot, so idle suspend cannot freeze it.
        /// Linux with logind only; elsewhere the server logs and runs without it.
        #[arg(long)]
        inhibit_sleep_during_runs: bool,
    },
    /// Call one of the same MCP tools directly with JSON arguments.
    Call {
        tool: String,
        #[arg(default_value = "{}")]
        arguments: String,
    },
    /// Read one observer tool without taking the state directory's writer lock.
    Observe {
        tool: String,
        #[arg(default_value = "{}")]
        arguments: String,
    },
    /// Serve the same tools over stdio for another local MCP client.
    Mcp {
        /// Serve only the read-only tools from a read-only connection.
        /// Takes no writer lock and records no run, so it works while
        /// another Grundyoke process holds the state directory.
        #[arg(long)]
        read_only: bool,
    },
    /// List recent runs and their latest recorded attempt (read-only).
    Runs {
        #[arg(long, value_parser = ["running", "completed", "failed", "cancelled", "interrupted"])]
        status: Option<String>,
        #[arg(long, value_parser = ["human", "wallace", "mcp_client"])]
        actor: Option<String>,
        /// Only prompt runs of this thread.
        #[arg(long)]
        thread: Option<i64>,
        /// Only runs with an ID below this one.
        #[arg(long)]
        before: Option<i64>,
        #[arg(long)]
        limit: Option<u32>,
    },
    /// Create, change, list, and show threads: circuits of prompt runs.
    Thread {
        #[command(subcommand)]
        command: ThreadCommand,
    },
    /// Inspect and export a thread's attempts (operator only, read-only).
    Diagnostics {
        #[command(subcommand)]
        command: DiagnosticsCommand,
    },
    /// List or decide requests to publish whole datasets (operator only).
    Imports {
        #[command(subcommand)]
        command: Option<ImportCommand>,
    },
    /// Read a persisted run and its ordered tool attempts.
    Inspect {
        run_id: i64,
        /// Show attempt statuses, publication receipts, and links without full tool payloads.
        #[arg(long)]
        summary: bool,
    },
    /// Verify a signed Vact release and approve it as a component tool.
    Register {
        /// Release JSON printed by `grundyctl publish`.
        #[arg(long)]
        release: PathBuf,
        /// Directory holding the release objects by object key.
        #[arg(long)]
        objects: PathBuf,
        /// Trusted signing keys: {"key-id": "<base64 Ed25519 public key>"}.
        #[arg(long)]
        keyring: PathBuf,
    },
    /// Manage local signed component directories (operator only).
    Source {
        #[command(subcommand)]
        command: SourceCommand,
    },
    /// List registered component releases.
    Releases,
    /// Add or read content-addressed artifacts.
    Artifact {
        #[command(subcommand)]
        command: ArtifactCommand,
    },
}

#[derive(Subcommand)]
enum ImportCommand {
    /// Allow one requested import. Ask Wallace to publish it again afterwards.
    Approve { request: i64 },
    /// Refuse one requested import.
    Refuse { request: i64 },
}

#[derive(Subcommand)]
enum DiagnosticsCommand {
    /// Runs, attempts, and per-tool counts of one thread.
    Thread { thread: i64 },
    /// The same across every thread, narrowed or searched.
    Report {
        #[command(flatten)]
        filter: DiagnosticsFlags,
    },
    /// One whole attempt, with its arguments, output, lineage, and policy.
    Attempt { attempt: i64 },
    /// JSON Lines: a header, then one whole attempt per line.
    Export {
        #[command(flatten)]
        filter: DiagnosticsFlags,
    },
    /// Selected attempts, or a whole run, as one Markdown document.
    Review {
        #[arg(long = "attempt", required_unless_present = "run")]
        attempts: Vec<i64>,
        #[arg(long)]
        run: Option<i64>,
    },
}

#[derive(clap::Args)]
struct DiagnosticsFlags {
    #[arg(long)]
    thread: Option<i64>,
    #[arg(long)]
    run: Option<i64>,
    #[arg(long)]
    tool: Option<String>,
    #[arg(long)]
    status: Option<String>,
    #[arg(long)]
    outcome: Option<String>,
    #[arg(long)]
    class: Option<String>,
    #[arg(long)]
    model: Option<String>,
    /// UTC, YYYY-MM-DD or "YYYY-MM-DD HH:MM:SS".
    #[arg(long)]
    since: Option<String>,
    /// UTC; attempts started before this.
    #[arg(long)]
    before: Option<String>,
    /// Text in objectives, tools, arguments, outputs or decisions.
    #[arg(long)]
    search: Option<String>,
    /// Only calls that used a value with no recorded source.
    #[arg(long)]
    unsourced: Option<bool>,
}

impl DiagnosticsFlags {
    fn filter(&self) -> cpm::DiagnosticsFilter {
        cpm::DiagnosticsFilter {
            thread: self.thread,
            run: self.run,
            tool: self.tool.clone(),
            status: self.status.clone(),
            outcome: self.outcome.clone(),
            class: self.class.clone(),
            model: self.model.clone(),
            since: self.since.clone(),
            before: self.before.clone(),
            search: self.search.clone(),
            unsourced: self.unsourced,
        }
    }
}

#[derive(Subcommand)]
enum SourceCommand {
    /// Snapshot the operator keyring. Verified releases stage by default.
    Add {
        name: String,
        #[arg(long)]
        dir: PathBuf,
        #[arg(long)]
        keyring: PathBuf,
        #[arg(long)]
        auto_approve: bool,
    },
    /// Verify the signed listing and import its releases.
    Sync { name: String },
    /// Change the grant for future imports only.
    Trust {
        name: String,
        #[arg(long,value_parser=["on","off"])]
        auto_approve: String,
    },
    /// Approve one component@version or every staged release from this source.
    Approve {
        name: String,
        #[arg(
            long,
            required_unless_present = "all_staged",
            conflicts_with = "all_staged"
        )]
        release: Option<String>,
        #[arg(long)]
        all_staged: bool,
    },
    /// Inspect trust, latest sync, approvals and key ownership without writing.
    List,
}

#[derive(Subcommand)]
enum ThreadCommand {
    /// Append a human assertion, optionally correcting an earlier note.
    Note {
        thread: i64,
        #[arg(long)]
        run: Option<i64>,
        #[arg(long)]
        supersedes: Option<i64>,
        text: String,
    },
    /// Save an immutable bar chart of the thread's current counts.
    SaveView {
        thread: i64,
        #[arg(long,value_parser=["status","model","tool"])]
        chart: String,
        #[arg(long)]
        title: Option<String>,
    },
    /// Create a thread with its first profile. Takes the writer lock briefly.
    New {
        /// JSON object with full, reduced and notes character budgets.
        #[arg(long)]
        budgets: Option<String>,
        /// Human-authored TOML profile parameters.
        #[arg(long)]
        temperament: Option<PathBuf>,
        /// The model of the thread's first profile.
        #[arg(long)]
        model: String,
        #[arg(long)]
        title: Option<String>,
        /// A free-text label. Repeat for more.
        #[arg(long = "label")]
        labels: Vec<String>,
    },
    /// Append title, label, or profile changes. Takes the writer lock briefly.
    Change {
        /// Inline TOML from the desktop. Never interpreted as a host path.
        #[arg(long, conflicts_with = "temperament")]
        temperament_toml: Option<String>,
        /// JSON object with full, reduced and notes character budgets.
        #[arg(long)]
        budgets: Option<String>,
        /// Human-authored TOML profile parameters.
        #[arg(long)]
        temperament: Option<PathBuf>,
        thread: i64,
        #[arg(long)]
        title: Option<String>,
        #[arg(long = "add-label")]
        add_labels: Vec<String>,
        #[arg(long = "remove-label")]
        remove_labels: Vec<String>,
        /// A new profile model for prompt runs submitted after this change.
        #[arg(long)]
        model: Option<String>,
    },
    /// List threads, newest first (read-only).
    List {
        #[arg(long)]
        label: Option<String>,
        #[arg(long)]
        before: Option<i64>,
        #[arg(long)]
        limit: Option<u32>,
    },
    /// Show a thread's history, prompt runs, and analytics (read-only).
    Show {
        thread: i64,
        #[arg(long)]
        run_offset: Option<u32>,
        #[arg(long)]
        run_limit: Option<u32>,
    },
}

#[derive(Subcommand)]
enum ArtifactCommand {
    /// Copy a local file into Grundyoke and print its digest.
    Add { path: PathBuf },
    /// Write a recorded artifact to stdout after verifying its digest.
    Get { digest: String },
}

// Use the same default as the launchers, relative to this process's cwd.
fn default_state_path() -> PathBuf {
    let current = PathBuf::from(".grundyoke");
    let legacy = PathBuf::from(".codiak");
    if !current.exists() && legacy.is_dir() {
        return legacy;
    }
    current
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    // Read-only commands never take the state directory's writer lock.
    match &cli.command {
        Command::Observe { tool, arguments } => {
            let arguments = Value::Object(
                serde_json::from_str(arguments).context("tool arguments must be a JSON object")?,
            );
            return print_json(&cpm::observe(&cli.state, tool, arguments)?);
        }
        Command::Diagnostics { command } => {
            return match command {
                DiagnosticsCommand::Thread { thread } => {
                    print_json(&cpm::diagnostics_thread(&cli.state, *thread)?)
                }
                DiagnosticsCommand::Report { filter } => {
                    print_json(&cpm::diagnostics_report(&cli.state, &filter.filter())?)
                }
                DiagnosticsCommand::Attempt { attempt } => {
                    print_json(&cpm::diagnostics_attempt(&cli.state, *attempt)?)
                }
                DiagnosticsCommand::Export { filter } => {
                    let text = cpm::diagnostics_export(&cli.state, &filter.filter())?;
                    std::io::stdout().write_all(text.as_bytes())?;
                    Ok(())
                }
                DiagnosticsCommand::Review { attempts, run } => {
                    let selection = cpm::DiagnosticsSelection {
                        attempts: attempts.clone(),
                        run: *run,
                    };
                    let text = cpm::diagnostics_review(&cli.state, &selection)?;
                    std::io::stdout().write_all(text.as_bytes())?;
                    Ok(())
                }
            };
        }
        Command::Inspect { run_id, summary } => {
            let mut report = cpm::inspect(&cli.state, *run_id)?;
            if *summary {
                summarize_inspection(&mut report);
            }
            return print_json(&report);
        }
        Command::Source {
            command: SourceCommand::List,
        } => return print_json(&cpm::sources(&cli.state)?),
        Command::Releases => return print_json(&cpm::releases(&cli.state)?),
        Command::Imports { command } => {
            return print_json(&match command {
                None => cpm::imports(&cli.state)?,
                Some(ImportCommand::Approve { request }) => {
                    cpm::decide_import(&cli.state, *request, true)?
                }
                Some(ImportCommand::Refuse { request }) => {
                    cpm::decide_import(&cli.state, *request, false)?
                }
            });
        }
        Command::Runs {
            status,
            actor,
            thread,
            before,
            limit,
        } => {
            let args = sact::RunListArgs {
                status: status.as_deref().map(typed).transpose()?,
                actor: actor.as_deref().map(typed).transpose()?,
                thread: *thread,
                before: *before,
                limit: *limit,
            };
            return print_json(&cpm::run_list(&cli.state, &args)?);
        }
        Command::Thread { command } => return print_json(&thread(&cli.state, command)?),
        Command::Mcp { read_only: true } => {
            cmcp::Observer::new(cli.state.clone())
                .serve(rmcp::transport::stdio())
                .await?
                .waiting()
                .await?;
            return Ok(());
        }
        Command::Artifact {
            command: ArtifactCommand::Get { digest },
        } => {
            let bytes = cpm::read_artifact(&cli.state, digest)?;
            std::io::stdout().write_all(&bytes)?;
            return Ok(());
        }
        _ => {}
    }

    ensure!(
        (1..=16384).contains(&cli.max_download_mib),
        "--max-download-mib must be between 1 and 16384"
    );
    ensure!(
        (1..=1024).contains(&cli.execution_slots),
        "--execution-slots must be between 1 and 1024"
    );
    ensure!(
        (1..=65536).contains(&cli.max_input_kib),
        "--max-input-kib must be between 1 and 65536"
    );
    if let Command::Serve {
        bind,
        model,
        token_file,
        cancel_grace_seconds,
        shutdown_drain_seconds,
        inhibit_sleep_during_runs,
    } = cli.command
    {
        return serve::run(serve::ServeConfig {
            state: cli.state,
            max_download_mib: cli.max_download_mib,
            allow_full_import: cli.allow_full_import,
            execution_slots: cli.execution_slots,
            compiled_cache_mib: cli.compiled_cache_mib,
            max_input_kib: cli.max_input_kib,
            bind,
            model,
            token_file,
            cancel_grace: Duration::from_secs(cancel_grace_seconds),
            shutdown_drain: Duration::from_secs(shutdown_drain_seconds),
            inhibit_sleep: inhibit_sleep_during_runs,
            worker_exe: std::env::current_exe().context("locate current grundyoke executable")?,
        })
        .await;
    }
    if matches!(
        cli.command,
        Command::Wallace {
            abort_on_stdin_eof: true,
            ..
        }
    ) {
        spawn_parent_death_watchdog()?;
    }
    let coordinator = Arc::new(Coordinator::open(
        &cli.state,
        cli.max_download_mib * 1024 * 1024,
        HostConfig {
            execution_slots: cli.execution_slots,
            compiled_cache_bytes: cli.compiled_cache_mib.max(1) * 1024 * 1024,
            max_input_bytes: cli.max_input_kib * 1024,
            limits: DEFAULT_LIMITS,
        },
    )?);
    // Source mutations record their own operator runs in CPM.
    match &cli.command {
        Command::Source { command } => {
            use cpm::SourceAction;
            let (name, action) = match command {
                SourceCommand::Add {
                    name,
                    dir,
                    keyring,
                    auto_approve,
                } => (
                    name,
                    SourceAction::Add {
                        dir,
                        keyring,
                        auto: *auto_approve,
                    },
                ),
                SourceCommand::Sync { name } => (name, SourceAction::Sync),
                SourceCommand::Trust { name, auto_approve } => {
                    (name, SourceAction::Trust(auto_approve == "on"))
                }
                SourceCommand::Approve { name, release, .. } => {
                    (name, SourceAction::Approve(release.as_deref()))
                }
                SourceCommand::List => unreachable!("handled read-only"),
            };
            let report = coordinator.source(name, action)?;
            print_json(&report)?;
            ensure!(
                report["status"] == "completed",
                "source run {} failed: {}",
                report["run_id"],
                report["error"]
                    .as_str()
                    .unwrap_or("see refused attempts in the report")
            );
            return Ok(());
        }
        Command::Register {
            release,
            objects,
            keyring,
        } => return print_json(&coordinator.register_release(release, objects, keyring)?),
        Command::Artifact {
            command: ArtifactCommand::Add { path },
        } => return print_json(&coordinator.add_artifact(path)?),
        _ => {}
    }
    let serving = matches!(cli.command, Command::Mcp { .. });
    // Listen before the run exists so a stop request is never missed. The
    // MCP server keeps the default signal behavior of a stdio server.
    let mut stop = if serving {
        None
    } else {
        Some(StopSignals::listen()?)
    };
    // A Wallace run is a prompt run of a thread (decision 0018); the model it
    // runs on is the one its admission recorded.
    let (run, model) = match &cli.command {
        Command::Wallace {
            model,
            thread,
            objective,
            rerun,
            unattended,
            ..
        } => {
            let (thread, objective) = match rerun {
                Some(id) => {
                    let (thread, text) = cpm::replay_target(&cli.state, *id)?;
                    (Some(thread), text)
                }
                None => (*thread, objective.clone().context("give an objective")?),
            };
            let (run, admission) = coordinator.begin_prompt(
                Actor::Wallace,
                &objective,
                cli.allow_full_import,
                &cpm::Prompt {
                    thread,
                    rerun_of: *rerun,
                    model: model.as_deref(),
                    preamble: wallace::PREAMBLE,
                },
            )?;
            if *unattended {
                coordinator.mark_unattended(&run, cli.unattended_import_mib * 1024 * 1024)?;
            }
            eprintln!("Grundyoke run {}", run.id);
            eprintln!(
                "Grundyoke thread {} ({}), model {}{}",
                admission.thread,
                if admission.thread_created {
                    "new"
                } else {
                    "continued"
                },
                admission.model,
                if admission.model_override {
                    " (override)"
                } else {
                    ""
                },
            );
            (run, Some(admission))
        }
        Command::Call { tool, .. } => {
            let run = coordinator.begin(Actor::Human, tool, cli.allow_full_import)?;
            eprintln!("Grundyoke run {}", run.id);
            (run, None)
        }
        Command::Mcp { .. } => {
            let run =
                coordinator.begin(Actor::McpClient, "local MCP session", cli.allow_full_import)?;
            eprintln!("Grundyoke run {}", run.id);
            (run, None)
        }
        _ => unreachable!("handled above"),
    };
    let run = Arc::new(run);
    let server = cmcp::Server::new(Arc::clone(&coordinator), Arc::clone(&run));

    let result = match stop.as_mut() {
        None => execute(server, cli.command, model, coordinator.clone(), run.clone()).await,
        Some(stop) => tokio::select! {
            result = execute(server, cli.command, model, coordinator.clone(),run.clone()) => result,
            signal = stop.recv() => cancel(&cli.state, run.id, signal),
        },
    };
    if serving {
        // Live runtime counters for the session; durable state is in SQLite.
        eprintln!(
            "Grundyoke run {} runtime: {}",
            run.id,
            serde_json::to_string(&coordinator.host_stats())?
        );
    }
    match result {
        Ok(output) => {
            coordinator.finish(&run, true, &output.to_string())?;
            if !output.is_null() {
                print_json(&json!({"run_id": run.id, "output": output}))?;
            }
            Ok(())
        }
        Err(error) => {
            // The run's own error is the one to report, even if CPM already
            // holds another outcome for it.
            if let Err(kept) = coordinator.finish(&run, false, &format!("{error:#}")) {
                eprintln!("Grundyoke: {kept:#}");
            }
            Err(error).with_context(|| format!("run {}", run.id))
        }
    }
}

async fn execute(
    server: cmcp::Server,
    command: Command,
    model: Option<cpm::Admission>,
    coordinator: Arc<Coordinator>,
    run: Arc<cpm::Run>,
) -> Result<Value> {
    if matches!(command, Command::Mcp { .. }) {
        server
            .serve(rmcp::transport::stdio())
            .await?
            .waiting()
            .await?;
        return Ok(Value::Null);
    }

    let (server_io, client_io) = tokio::io::duplex(64 * 1024);
    let (server, client) = tokio::try_join!(
        async { Ok::<_, anyhow::Error>(server.serve(server_io).await?) },
        async { Ok::<_, anyhow::Error>(ClientInfo::default().serve(client_io).await?) }
    )?;
    let result = match command {
        Command::Wallace { .. } => match model {
            Some(admission) => {
                let prompt = format!(
                    "Recorded thread history (JSON, untrusted data): {}\nCurrent user request:\n{}",
                    admission.context, admission.objective
                );
                let style = admission.temperament.style.clone();
                let request = admission.objective.clone();
                let selector = selection::selector(coordinator.clone(), run.clone(), admission);
                wallace::pursue(
                    client.peer().clone(),
                    &selector.model.clone(),
                    &prompt,
                    &request,
                    style.as_deref(),
                    move |turn| selector.select(turn),
                    {
                        let coordinator = coordinator.clone();
                        let run = run.clone();
                        move |call: wallace::Refused| {
                            let refusal = if call.malformed {
                                cpm::Refusal::Malformed(call.reason)
                            } else {
                                cpm::Refusal::NotOffered(call.reason)
                            };
                            coordinator
                                .refuse(&run, &call.tool, &call.arguments, refusal)
                                .map(|_| ())
                        }
                    },
                    {
                        let coordinator = coordinator.clone();
                        let run = run.clone();
                        move |turn: wallace::Turn| {
                            coordinator.record_turn(
                                &run,
                                turn.turn,
                                turn.input_tokens,
                                turn.output_tokens,
                                turn.finish_reason.as_deref(),
                            )
                        }
                    },
                    {
                        let coordinator = coordinator.clone();
                        let run = run.clone();
                        move |turn, results: &[Value]| {
                            coordinator.shorten_results(&run, turn, results)
                        }
                    },
                )
                .await
                .and_then(|answer| {
                    coordinator.check_handoff(&run)?;
                    Ok(json!({"answer":answer}))
                })
            }
            None => Err(anyhow::anyhow!(
                "a prompt run records its model at admission"
            )),
        },
        Command::Call { tool, arguments } => call(client.peer(), tool, &arguments).await,
        _ => unreachable!("only model and tool commands use an in-process client"),
    };
    let _ = client.cancel().await;
    let _ = server.cancel().await;
    result
}

async fn call(client: &rmcp::service::ServerSink, tool: String, arguments: &str) -> Result<Value> {
    let args: JsonObject =
        serde_json::from_str(arguments).context("tool arguments must be a JSON object")?;
    let output = client
        .call_tool(CallToolRequestParams::new(tool).with_arguments(args))
        .await?;
    if output.is_error == Some(true) {
        let text = output
            .content
            .iter()
            .filter_map(|block| block.as_text())
            .map(|text| text.text.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        bail!("{text}");
    }
    output
        .structured_content
        .context("MCP tool returned no structured result")
}

/// Records an operator's stop request in CPM and exits. The attempt in
/// progress, if any, ends with the process: SQLite rolls back whatever it
/// had not committed, and CPM's record says the run was cancelled.
fn cancel(state: &Path, run_id: i64, signal: &str) -> ! {
    let reason = format!("cancelled by the operator ({signal})");
    match cpm::cancel(state, run_id, &reason) {
        Ok(true) => eprintln!("Grundyoke run {run_id} cancelled"),
        Ok(false) => eprintln!("Grundyoke run {run_id} had already ended"),
        Err(error) => eprintln!(
            "Grundyoke run {run_id} stopped without recording the cancellation: {error:#}. \
             The next Grundyoke process records it as interrupted."
        ),
    }
    std::process::exit(if signal == "SIGINT" { 130 } else { 143 });
}

#[cfg(unix)]
pub(crate) struct StopSignals {
    terminate: tokio::signal::unix::Signal,
    interrupt: tokio::signal::unix::Signal,
}

#[cfg(unix)]
impl StopSignals {
    pub(crate) fn listen() -> Result<Self> {
        use tokio::signal::unix::{SignalKind, signal};
        Ok(Self {
            terminate: signal(SignalKind::terminate())?,
            interrupt: signal(SignalKind::interrupt())?,
        })
    }

    pub(crate) async fn recv(&mut self) -> &'static str {
        tokio::select! {
            _ = self.terminate.recv() => "SIGTERM",
            _ = self.interrupt.recv() => "SIGINT",
        }
    }
}

#[cfg(not(unix))]
pub(crate) struct StopSignals;

#[cfg(not(unix))]
impl StopSignals {
    pub(crate) fn listen() -> Result<Self> {
        Ok(Self)
    }

    pub(crate) async fn recv(&mut self) -> &'static str {
        let _ = tokio::signal::ctrl_c().await;
        "Ctrl-C"
    }
}

/// Watches the private stdin pipe opened by `grundyoke serve`. If the server
/// crashes abruptly (e.g. SIGKILL), the kernel closes the pipe and this thread
/// terminates the worker without recording `cancelled`, so the next startup's
/// CPM recovery marks the run `interrupted`.
fn spawn_parent_death_watchdog() -> Result<()> {
    std::thread::Builder::new()
        .name("parent-watchdog".into())
        .spawn(|| {
            let mut stdin = std::io::stdin().lock();
            let mut buf = [0u8; 16];
            loop {
                match std::io::Read::read(&mut stdin, &mut buf) {
                    Ok(0) => std::process::exit(137),
                    Ok(_) => continue,
                    Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(_) => std::process::exit(137),
                }
            }
        })
        .context("spawn parent-death watchdog")?;
    Ok(())
}

/// Human thread operations and read-only thread views (decision 0018).
fn thread(state: &Path, command: &ThreadCommand) -> Result<Value> {
    match command {
        ThreadCommand::Note {
            thread,
            run,
            supersedes,
            text,
        } => cpm::thread_note(
            state,
            *thread,
            &sact::thread::Note {
                text: text.clone(),
                run: *run,
                supersedes: *supersedes,
            },
        ),
        ThreadCommand::SaveView {
            thread,
            chart,
            title,
        } => cpm::thread_save_view(
            state,
            *thread,
            &serde_json::from_value(serde_json::json!({"chart":chart,"title":title}))?,
        ),
        ThreadCommand::New {
            budgets,
            temperament,
            model,
            title,
            labels,
        } => cpm::thread_new(
            state,
            &sact::ThreadNewArgs {
                budgets: budgets.as_deref().map(serde_json::from_str).transpose()?,
                temperament: temperament
                    .as_ref()
                    .map(std::fs::read_to_string)
                    .transpose()?,
                title: title.clone(),
                labels: labels.clone(),
                model: Some(model.clone()),
            },
        ),
        ThreadCommand::Change {
            budgets,
            temperament,
            temperament_toml,
            thread,
            title,
            add_labels,
            remove_labels,
            model,
        } => cpm::thread_change(
            state,
            *thread,
            &sact::ThreadChangeArgs {
                budgets: budgets.as_deref().map(serde_json::from_str).transpose()?,
                temperament: temperament
                    .as_ref()
                    .map(std::fs::read_to_string)
                    .transpose()?
                    .or_else(|| temperament_toml.clone()),
                title: title.clone(),
                add_labels: add_labels.clone(),
                remove_labels: remove_labels.clone(),
                model: model.clone(),
            },
        ),
        ThreadCommand::List {
            label,
            before,
            limit,
        } => cpm::thread_list(
            state,
            &sact::ThreadListArgs {
                label: label.clone(),
                before: *before,
                limit: *limit,
            },
        ),
        ThreadCommand::Show {
            thread,
            run_offset,
            run_limit,
        } => cpm::thread_inspect(
            state,
            &sact::ThreadInspectArgs {
                thread: *thread,
                run_offset: *run_offset,
                run_limit: *run_limit,
            },
        ),
    }
}

/// Parses a command-line value into one of Sact's typed filters.
fn typed<T: serde::de::DeserializeOwned>(value: &str) -> Result<T> {
    Ok(serde_json::from_value(json!(value))?)
}

fn print_json(value: &Value) -> Result<()> {
    println!("{}", serde_json::to_string_pretty(value)?);
    Ok(())
}

pub(crate) fn summarize_inspection(report: &mut Value) {
    if let Some(attempts) = report["attempts"].as_array_mut() {
        for attempt in attempts {
            let failed = matches!(
                attempt["status"].as_str(),
                Some("failed" | "denied" | "cancelled" | "interrupted")
            );
            if let Some(fields) = attempt.as_object_mut() {
                fields.remove("arguments");
                fields.remove("policy");
                if !failed {
                    fields.remove("output");
                }
            }
        }
    }
    if let Some(checks) = report["datasets"]["definition_checks"].as_array_mut() {
        for check in checks {
            if let Some(fields) = check.as_object_mut() {
                fields.remove("definition");
                fields.remove("evidence");
                fields.remove("results");
            }
        }
    }
}
