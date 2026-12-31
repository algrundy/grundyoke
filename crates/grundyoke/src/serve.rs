//! Loopback HTTP/SSE server (`grundyoke serve`) for remote Grundyoke clients.
//!
//! ## Architecture and ownership
//!
//! - **Loopback only.** Binds exclusively to loopback (`127.0.0.1` or `::1`)
//!   and is reached remotely over SSH port forwarding.
//! - **Private bearer authentication.** Every endpoint requires
//!   `Authorization: Bearer <token>`, validated in constant time against a
//!   `0600` token file (default `<state>/serve.token`, created automatically if
//!   missing). The token is never accepted on the command line or logged.
//! - **Supervised child execution.** The server holds `<state>/server.lock` so
//!   only one server owns a state directory, and runs `cpm::recover` at startup
//!   to initialize the database and mark any crashed run `interrupted`. Each
//!   submitted run spawns the existing `grundyoke wallace` CLI path as a child
//!   process. That child alone holds `<state>/writer.lock` for the run's
//!   lifetime, reusing CPM admission, Starlark policies, Wallace's MCP path,
//!   and `cpm::cancel`.
//! - **Threads (decision 0018).** `POST /runs` takes an optional `thread`;
//!   without one the worker starts a thread whose profile is the given or
//!   default model. `POST /threads` and `POST /threads/{id}/events` are human
//!   thread changes: they take the run slot while CPM holds the writer lock
//!   briefly, so they answer `409 busy` while a run is active.
//! - **Read-only observation.** `GET /runs`, `GET /runs/{id}`,
//!   `GET /runs/{id}/events`, `GET /threads`, `GET /threads/{id}`,
//!   `GET /artifacts/{digest}`, and saved-view routes
//!   read directly through CPM's read-only observer paths without taking
//!   `writer.lock`, allowing multiple concurrent observers alongside one active
//!   recorded run.
//! - **Cancellation and settlement.** Client disconnect only drops the client's
//!   HTTP/SSE handler; run lifetime belongs to the server. Explicit
//!   `POST /runs/{id}/cancel` sends `SIGTERM` to the supervised child (with
//!   `SIGKILL` escalation after the grace period) and keeps the writer slot
//!   occupied until the child is reaped and CPM records a terminal status. If
//!   `cpm::recover` cannot commit (SQLite busy, `writer.lock` held), settlement
//!   is retried with a capped backoff and the error is published as
//!   `recovery_error`; admission stays busy until the run settles.
//! - **Drain vs. crash recovery.** Planned shutdown (`SIGTERM`/`SIGINT`) stops
//!   admitting new runs (`503`) and drains any active run before exiting. The
//!   worker runs in its own process group, so a terminal's Ctrl+C reaches only
//!   the server and starts a drain rather than cancelling the run. An
//!   unexpected server crash closes the child's private stdin watchdog pipe so
//!   the child exits without recording `cancelled`, leaving the next startup's
//!   `cpm::recover` to mark it `interrupted`.

use std::convert::Infallible;
use std::fs::{self, File, OpenOptions};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail, ensure};
use axum::body::Body;
use axum::extract::{DefaultBodyLimit, Path as AxumPath, Query, Request, State};
use axum::http::header::{
    AUTHORIZATION, CACHE_CONTROL, CONTENT_DISPOSITION, CONTENT_TYPE, ETAG, WWW_AUTHENTICATE,
};
use axum::http::{HeaderValue, StatusCode};
use axum::middleware::{self, Next};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use cpm::ArtifactLookup;
use futures_util::stream::{self, Stream};
use rand::RngCore;
use serde::Deserialize;
use serde_json::{Value, json};
use subtle::ConstantTimeEq;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};
use tokio::net::TcpListener;
use tokio::process::{Child, ChildStdin, Command};
use tokio::sync::{Notify, oneshot, watch};

use crate::summarize_inspection;

const MAX_OBJECTIVE_CHARS: usize = 12_000;
const MAX_MODEL_CHARS: usize = 256;
const MAX_REQUEST_BODY_BYTES: usize = 64 * 1024;
const MAX_HTTP_ARTIFACT_BYTES: u64 = 64 * 1024 * 1024;
const STARTUP_RUN_ID_TIMEOUT: Duration = Duration::from_secs(30);
const POLL_INTERVAL: Duration = Duration::from_millis(250);
const EXTERNAL_POLL_INTERVAL: Duration = Duration::from_millis(500);
const STDERR_TAIL_BYTES: usize = 16 * 1024;
const SETTLE_RETRY_INITIAL: Duration = Duration::from_millis(250);
const SETTLE_RETRY_MAX: Duration = Duration::from_secs(5);

#[derive(Clone)]
pub(crate) struct ServeConfig {
    pub state: PathBuf,
    pub max_download_mib: u64,
    pub allow_full_import: bool,
    pub execution_slots: usize,
    pub compiled_cache_mib: u64,
    pub max_input_kib: u64,
    pub bind: SocketAddr,
    pub model: String,
    pub token_file: Option<PathBuf>,
    pub cancel_grace: Duration,
    pub shutdown_drain: Duration,
    /// Hold a logind sleep inhibitor while a run occupies the slot.
    pub inhibit_sleep: bool,
    pub worker_exe: PathBuf,
}

struct AppState {
    config: ServeConfig,
    token: String,
    _server_lock: File,
    slot: Mutex<SlotState>,
    draining: AtomicBool,
    slot_changed: Notify,
    shutdown_rx: watch::Receiver<bool>,
    /// When a client last acted (any authenticated request except
    /// `GET /health`) or a run last settled. `/health` reports the time since
    /// as `idle_seconds` for the host's idle policy (decision 0025); the
    /// server itself makes no power decision. `Instant` does not advance
    /// while the host is suspended, so only awake idle time counts.
    last_activity: Mutex<Instant>,
}

enum SlotState {
    Idle,
    Starting,
    Active(ActiveHandle),
}

struct ActiveHandle {
    run_id: i64,
    cancelling: bool,
    cancel_tx: Option<oneshot::Sender<()>>,
    events: watch::Sender<RunSnapshot>,
    /// Set while the worker has exited but CPM has not yet recorded a
    /// terminal status (settlement is retrying). The slot stays busy.
    recovery_error: Option<String>,
}

impl ActiveHandle {
    fn request_cancel(&mut self) {
        self.cancelling = true;
        if let Some(cancel_tx) = self.cancel_tx.take() {
            let _ = cancel_tx.send(());
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct RunSnapshot {
    run_id: i64,
    status: String,
    cancelling: bool,
    terminal: bool,
    active_attempt: Option<Value>,
    attempt_count: usize,
    fingerprint: String,
    report: Value,
    recovery_error: Option<String>,
}

impl RunSnapshot {
    fn with_recovery_error(mut self, error: Option<String>) -> Self {
        self.fingerprint = format!("{}|{error:?}", self.fingerprint);
        self.recovery_error = error;
        self
    }

    fn from_report(run_id: i64, cancelling: bool, full_report: Value, settled: bool) -> Self {
        let status = full_report["run"]["status"]
            .as_str()
            .unwrap_or("unknown")
            .to_owned();
        let terminal = settled;
        let attempts = full_report["attempts"].as_array();
        let attempt_count = attempts.map_or(0, Vec::len);
        let active_attempt = find_active_attempt(&full_report);
        let last_attempt = attempts.and_then(|list| list.last()).map(|attempt| {
            (
                attempt["id"].as_i64(),
                attempt["status"].as_str().unwrap_or_default().to_owned(),
                attempt["finished_at"].as_str().map(str::to_owned),
            )
        });
        let fingerprint = format!(
            "{status}|{cancelling}|{terminal}|{attempt_count}|{:?}",
            last_attempt
        );
        let report = if terminal {
            full_report
        } else {
            let mut summary = full_report;
            summarize_inspection(&mut summary);
            summary
        };
        Self {
            run_id,
            status,
            cancelling,
            terminal,
            active_attempt,
            attempt_count,
            fingerprint,
            report,
            recovery_error: None,
        }
    }

    fn to_payload(&self) -> Value {
        json!({
            "run_id": self.run_id,
            "status": self.status,
            "cancelling": self.cancelling,
            "active_attempt": self.active_attempt,
            "attempt_count": self.attempt_count,
            "report": self.report,
            "recovery_error": self.recovery_error,
        })
    }
}

fn is_terminal(status: &str) -> bool {
    matches!(status, "completed" | "failed" | "cancelled" | "interrupted")
}

fn find_active_attempt(report: &Value) -> Option<Value> {
    let attempts = report["attempts"].as_array()?;
    attempts.iter().rev().find_map(|attempt| {
        let status = attempt["status"].as_str()?;
        if matches!(status, "running" | "queued") {
            Some(json!({
                "id": attempt["id"],
                "capability": attempt["capability"],
                "status": status,
            }))
        } else {
            None
        }
    })
}

pub(crate) async fn run(config: ServeConfig) -> Result<()> {
    ensure!(
        config.bind.ip().is_loopback(),
        "grundyoke serve binds only to loopback addresses (such as 127.0.0.1:4810); \
         reach it remotely over SSH port forwarding"
    );
    validate_model(&config.model)?;
    ensure!(
        !config.cancel_grace.is_zero(),
        "--cancel-grace-seconds must be at least 1"
    );
    ensure!(
        !config.shutdown_drain.is_zero(),
        "--shutdown-drain-seconds must be at least 1"
    );

    fs::create_dir_all(&config.state)
        .with_context(|| format!("create state directory {}", config.state.display()))?;
    let server_lock = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(config.state.join("server.lock"))?;
    server_lock
        .try_lock()
        .context("another `grundyoke serve` process is already running on this state directory")?;

    // Initialize the state directory, clean any partial files, and recover any
    // previously crashed run as `interrupted` before accepting connections.
    cpm::recover(&config.state)?;

    let token_path = config
        .token_file
        .clone()
        .unwrap_or_else(|| config.state.join("serve.token"));
    let token = load_or_create_token(&token_path)?;

    let listener = TcpListener::bind(config.bind)
        .await
        .with_context(|| format!("bind loopback listener on {}", config.bind))?;
    let local_addr = listener.local_addr()?;

    let (shutdown_tx, shutdown_rx) = watch::channel(false);
    let state = Arc::new(AppState {
        config,
        token,
        _server_lock: server_lock,
        slot: Mutex::new(SlotState::Idle),
        draining: AtomicBool::new(false),
        slot_changed: Notify::new(),
        shutdown_rx,
        last_activity: Mutex::new(Instant::now()),
    });

    eprintln!(
        "Grundyoke server listening on http://{local_addr} (state: {}, model: {}, token file: {})",
        state.config.state.display(),
        state.config.model,
        token_path.display()
    );

    let router = build_router(Arc::clone(&state));
    let shutdown_state = Arc::clone(&state);
    let shutdown_future = async move {
        coordinate_shutdown(shutdown_state, shutdown_tx).await;
    };

    axum::serve(listener, router)
        .with_graceful_shutdown(shutdown_future)
        .await
        .context("Grundyoke HTTP server stopped with an error")?;
    Ok(())
}

fn build_router(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/runs", get(list_runs).post(create_run))
        .route("/runs/{id}", get(get_run))
        .route("/runs/{id}/events", get(run_events))
        .route("/runs/{id}/cancel", post(cancel_run))
        .route("/threads", get(list_threads).post(create_thread))
        .route("/threads/{id}", get(get_thread))
        .route("/diagnostics", get(get_diagnostics))
        .route("/diagnostics/export", get(export_diagnostics))
        .route("/diagnostics/review", post(review_diagnostics))
        .route("/attempts/{id}", get(get_attempt))
        .route("/threads/{id}/notes", post(add_note))
        .route("/threads/{id}/views", post(save_thread_view))
        .route("/threads/{id}/events", post(change_thread))
        .route("/artifacts/{digest}", get(get_artifact))
        .route("/imports", get(list_imports))
        .route("/imports/{id}", post(decide_import))
        .route("/views", get(list_views))
        .route("/views/{id}", get(get_view))
        .layer(middleware::from_fn_with_state(
            Arc::clone(&state),
            require_bearer,
        ))
        .layer(DefaultBodyLimit::max(MAX_REQUEST_BODY_BYTES))
        .with_state(state)
}

async fn require_bearer(
    State(state): State<Arc<AppState>>,
    request: Request,
    next: Next,
) -> Response {
    let authorized = request
        .headers()
        .get(AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|header| header.strip_prefix("Bearer "))
        .is_some_and(|provided| bool::from(provided.as_bytes().ct_eq(state.token.as_bytes())));
    if !authorized {
        let mut response = api_error(
            StatusCode::UNAUTHORIZED,
            "unauthorized",
            "missing or invalid bearer token",
        );
        response.headers_mut().insert(
            WWW_AUTHENTICATE,
            HeaderValue::from_static("Bearer realm=\"grundyoke\""),
        );
        return response;
    }
    // The idle checker polls /health; counting it would keep the host awake.
    if request.uri().path() != "/health" {
        state.touch_activity();
    }
    next.run(request).await
}

impl AppState {
    fn touch_activity(&self) {
        *self.last_activity.lock().expect("activity lock poisoned") = Instant::now();
    }

    fn idle_seconds(&self, busy: bool) -> u64 {
        if busy {
            return 0;
        }
        self.last_activity
            .lock()
            .expect("activity lock poisoned")
            .elapsed()
            .as_secs()
    }
}

async fn health(State(state): State<Arc<AppState>>) -> Response {
    let draining = state.draining.load(Ordering::SeqCst);
    let (busy, active_run_id, active_state, recovery_error) = {
        let slot = state.slot.lock().expect("slot lock poisoned");
        match &*slot {
            SlotState::Idle => (false, None, None, None),
            SlotState::Starting => (true, None, Some("starting"), None),
            SlotState::Active(handle) => (
                true,
                Some(handle.run_id),
                Some(if handle.cancelling {
                    "cancelling"
                } else {
                    "running"
                }),
                handle.recovery_error.clone(),
            ),
        }
    };
    Json(json!({
        "status": if draining { "draining" } else { "ok" },
        "draining": draining,
        "model": state.config.model,
        "thread_context":true,
        "allow_full_import": state.config.allow_full_import,
        "busy": busy,
        "active_run_id": active_run_id,
        "active_state": active_state,
        "recovery_error": recovery_error,
        "idle_seconds": state.idle_seconds(busy),
    }))
    .into_response()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateRunRequest {
    objective: Option<String>,
    rerun_of: Option<i64>,
    #[serde(default)]
    model: Option<String>,
    /// The thread to run in. Without it, the run starts a new thread.
    #[serde(default)]
    thread: Option<i64>,
}

/// Takes the single run slot, or answers why it is unavailable. Thread
/// changes take it too: they need the state's writer lock, which a running
/// worker holds.
fn claim_slot(state: &AppState) -> std::result::Result<(), Response> {
    let mut slot = state.slot.lock().expect("slot lock poisoned");
    if state.draining.load(Ordering::SeqCst) {
        return Err(api_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "draining",
            "server is shutting down and not accepting new runs",
        ));
    }
    match &*slot {
        SlotState::Idle => {
            *slot = SlotState::Starting;
            Ok(())
        }
        SlotState::Starting => Err((
            StatusCode::CONFLICT,
            Json(json!({
                "code": "busy",
                "error": "another run is currently starting on this runtime",
                "active_run_id": Value::Null,
                "active_state": "starting",
            })),
        )
            .into_response()),
        SlotState::Active(handle) => {
            let active_state = if handle.cancelling {
                "cancelling"
            } else {
                "running"
            };
            Err((
                StatusCode::CONFLICT,
                Json(json!({
                    "code": "busy",
                    "error": format!("run {} is already {active_state} on this runtime", handle.run_id),
                    "active_run_id": handle.run_id,
                    "active_state": active_state,
                    "recovery_error": handle.recovery_error,
                })),
            )
                .into_response())
        }
    }
}

struct SlotResetGuard {
    state: Arc<AppState>,
    armed: bool,
}

impl SlotResetGuard {
    fn new(state: Arc<AppState>) -> Self {
        Self { state, armed: true }
    }

    fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for SlotResetGuard {
    fn drop(&mut self) {
        if self.armed {
            if let Ok(mut slot) = self.state.slot.lock() {
                *slot = SlotState::Idle;
            }
            self.state.slot_changed.notify_waiters();
        }
    }
}

async fn create_run(
    State(state): State<Arc<AppState>>,
    Json(body): Json<CreateRunRequest>,
) -> Response {
    let objective = if let Some(id) = body.rerun_of {
        if body.thread.is_some() || body.objective.is_some() {
            return api_error(
                StatusCode::BAD_REQUEST,
                "invalid_request",
                "rerun_of replaces objective and thread",
            );
        }
        let dir = state.config.state.clone();
        match tokio::task::spawn_blocking(move || cpm::replay_target(&dir, id)).await {
            Ok(Ok(_)) => None,
            Ok(Err(e)) => {
                return api_error(StatusCode::BAD_REQUEST, "invalid_request", &e.to_string());
            }
            Err(e) => {
                return api_error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "read_failed",
                    &e.to_string(),
                );
            }
        }
    } else {
        Some(
            match validate_objective(body.objective.as_deref().unwrap_or_default()) {
                Ok(objective) => objective,
                Err(error) => return api_error(StatusCode::BAD_REQUEST, "invalid_request", &error),
            },
        )
    };
    let model = match body.model {
        Some(model) => match validate_model(&model) {
            Ok(()) => Some(model.trim().to_owned()),
            Err(error) => {
                return api_error(
                    StatusCode::BAD_REQUEST,
                    "invalid_request",
                    &format!("{error:#}"),
                );
            }
        },
        None => None,
    };

    if let Some(thread) = body.thread {
        match thread_known(&state, thread).await {
            Ok(true) => {}
            Ok(false) => {
                return api_error(
                    StatusCode::NOT_FOUND,
                    "not_found",
                    &format!("no thread {thread}"),
                );
            }
            Err(response) => return response,
        }
    }
    if let Err(response) = claim_slot(&state) {
        return response;
    }
    let mut guard = SlotResetGuard::new(Arc::clone(&state));
    let mut command = Command::new(&state.config.worker_exe);
    command
        .arg("--state")
        .arg(&state.config.state)
        .arg("--max-download-mib")
        .arg(state.config.max_download_mib.to_string())
        .arg("--execution-slots")
        .arg(state.config.execution_slots.to_string())
        .arg("--compiled-cache-mib")
        .arg(state.config.compiled_cache_mib.to_string())
        .arg("--max-input-kib")
        .arg(state.config.max_input_kib.to_string());
    if state.config.allow_full_import {
        command.arg("--allow-full-import");
    }
    command.arg("wallace").arg("--abort-on-stdin-eof");
    // A prompt run joins its thread and runs on the thread's profile; a model
    // given with a thread is recorded as an override. Without a thread, the
    // worker creates one whose profile is the given or default model.
    if let Some(id) = body.rerun_of {
        command.arg("--rerun").arg(id.to_string());
        if let Some(model) = model {
            command.arg("--model").arg(model);
        }
    } else {
        match (body.thread, model) {
            (Some(thread), model) => {
                command.arg("--thread").arg(thread.to_string());
                if let Some(model) = model {
                    command.arg("--model").arg(model);
                }
            }
            (None, model) => {
                command
                    .arg("--model")
                    .arg(model.unwrap_or_else(|| state.config.model.clone()));
            }
        }
    }
    if let Some(text) = objective {
        command.arg("--").arg(text);
    }
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // Put the worker in its own process group. Run in a terminal, the server
    // belongs to the foreground job, and Ctrl+C (SIGINT), Ctrl+\ (SIGQUIT)
    // and Ctrl+Z (SIGTSTP) reach every process in that job. Only the server
    // should see them: it drains instead of cancelling. The worker stops only
    // when the server signals its PID (explicit cancel, drain timeout, second
    // signal) or when the server dies and the stdin pipe closes.
    #[cfg(unix)]
    command.process_group(0);

    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => {
            return api_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "launch_failed",
                &format!("failed to start Grundyoke worker: {error}"),
            );
        }
    };

    let child_stdin = match child.stdin.take() {
        Some(stdin) => stdin,
        None => {
            let _ = child.start_kill();
            let _ = child.wait().await;
            return api_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "launch_failed",
                "worker stdin pipe unavailable",
            );
        }
    };
    if let Some(stdout) = child.stdout.take() {
        tokio::spawn(drain_pipe(stdout));
    }
    let Some(stderr) = child.stderr.take() else {
        let _ = child.start_kill();
        let _ = child.wait().await;
        return api_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "launch_failed",
            "worker stderr pipe unavailable",
        );
    };

    let mut stderr_reader = BufReader::new(stderr);
    let startup =
        tokio::time::timeout(STARTUP_RUN_ID_TIMEOUT, wait_for_run_id(&mut stderr_reader)).await;

    let run_id = match startup {
        Ok(Ok(Some(run_id))) => run_id,
        Ok(Ok(None)) => {
            // Child exited before recording a run.
            let _ = child.wait().await;
            let tail = String::new();
            return api_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "launch_failed",
                &format!("worker exited before recording a run{tail}"),
            );
        }
        Ok(Err(stderr_tail)) => {
            let _ = child.wait().await;
            let trimmed = stderr_tail.trim();
            if trimmed.contains("another Grundyoke process is using this state directory") {
                return (
                    StatusCode::CONFLICT,
                    Json(json!({
                        "code": "busy",
                        "error": trimmed,
                        "active_run_id": Value::Null,
                        "active_state": "external_writer",
                    })),
                )
                    .into_response();
            }
            return api_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "launch_failed",
                if trimmed.is_empty() {
                    "worker exited before recording a run"
                } else {
                    trimmed
                },
            );
        }
        Err(_) => {
            let _ = child.start_kill();
            let _ = child.wait().await;
            return api_error(
                StatusCode::GATEWAY_TIMEOUT,
                "launch_timeout",
                "worker did not record a run ID before the startup timeout",
            );
        }
    };

    // Keep draining stderr for the remainder of the child's lifetime so the
    // pipe buffer never blocks the worker.
    tokio::spawn(drain_buf_reader(stderr_reader));

    // Confirm the durable CPM record is readable before returning the run ID.
    let initial_report = match wait_for_persisted_run(&state.config.state, run_id).await {
        Ok(report) => report,
        Err(error) => {
            let _ = child.start_kill();
            let _ = child.wait().await;
            let state_dir = state.config.state.clone();
            let _ = tokio::task::spawn_blocking(move || cpm::recover(&state_dir)).await;
            return api_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "record_unavailable",
                &format!("run {run_id} could not be read back from CPM: {error:#}"),
            );
        }
    };

    let snapshot = RunSnapshot::from_report(run_id, false, initial_report.clone(), false);
    let (events_tx, _) = watch::channel(snapshot);
    let (cancel_tx, cancel_rx) = oneshot::channel();

    {
        let mut slot = state.slot.lock().expect("slot lock poisoned");
        *slot = SlotState::Active(ActiveHandle {
            run_id,
            cancelling: false,
            cancel_tx: Some(cancel_tx),
            events: events_tx.clone(),
            recovery_error: None,
        });
    }
    guard.disarm();
    state.slot_changed.notify_waiters();

    tokio::spawn(supervise_run(
        Arc::clone(&state),
        run_id,
        child,
        child_stdin,
        cancel_rx,
        events_tx,
    ));

    (
        StatusCode::CREATED,
        Json(json!({
            "run_id": run_id,
            "status": initial_report["run"]["status"],
            "snapshot": initial_report,
        })),
    )
        .into_response()
}

/// Reads lines from the child's stderr until `Grundyoke run <id>` appears.
/// Returns `Ok(Some(id))` on match, or `Err(stderr_tail)` if EOF occurs first.
async fn wait_for_run_id<R: tokio::io::AsyncRead + Unpin>(
    reader: &mut BufReader<R>,
) -> std::result::Result<Option<i64>, String> {
    let mut tail = String::new();
    let mut line = String::new();
    loop {
        line.clear();
        match reader.read_line(&mut line).await {
            Ok(0) => return Err(tail),
            Ok(_) => {
                if let Some(run_id) = parse_run_id_line(&line) {
                    return Ok(Some(run_id));
                }
                tail.push_str(&line);
                if tail.len() > STDERR_TAIL_BYTES {
                    let keep_from = tail.len() - STDERR_TAIL_BYTES;
                    let start = tail.ceil_char_boundary(keep_from);
                    tail.drain(..start);
                }
            }
            Err(error) => {
                tail.push_str(&format!("\nstderr read error: {error}"));
                return Err(tail);
            }
        }
    }
}

fn parse_run_id_line(line: &str) -> Option<i64> {
    let trimmed = line.trim();
    let rest = trimmed.strip_prefix("Grundyoke run ")?;
    let id = rest.parse::<i64>().ok()?;
    (id > 0).then_some(id)
}

async fn wait_for_persisted_run(state_dir: &Path, run_id: i64) -> Result<Value> {
    for attempt in 0..20 {
        let dir = state_dir.to_owned();
        let report = tokio::task::spawn_blocking(move || cpm::try_inspect(&dir, run_id))
            .await
            .context("inspect worker stopped")??;
        if let Some(report) = report {
            return Ok(report);
        }
        if attempt < 19 {
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    }
    bail!("run {run_id} was not visible in CPM after admission");
}

async fn drain_pipe<R: tokio::io::AsyncRead + Unpin>(mut reader: R) {
    let mut buf = [0u8; 4096];
    while let Ok(read) = reader.read(&mut buf).await {
        if read == 0 {
            break;
        }
    }
}

async fn drain_buf_reader<R: tokio::io::AsyncRead + Unpin>(mut reader: BufReader<R>) {
    let mut buf = [0u8; 4096];
    while let Ok(read) = reader.read(&mut buf).await {
        if read == 0 {
            break;
        }
    }
}

/// Supervises the single active child process from run admission until exit,
/// cancellation settlement, optional recovery, and writer-slot release.
async fn supervise_run(
    state: Arc<AppState>,
    run_id: i64,
    mut child: Child,
    child_stdin: ChildStdin,
    mut cancel_rx: oneshot::Receiver<()>,
    events_tx: watch::Sender<RunSnapshot>,
) {
    let inhibitor = SleepInhibitor::acquire(state.config.inhibit_sleep, run_id).await;
    let mut poll = tokio::time::interval(POLL_INTERVAL);
    poll.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    let mut cancel_sent = false;
    let mut forced_kill = false;
    let kill_sleep = tokio::time::sleep(Duration::from_secs(3600));
    tokio::pin!(kill_sleep);
    let mut kill_armed = false;

    loop {
        tokio::select! {
            _ = child.wait() => {
                break;
            }
            _ = &mut cancel_rx, if !cancel_sent => {
                cancel_sent = true;
                // Update SSE watchers immediately that cancellation was requested.
                let dir = state.config.state.clone();
                if let Ok(Ok(Some(report))) = tokio::task::spawn_blocking(move || cpm::try_inspect(&dir, run_id)).await {
                    let snapshot = RunSnapshot::from_report(run_id, true, report, false);
                    events_tx.send_if_modified(|current| {
                        if current.fingerprint != snapshot.fingerprint {
                            *current = snapshot;
                            true
                        } else {
                            false
                        }
                    });
                }
                if let Some(pid) = child.id() {
                    send_sigterm(pid).await;
                } else {
                    let _ = child.start_kill();
                }
                kill_sleep.as_mut().reset(tokio::time::Instant::now() + state.config.cancel_grace);
                kill_armed = true;
            }
            _ = &mut kill_sleep, if kill_armed => {
                kill_armed = false;
                forced_kill = true;
                let _ = child.start_kill();
            }
            _ = poll.tick() => {
                let dir = state.config.state.clone();
                if let Ok(Ok(Some(report))) = tokio::task::spawn_blocking(move || cpm::try_inspect(&dir, run_id)).await {
                    let status = report["run"]["status"].as_str().unwrap_or("unknown");
                    // Wait until child.wait() reaps the child and releases the slot before sending terminal.
                    if !is_terminal(status) {
                        let snapshot = RunSnapshot::from_report(run_id, cancel_sent, report, false);
                        events_tx.send_if_modified(|current| {
                            if current.fingerprint != snapshot.fingerprint {
                                *current = snapshot;
                                true
                            } else {
                                false
                            }
                        });
                    }
                }
            }
        }
    }

    // The child process is now reaped and its writer lock is released by the OS.
    drop(child_stdin);

    // Settle while the slot is STILL occupied: admission stays busy until CPM
    // holds a terminal status for this run, so the next worker never starts
    // beside an unsettled record.
    let final_report = settle_run(
        &state,
        run_id,
        cancel_sent || forced_kill,
        cancel_sent,
        &events_tx,
    )
    .await;

    // Release the writer slot BEFORE broadcasting the terminal SSE event so
    // any caller that submits the next run immediately upon seeing `terminal`
    // finds the slot already idle and `writer.lock` free.
    {
        let mut slot = state.slot.lock().expect("slot lock poisoned");
        *slot = SlotState::Idle;
        state.touch_activity();
        let terminal = RunSnapshot::from_report(run_id, false, final_report, true);
        let _ = events_tx.send(terminal);
    }
    state.slot_changed.notify_waiters();
    // Sleep is allowed again only once the run is settled and the slot is idle.
    drop(inhibitor);
}

/// A logind sleep inhibitor held for one run (`--inhibit-sleep-during-runs`).
///
/// The lock belongs to a `systemd-inhibit --what=sleep --mode=block` child that
/// runs `cat` on a pipe from this process. Dropping the guard kills the child,
/// and if the server dies the pipe closes and `cat` exits, so the lock never
/// outlives the server. Failure to take the lock is logged and the run goes on:
/// the inhibitor protects a run from idle suspend, it is not a precondition.
struct SleepInhibitor {
    child: Option<Child>,
    run_id: i64,
}

impl SleepInhibitor {
    async fn acquire(enabled: bool, run_id: i64) -> Self {
        let none = Self {
            child: None,
            run_id,
        };
        if !enabled {
            return none;
        }
        let mut command = Command::new("systemd-inhibit");
        command
            .arg("--what=sleep")
            .arg("--mode=block")
            .arg("--who=grundyoke serve")
            .arg(format!("--why=Wallace run {run_id} is active"))
            .arg("cat")
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        // Like the worker, keep it out of the terminal's job so Ctrl+C during
        // a drain does not release the lock early.
        #[cfg(unix)]
        command.process_group(0);
        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(error) => {
                eprintln!(
                    "grundyoke serve: run {run_id}: could not hold a sleep inhibitor: {error}"
                );
                return none;
            }
        };
        // systemd-inhibit exits at once if logind or polkit refuses the lock.
        tokio::time::sleep(Duration::from_millis(200)).await;
        match child.try_wait() {
            Ok(None) => {
                eprintln!("grundyoke serve: run {run_id}: sleep inhibitor held");
                Self {
                    child: Some(child),
                    run_id,
                }
            }
            Ok(Some(status)) => {
                let mut message = String::new();
                if let Some(mut stderr) = child.stderr.take() {
                    let _ =
                        tokio::io::AsyncReadExt::read_to_string(&mut stderr, &mut message).await;
                }
                eprintln!(
                    "grundyoke serve: run {run_id}: sleep inhibitor refused ({status}): {}",
                    message.trim()
                );
                none
            }
            Err(error) => {
                eprintln!("grundyoke serve: run {run_id}: sleep inhibitor state unknown: {error}");
                Self {
                    child: Some(child),
                    run_id,
                }
            }
        }
    }
}

impl Drop for SleepInhibitor {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.start_kill();
            eprintln!(
                "grundyoke serve: run {}: sleep inhibitor released",
                self.run_id
            );
        }
    }
}

/// Retries settlement until CPM records a terminal status for `run_id`.
///
/// A worker that exits normally has already recorded `completed` or `failed`.
/// After a cancel, a forced kill, or a crash, `cpm::recover` must also run:
/// it removes partial `.tmp*` files and marks a still-`running` run and its
/// unfinished attempts `interrupted` (keeping `cancelled` when the worker
/// recorded it). Recovery fails while another SQLite connection holds the
/// write lock or another process holds `writer.lock`. Each failure is logged,
/// published as `recovery_error` (health, busy responses, SSE), and retried
/// after a delay that doubles from 250 ms up to 5 s.
async fn settle_run(
    state: &AppState,
    run_id: i64,
    force_recover: bool,
    cancelling: bool,
    events_tx: &watch::Sender<RunSnapshot>,
) -> Value {
    let mut delay = SETTLE_RETRY_INITIAL;
    loop {
        let dir = state.config.state.clone();
        let outcome = tokio::task::spawn_blocking(move || settle_once(&dir, run_id, force_recover))
            .await
            .unwrap_or_else(|error| Err(anyhow::anyhow!("settlement task failed: {error}")));
        let error = match outcome {
            Ok(report) => return report,
            Err(error) => format!("{error:#}"),
        };
        eprintln!(
            "Grundyoke server could not settle run {run_id}: {error}; retrying in {} ms",
            delay.as_millis()
        );
        {
            let mut slot = state.slot.lock().expect("slot lock poisoned");
            if let SlotState::Active(handle) = &mut *slot
                && handle.run_id == run_id
            {
                handle.recovery_error = Some(error.clone());
            }
        }
        let dir = state.config.state.clone();
        if let Ok(Ok(Some(report))) =
            tokio::task::spawn_blocking(move || cpm::try_inspect(&dir, run_id)).await
        {
            let snapshot = RunSnapshot::from_report(run_id, cancelling, report, false)
                .with_recovery_error(Some(error));
            events_tx.send_if_modified(|current| {
                if current.fingerprint != snapshot.fingerprint {
                    *current = snapshot;
                    true
                } else {
                    false
                }
            });
        }
        tokio::time::sleep(delay).await;
        delay = (delay * 2).min(SETTLE_RETRY_MAX);
    }
}

/// One settlement attempt. A returned report holds a terminal status.
fn settle_once(dir: &Path, run_id: i64, force_recover: bool) -> Result<Value> {
    let report = cpm::try_inspect(dir, run_id)?
        .with_context(|| format!("run {run_id} is missing during settlement"))?;
    let status = report["run"]["status"].as_str().unwrap_or("unknown");
    if !force_recover && is_terminal(status) {
        return Ok(report);
    }
    cpm::recover(dir).context("recover CPM state after the worker exited")?;
    let report = cpm::try_inspect(dir, run_id)?
        .with_context(|| format!("run {run_id} disappeared during recovery"))?;
    let status = report["run"]["status"].as_str().unwrap_or("unknown");
    ensure!(
        is_terminal(status),
        "run {run_id} is still {status} after recovery"
    );
    Ok(report)
}

#[cfg(unix)]
async fn send_sigterm(pid: u32) {
    let _ = Command::new("kill")
        .args(["-TERM", &pid.to_string()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .await;
}

#[cfg(not(unix))]
async fn send_sigterm(_pid: u32) {}

#[derive(Deserialize)]
struct RunListQuery {
    status: Option<String>,
    actor: Option<String>,
    thread: Option<i64>,
    before: Option<i64>,
    limit: Option<u32>,
}

async fn list_runs(
    State(state): State<Arc<AppState>>,
    Query(query): Query<RunListQuery>,
) -> Response {
    let status = match query.status.as_deref().map(parse_typed::<sact::RunStatus>) {
        Some(Ok(status)) => Some(status),
        Some(Err(_)) => {
            return api_error(
                StatusCode::BAD_REQUEST,
                "invalid_request",
                "status must be one of running, completed, failed, cancelled, interrupted",
            );
        }
        None => None,
    };
    let actor = match query.actor.as_deref().map(parse_typed::<sact::RunActor>) {
        Some(Ok(actor)) => Some(actor),
        Some(Err(_)) => {
            return api_error(
                StatusCode::BAD_REQUEST,
                "invalid_request",
                "actor must be one of human, wallace, mcp_client",
            );
        }
        None => None,
    };
    if let Some(limit) = query.limit
        && !(1..=sact::MAX_RUN_LIST).contains(&limit)
    {
        return api_error(
            StatusCode::BAD_REQUEST,
            "invalid_request",
            &format!("limit must be between 1 and {}", sact::MAX_RUN_LIST),
        );
    }
    let args = sact::RunListArgs {
        status,
        actor,
        thread: query.thread,
        before: query.before,
        limit: query.limit,
    };
    let dir = state.config.state.clone();
    match tokio::task::spawn_blocking(move || cpm::run_list(&dir, &args)).await {
        Ok(Ok(value)) => Json(value).into_response(),
        Ok(Err(error)) => api_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "read_failed",
            &format!("{error:#}"),
        ),
        Err(error) => api_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "read_failed",
            &error.to_string(),
        ),
    }
}

#[derive(Deserialize)]
struct InspectQuery {
    #[serde(default)]
    summary: bool,
}

async fn get_run(
    State(state): State<Arc<AppState>>,
    AxumPath(run_id): AxumPath<i64>,
    Query(query): Query<InspectQuery>,
) -> Response {
    if run_id <= 0 {
        return api_error(
            StatusCode::BAD_REQUEST,
            "invalid_request",
            "run ID must be a positive integer",
        );
    }
    let dir = state.config.state.clone();
    match tokio::task::spawn_blocking(move || cpm::try_inspect(&dir, run_id)).await {
        Ok(Ok(Some(mut report))) => {
            if query.summary {
                summarize_inspection(&mut report);
            }
            Json(report).into_response()
        }
        Ok(Ok(None)) => api_error(
            StatusCode::NOT_FOUND,
            "not_found",
            &format!("no run {run_id}"),
        ),
        Ok(Err(error)) => api_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "read_failed",
            &format!("{error:#}"),
        ),
        Err(error) => api_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "read_failed",
            &error.to_string(),
        ),
    }
}

async fn run_events(
    State(state): State<Arc<AppState>>,
    AxumPath(run_id): AxumPath<i64>,
) -> Response {
    if run_id <= 0 {
        return api_error(
            StatusCode::BAD_REQUEST,
            "invalid_request",
            "run ID must be a positive integer",
        );
    }

    // Grab an active subscription BEFORE reading the initial snapshot so no
    // transition between connect and first poll can be missed.
    let active_rx = {
        let slot = state.slot.lock().expect("slot lock poisoned");
        match &*slot {
            SlotState::Active(handle) if handle.run_id == run_id => Some((
                (handle.cancelling, handle.recovery_error.clone()),
                handle.events.subscribe(),
            )),
            _ => None,
        }
    };

    let dir = state.config.state.clone();
    let initial_report =
        match tokio::task::spawn_blocking(move || cpm::try_inspect(&dir, run_id)).await {
            Ok(Ok(Some(report))) => report,
            Ok(Ok(None)) => {
                return api_error(
                    StatusCode::NOT_FOUND,
                    "not_found",
                    &format!("no run {run_id}"),
                );
            }
            Ok(Err(error)) => {
                return api_error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "read_failed",
                    &format!("{error:#}"),
                );
            }
            Err(error) => {
                return api_error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "read_failed",
                    &error.to_string(),
                );
            }
        };

    let initial_cancelling = active_rx
        .as_ref()
        .is_some_and(|((cancelling, _), _)| *cancelling);
    let initial_recovery_error = active_rx.as_ref().and_then(|((_, error), _)| error.clone());
    let initial_settled = active_rx.is_none()
        && initial_report["run"]["status"]
            .as_str()
            .is_some_and(is_terminal);
    let initial =
        RunSnapshot::from_report(run_id, initial_cancelling, initial_report, initial_settled)
            .with_recovery_error(initial_recovery_error);
    let shutdown_rx = state.shutdown_rx.clone();

    let event_stream: std::pin::Pin<Box<dyn Stream<Item = Result<Event, Infallible>> + Send>> =
        if initial.terminal {
            let snapshot_event = sse_event("snapshot", &initial.to_payload());
            let terminal_event = sse_event("terminal", &initial.to_payload());
            Box::pin(stream::iter([Ok(snapshot_event), Ok(terminal_event)]))
        } else if let Some((_, rx)) = active_rx {
            Box::pin(active_sse_stream(
                Arc::clone(&state),
                run_id,
                initial,
                rx,
                shutdown_rx,
            ))
        } else {
            Box::pin(external_sse_stream(
                Arc::clone(&state),
                run_id,
                initial,
                shutdown_rx,
            ))
        };

    let mut response = Sse::new(event_stream)
        .keep_alive(
            KeepAlive::new()
                .interval(Duration::from_secs(15))
                .text("keep-alive"),
        )
        .into_response();
    response.headers_mut().insert(
        CACHE_CONTROL,
        HeaderValue::from_static("no-cache, no-store"),
    );
    response
}

fn active_sse_stream(
    state: Arc<AppState>,
    run_id: i64,
    initial: RunSnapshot,
    rx: watch::Receiver<RunSnapshot>,
    shutdown_rx: watch::Receiver<bool>,
) -> impl Stream<Item = Result<Event, Infallible>> + Send {
    struct ActiveStreamState {
        state: Arc<AppState>,
        run_id: i64,
        last: RunSnapshot,
        sent_initial: bool,
        done: bool,
        rx: watch::Receiver<RunSnapshot>,
        shutdown_rx: watch::Receiver<bool>,
    }

    stream::unfold(
        ActiveStreamState {
            state,
            run_id,
            last: initial,
            sent_initial: false,
            done: false,
            rx,
            shutdown_rx,
        },
        |mut s| async move {
            if s.done {
                return None;
            }
            if !s.sent_initial {
                s.sent_initial = true;
                let event = sse_event("snapshot", &s.last.to_payload());
                return Some((Ok(event), s));
            }
            loop {
                // Check if the watch channel already holds a newer snapshot than `s.last`.
                let current = s.rx.borrow_and_update().clone();
                if current.terminal {
                    s.done = true;
                    let event = sse_event("terminal", &current.to_payload());
                    return Some((Ok(event), s));
                }
                if current.fingerprint != s.last.fingerprint {
                    let event_name = if current.cancelling && !s.last.cancelling {
                        "cancelling"
                    } else if current.recovery_error.is_some()
                        && current.recovery_error != s.last.recovery_error
                    {
                        "recovery_error"
                    } else {
                        "progress"
                    };
                    s.last = current;
                    let event = sse_event(event_name, &s.last.to_payload());
                    return Some((Ok(event), s));
                }

                tokio::select! {
                    changed = s.rx.changed() => {
                        if changed.is_err() {
                            // Supervisor finished and dropped sender; read final committed state.
                            s.done = true;
                            let dir = s.state.config.state.clone();
                            let run_id = s.run_id;
                            // Only a committed terminal status ends the stream with
                            // `terminal`; otherwise (server shutting down before
                            // settlement) close it so the client reconnects and
                            // reads the record again.
                            if let Ok(Ok(Some(report))) = tokio::task::spawn_blocking(move || cpm::try_inspect(&dir, run_id)).await
                                && report["run"]["status"].as_str().is_some_and(is_terminal)
                            {
                                let final_snapshot = RunSnapshot::from_report(run_id, false, report, true);
                                let event = sse_event("terminal", &final_snapshot.to_payload());
                                return Some((Ok(event), s));
                            }
                            return None;
                        }
                    }
                    _ = s.shutdown_rx.changed() => {
                        // The supervisor publishes the terminal report before shutdown.
                        if *s.shutdown_rx.borrow() && !s.rx.borrow().terminal {
                            return None;
                        }
                    }
                }
            }
        },
    )
}

fn external_sse_stream(
    state: Arc<AppState>,
    run_id: i64,
    initial: RunSnapshot,
    shutdown_rx: watch::Receiver<bool>,
) -> impl Stream<Item = Result<Event, Infallible>> + Send {
    struct ExternalStreamState {
        state: Arc<AppState>,
        run_id: i64,
        last: RunSnapshot,
        sent_initial: bool,
        done: bool,
        shutdown_rx: watch::Receiver<bool>,
    }

    stream::unfold(
        ExternalStreamState {
            state,
            run_id,
            last: initial,
            sent_initial: false,
            done: false,
            shutdown_rx,
        },
        |mut s| async move {
            if s.done {
                return None;
            }
            if !s.sent_initial {
                s.sent_initial = true;
                let event = sse_event("snapshot", &s.last.to_payload());
                return Some((Ok(event), s));
            }
            loop {
                tokio::select! {
                    _ = tokio::time::sleep(EXTERNAL_POLL_INTERVAL) => {}
                    _ = s.shutdown_rx.changed() => {
                        if *s.shutdown_rx.borrow() {
                            return None;
                        }
                    }
                }
                let dir = s.state.config.state.clone();
                let run_id = s.run_id;
                let Ok(Ok(Some(report))) =
                    tokio::task::spawn_blocking(move || cpm::try_inspect(&dir, run_id)).await
                else {
                    continue;
                };
                let settled = report["run"]["status"].as_str().is_some_and(is_terminal);
                let next = RunSnapshot::from_report(run_id, false, report, settled);
                if next.terminal {
                    s.done = true;
                    let event = sse_event("terminal", &next.to_payload());
                    return Some((Ok(event), s));
                }
                if next.fingerprint != s.last.fingerprint {
                    s.last = next;
                    let event = sse_event("progress", &s.last.to_payload());
                    return Some((Ok(event), s));
                }
            }
        },
    )
}

fn sse_event(name: &str, payload: &Value) -> Event {
    Event::default().event(name).data(payload.to_string())
}

async fn cancel_run(
    State(state): State<Arc<AppState>>,
    AxumPath(run_id): AxumPath<i64>,
) -> Response {
    if run_id <= 0 {
        return api_error(
            StatusCode::BAD_REQUEST,
            "invalid_request",
            "run ID must be a positive integer",
        );
    }

    if trigger_active_cancel(&state, run_id) {
        return (
            StatusCode::ACCEPTED,
            Json(json!({
                "run_id": run_id,
                "status": "cancelling",
                "accepted": true,
                "message": "cancellation requested; waiting for active run to settle",
            })),
        )
            .into_response();
    }

    let dir = state.config.state.clone();
    match tokio::task::spawn_blocking(move || cpm::try_inspect(&dir, run_id)).await {
        Ok(Ok(None)) => api_error(
            StatusCode::NOT_FOUND,
            "not_found",
            &format!("no run {run_id}"),
        ),
        Ok(Ok(Some(report))) => {
            let status = report["run"]["status"].as_str().unwrap_or("unknown");
            if is_terminal(status) {
                (
                    StatusCode::CONFLICT,
                    Json(json!({
                        "code": "already_ended",
                        "run_id": run_id,
                        "status": status,
                        "error": format!("run {run_id} has already ended with status {status}"),
                    })),
                )
                    .into_response()
            } else {
                (
                    StatusCode::CONFLICT,
                    Json(json!({
                        "code": "not_owned",
                        "run_id": run_id,
                        "status": status,
                        "error": format!("run {run_id} is not supervised by this server"),
                    })),
                )
                    .into_response()
            }
        }
        Ok(Err(error)) => api_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "read_failed",
            &format!("{error:#}"),
        ),
        Err(error) => api_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "read_failed",
            &error.to_string(),
        ),
    }
}

fn trigger_active_cancel(state: &AppState, run_id: i64) -> bool {
    let mut slot = state.slot.lock().expect("slot lock poisoned");
    if let SlotState::Active(handle) = &mut *slot
        && handle.run_id == run_id
    {
        handle.request_cancel();
        return true;
    }
    false
}

async fn get_artifact(
    State(state): State<Arc<AppState>>,
    AxumPath(digest): AxumPath<String>,
) -> Response {
    let dir = state.config.state.clone();
    let requested = digest.clone();
    match tokio::task::spawn_blocking(move || {
        cpm::lookup_artifact(&dir, &requested, MAX_HTTP_ARTIFACT_BYTES)
    })
    .await
    {
        Ok(Ok(ArtifactLookup::Found(bytes))) => {
            let mut response = Response::new(Body::from(bytes));
            let headers = response.headers_mut();
            headers.insert(
                CONTENT_TYPE,
                HeaderValue::from_static("application/octet-stream"),
            );
            headers.insert(
                "x-content-type-options",
                HeaderValue::from_static("nosniff"),
            );
            headers.insert(
                CONTENT_DISPOSITION,
                HeaderValue::from_static("attachment"),
            );
            headers.insert(
                CACHE_CONTROL,
                HeaderValue::from_static("private, immutable"),
            );
            if let Ok(etag) = HeaderValue::from_str(&format!("\"{digest}\"")) {
                headers.insert(ETAG, etag);
            }
            response
        }
        Ok(Ok(ArtifactLookup::TooLarge { bytes })) => (
            StatusCode::PAYLOAD_TOO_LARGE,
            Json(json!({
                "code": "artifact_too_large",
                "error": format!("artifact has {bytes} bytes and exceeds the HTTP limit of {MAX_HTTP_ARTIFACT_BYTES} bytes"),
                "bytes": bytes,
                "max_bytes": MAX_HTTP_ARTIFACT_BYTES,
            })),
        )
            .into_response(),
        Ok(Ok(ArtifactLookup::InvalidDigest(message))) => {
            api_error(StatusCode::BAD_REQUEST, "invalid_digest", &message)
        }
        Ok(Ok(ArtifactLookup::NotFound)) => api_error(
            StatusCode::NOT_FOUND,
            "not_found",
            &format!("Grundyoke holds no recorded artifact {digest}"),
        ),
        Ok(Err(error)) => api_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "artifact_error",
            &format!("{error:#}"),
        ),
        Err(error) => api_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "artifact_error",
            &error.to_string(),
        ),
    }
}

#[derive(Deserialize)]
struct ViewListQuery {
    thread: Option<i64>,
    before: Option<i64>,
}

#[derive(Deserialize)]
struct ThreadListQuery {
    label: Option<String>,
    before: Option<i64>,
    limit: Option<u32>,
}

#[derive(Deserialize)]
struct ThreadQuery {
    run_offset: Option<u32>,
    run_limit: Option<u32>,
}

/// Whether a thread exists, read without the writer lock.
async fn thread_known(state: &AppState, thread: i64) -> std::result::Result<bool, Response> {
    if thread <= 0 {
        return Ok(false);
    }
    let dir = state.config.state.clone();
    let args = sact::ThreadInspectArgs {
        thread,
        run_offset: None,
        run_limit: Some(1),
    };
    match tokio::task::spawn_blocking(move || cpm::thread_inspect(&dir, &args)).await {
        Ok(Ok(_)) => Ok(true),
        Ok(Err(error)) if format!("{error:#}").contains(&format!("no thread {thread}")) => {
            Ok(false)
        }
        Ok(Err(error)) => Err(api_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "read_failed",
            &format!("{error:#}"),
        )),
        Err(error) => Err(api_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "read_failed",
            &error.to_string(),
        )),
    }
}

async fn list_threads(
    State(state): State<Arc<AppState>>,
    Query(query): Query<ThreadListQuery>,
) -> Response {
    let args = sact::ThreadListArgs {
        label: query.label,
        before: query.before,
        limit: query.limit,
    };
    let dir = state.config.state.clone();
    read_response(tokio::task::spawn_blocking(move || cpm::thread_list(&dir, &args)).await)
}

async fn get_thread(
    State(state): State<Arc<AppState>>,
    AxumPath(thread): AxumPath<i64>,
    Query(query): Query<ThreadQuery>,
) -> Response {
    match thread_known(&state, thread).await {
        Ok(true) => {}
        Ok(false) => {
            return api_error(
                StatusCode::NOT_FOUND,
                "not_found",
                &format!("no thread {thread}"),
            );
        }
        Err(response) => return response,
    }
    let args = sact::ThreadInspectArgs {
        thread,
        run_offset: query.run_offset,
        run_limit: query.run_limit,
    };
    let dir = state.config.state.clone();
    read_response(tokio::task::spawn_blocking(move || cpm::thread_inspect(&dir, &args)).await)
}

// Operator diagnostics (plan 0032): reads only, behind the same token.
async fn get_diagnostics(
    State(state): State<Arc<AppState>>,
    Query(filter): Query<cpm::DiagnosticsFilter>,
) -> Response {
    let dir = state.config.state.clone();
    read_response(tokio::task::spawn_blocking(move || cpm::diagnostics_report(&dir, &filter)).await)
}

// A POST only because a selection can outgrow a URL; it changes nothing.
async fn review_diagnostics(
    State(state): State<Arc<AppState>>,
    Json(selection): Json<cpm::DiagnosticsSelection>,
) -> Response {
    let dir = state.config.state.clone();
    read_response(
        tokio::task::spawn_blocking(move || {
            cpm::diagnostics_review(&dir, &selection).map(|text| json!({"markdown": text}))
        })
        .await,
    )
}

async fn get_attempt(
    State(state): State<Arc<AppState>>,
    AxumPath(attempt): AxumPath<i64>,
) -> Response {
    let dir = state.config.state.clone();
    read_response(
        tokio::task::spawn_blocking(move || cpm::diagnostics_attempt(&dir, attempt)).await,
    )
}

async fn export_diagnostics(
    State(state): State<Arc<AppState>>,
    Query(filter): Query<cpm::DiagnosticsFilter>,
) -> Response {
    let dir = state.config.state.clone();
    read_response(
        tokio::task::spawn_blocking(move || {
            cpm::diagnostics_export(&dir, &filter).map(|jsonl| json!({"jsonl": jsonl}))
        })
        .await,
    )
}

async fn create_thread(
    State(state): State<Arc<AppState>>,
    Json(mut body): Json<sact::ThreadNewArgs>,
) -> Response {
    if body.model.is_none() {
        body.model = Some(state.config.model.clone());
    }
    let dir = state.config.state.clone();
    change_under_slot(
        state,
        move || cpm::thread_new(&dir, &body),
        StatusCode::CREATED,
    )
    .await
}

async fn add_note(
    State(state): State<Arc<AppState>>,
    AxumPath(thread): AxumPath<i64>,
    Json(body): Json<sact::thread::Note>,
) -> Response {
    match thread_known(&state, thread).await {
        Ok(true) => {}
        Ok(false) => {
            return api_error(
                StatusCode::NOT_FOUND,
                "not_found",
                &format!("no thread {thread}"),
            );
        }
        Err(response) => return response,
    }
    let dir = state.config.state.clone();
    change_under_slot(
        state,
        move || cpm::thread_note(&dir, thread, &body),
        StatusCode::CREATED,
    )
    .await
}

async fn list_imports(State(state): State<Arc<AppState>>) -> Response {
    let dir = state.config.state.clone();
    read_response(tokio::task::spawn_blocking(move || cpm::imports(&dir)).await)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ImportDecision {
    approve: bool,
}

/// The operator's decision on a requested whole-dataset import. The bearer
/// token is the operator's; no tool reaches this.
async fn decide_import(
    State(state): State<Arc<AppState>>,
    AxumPath(request): AxumPath<i64>,
    Json(body): Json<ImportDecision>,
) -> Response {
    let dir = state.config.state.clone();
    change_under_slot(
        state,
        move || cpm::decide_import(&dir, request, body.approve),
        StatusCode::OK,
    )
    .await
}

async fn save_thread_view(
    State(state): State<Arc<AppState>>,
    AxumPath(thread): AxumPath<i64>,
    Json(body): Json<sact::thread::ThreadViewArgs>,
) -> Response {
    match thread_known(&state, thread).await {
        Ok(true) => {}
        Ok(false) => {
            return api_error(
                StatusCode::NOT_FOUND,
                "not_found",
                &format!("no thread {thread}"),
            );
        }
        Err(response) => return response,
    }
    let dir = state.config.state.clone();
    change_under_slot(
        state,
        move || cpm::thread_save_view(&dir, thread, &body),
        StatusCode::CREATED,
    )
    .await
}

async fn change_thread(
    State(state): State<Arc<AppState>>,
    AxumPath(thread): AxumPath<i64>,
    Json(body): Json<sact::ThreadChangeArgs>,
) -> Response {
    match thread_known(&state, thread).await {
        Ok(true) => {}
        Ok(false) => {
            return api_error(
                StatusCode::NOT_FOUND,
                "not_found",
                &format!("no thread {thread}"),
            );
        }
        Err(response) => return response,
    }
    let dir = state.config.state.clone();
    change_under_slot(
        state,
        move || cpm::thread_change(&dir, thread, &body),
        StatusCode::OK,
    )
    .await
}

/// Runs a human thread change while holding the run slot, so no worker
/// starts while CPM briefly takes the writer lock.
async fn change_under_slot(
    state: Arc<AppState>,
    change: impl FnOnce() -> Result<Value> + Send + 'static,
    success: StatusCode,
) -> Response {
    if let Err(response) = claim_slot(&state) {
        return response;
    }
    let _guard = SlotResetGuard::new(Arc::clone(&state));
    match tokio::task::spawn_blocking(change).await {
        Ok(Ok(value)) => (success, Json(value)).into_response(),
        Ok(Err(error)) => {
            let message = format!("{error:#}");
            if message.contains("another Grundyoke process is using this state directory") {
                return (
                    StatusCode::CONFLICT,
                    Json(json!({
                        "code": "busy",
                        "error": message,
                        "active_run_id": Value::Null,
                        "active_state": "external_writer",
                    })),
                )
                    .into_response();
            }
            api_error(StatusCode::BAD_REQUEST, "invalid_request", &message)
        }
        Err(error) => api_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "write_failed",
            &error.to_string(),
        ),
    }
}

fn read_response(result: std::result::Result<Result<Value>, tokio::task::JoinError>) -> Response {
    match result {
        Ok(Ok(value)) => Json(value).into_response(),
        Ok(Err(error)) => api_error(
            StatusCode::BAD_REQUEST,
            "invalid_request",
            &format!("{error:#}"),
        ),
        Err(error) => api_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "read_failed",
            &error.to_string(),
        ),
    }
}

async fn list_views(
    State(state): State<Arc<AppState>>,
    Query(query): Query<ViewListQuery>,
) -> Response {
    if query.thread.is_some_and(|id| id <= 0) {
        return api_error(
            StatusCode::BAD_REQUEST,
            "invalid_request",
            "thread must be positive",
        );
    }
    let mut args = match query.before {
        Some(before) if before <= 0 => {
            return api_error(
                StatusCode::BAD_REQUEST,
                "invalid_request",
                "before must be a positive integer",
            );
        }
        Some(before) => json!({ "before": before }),
        None => json!({}),
    };
    args["thread"] = json!(query.thread);
    let dir = state.config.state.clone();
    match tokio::task::spawn_blocking(move || cpm::observe(&dir, "view_catalog", args)).await {
        Ok(Ok(value)) => Json(value).into_response(),
        Ok(Err(error)) => api_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "read_failed",
            &format!("{error:#}"),
        ),
        Err(error) => api_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "read_failed",
            &error.to_string(),
        ),
    }
}

async fn get_view(
    State(state): State<Arc<AppState>>,
    AxumPath(view_id): AxumPath<i64>,
) -> Response {
    if view_id <= 0 {
        return api_error(
            StatusCode::BAD_REQUEST,
            "invalid_request",
            "view ID must be a positive integer",
        );
    }
    let dir = state.config.state.clone();
    match tokio::task::spawn_blocking(move || -> Result<Option<Value>> {
        let view = match cpm::observe(&dir, "view_catalog", json!({ "view": view_id })) {
            Ok(view) => view,
            Err(error) if format!("{error:#}").contains("no saved view") => return Ok(None),
            Err(error) => return Err(error),
        };
        let result_id = view["result_id"]
            .as_i64()
            .context("saved view is missing result_id")?;
        let rows = view["rows"]
            .as_u64()
            .context("saved view is missing row count")?;
        // A table can be longer than one reply holds; follow next_offset.
        let mut read: Vec<Value> = Vec::new();
        let page = loop {
            let mut page = cpm::observe(
                &dir,
                "result_page",
                json!({ "result": result_id, "offset": read.len(), "limit": rows - read.len() as u64 }),
            )?;
            ensure!(
                page["digest"] == view["digest"],
                "the result digest differs from the saved view"
            );
            let more = page["rows"].as_array().cloned().unwrap_or_default();
            let got = more.len();
            read.extend(more);
            if got == 0 || read.len() as u64 >= rows || page["next_offset"].is_null() {
                page["offset"] = json!(0);
                page["rows"] = Value::Array(std::mem::take(&mut read));
                break page;
            }
        };
        Ok(Some(json!({ "view": view, "page": page })))
    })
    .await
    {
        Ok(Ok(Some(value))) => Json(value).into_response(),
        Ok(Ok(None)) => api_error(
            StatusCode::NOT_FOUND,
            "not_found",
            &format!("no saved view {view_id}"),
        ),
        Ok(Err(error)) => api_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "read_failed",
            &format!("{error:#}"),
        ),
        Err(error) => api_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "read_failed",
            &error.to_string(),
        ),
    }
}

/// Stops admitting new runs and lets the worker finish until `shutdown_drain`
/// or a second signal requests cancellation. Keeps HTTP available until CPM
/// settles the run, then releases Axum's graceful shutdown trigger.
async fn coordinate_shutdown(state: Arc<AppState>, shutdown_tx: watch::Sender<bool>) {
    let mut signals = match crate::StopSignals::listen() {
        Ok(signals) => signals,
        Err(error) => {
            eprintln!("Grundyoke server could not install signal handlers: {error:#}");
            std::future::pending::<()>().await;
            return;
        }
    };
    let signal = signals.recv().await;
    state.draining.store(true, Ordering::SeqCst);
    eprintln!("Grundyoke server received {signal}; draining active work before shutdown");

    let drain_deadline = tokio::time::sleep(state.config.shutdown_drain);
    tokio::pin!(drain_deadline);
    let mut cancel_due = false;

    loop {
        let changed = state.slot_changed.notified();
        {
            let mut slot = state.slot.lock().expect("slot lock poisoned");
            match &mut *slot {
                SlotState::Idle => break,
                SlotState::Active(handle) if cancel_due => handle.request_cancel(),
                _ => {}
            }
        }

        tokio::select! {
            _ = changed => {}
            _ = &mut drain_deadline, if !cancel_due => {
                eprintln!("Grundyoke server drain timeout reached; requesting cancellation and waiting for settlement");
                cancel_due = true;
            }
            second = signals.recv(), if !cancel_due => {
                eprintln!("Grundyoke server received second signal ({second}); requesting cancellation and waiting for settlement");
                cancel_due = true;
            }
        }
    }

    let _ = shutdown_tx.send(true);
}

fn load_or_create_token(path: &Path) -> Result<String> {
    if path.exists() {
        check_token_permissions(path)?;
        let raw = fs::read_to_string(path)
            .with_context(|| format!("read auth token file {}", path.display()))?;
        let token = raw.trim_end_matches(['\r', '\n']);
        validate_token(token)?;
        return Ok(token.to_owned());
    }
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }
    let mut bytes = [0u8; 32];
    rand::rng().fill_bytes(&mut bytes);
    let mut token = String::with_capacity(64);
    for byte in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut token, "{byte:02x}");
    }
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options
        .open(path)
        .with_context(|| format!("create auth token file {}", path.display()))?;
    use std::io::Write as _;
    writeln!(file, "{token}")?;
    file.sync_all()?;
    Ok(token)
}

#[cfg(unix)]
fn check_token_permissions(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let mode = fs::metadata(path)
        .with_context(|| format!("stat auth token file {}", path.display()))?
        .permissions()
        .mode();
    ensure!(
        mode & 0o077 == 0,
        "auth token file {} is readable by group or others (mode {:04o}); run `chmod 600 {}`",
        path.display(),
        mode & 0o777,
        path.display()
    );
    Ok(())
}

#[cfg(not(unix))]
fn check_token_permissions(_path: &Path) -> Result<()> {
    Ok(())
}

fn validate_token(token: &str) -> Result<()> {
    ensure!(
        (32..=1024).contains(&token.len())
            && token.bytes().all(|byte| (0x21..=0x7e).contains(&byte)),
        "auth token must be 32 to 1024 printable non-whitespace ASCII characters"
    );
    Ok(())
}

fn validate_objective(raw: &str) -> std::result::Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("objective must not be empty".to_owned());
    }
    if trimmed.chars().count() > MAX_OBJECTIVE_CHARS {
        return Err(format!(
            "objective exceeds maximum length of {MAX_OBJECTIVE_CHARS} characters"
        ));
    }
    Ok(trimmed.to_owned())
}

fn validate_model(raw: &str) -> Result<()> {
    let trimmed = raw.trim();
    ensure!(
        !trimmed.is_empty() && trimmed.len() <= MAX_MODEL_CHARS,
        "model name must be 1 to {MAX_MODEL_CHARS} characters"
    );
    ensure!(
        !trimmed.starts_with('-'),
        "model name must not start with '-'"
    );
    ensure!(
        trimmed.bytes().all(|byte| (0x21..=0x7e).contains(&byte)),
        "model name must contain printable non-whitespace ASCII characters"
    );
    Ok(())
}

fn parse_typed<T: serde::de::DeserializeOwned>(value: &str) -> Result<T> {
    Ok(serde_json::from_value(json!(value))?)
}

fn api_error(status: StatusCode, code: &str, message: &str) -> Response {
    (status, Json(json!({ "code": code, "error": message }))).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[tokio::test]
    async fn stubborn_cancel_keeps_slot_occupied_until_sigkill_and_recovery() -> Result<()> {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir()?;
        let state_dir = dir.path().to_path_buf();
        cpm::recover(&state_dir)?;

        // Fake worker that creates a real SQLite run, prints `Grundyoke run N`,
        // creates a `.tmp` partial artifact, and traps SIGTERM to force SIGKILL
        // escalation.
        let worker = state_dir.join("stubborn-worker.sh");
        fs::write(
            &worker,
            format!(
                r#"#!/bin/sh
trap '' TERM
mkdir -p "{state}/artifacts/.incoming"
printf 'partial' > "{state}/artifacts/.incoming/.tmp-stubborn"
python3 -c '
import sqlite3, sys
conn = sqlite3.connect(sys.argv[1])
cur = conn.execute("INSERT INTO runs(actor, objective, full_granted) VALUES(\"wallace\", \"stubborn\", 0)")
run_id = cur.lastrowid
conn.execute("INSERT INTO attempts(run_id, capability, version, arguments, effect, status) VALUES(?, \"fec_download\", \"0.1.0\", \"{{}}\", \"retain_source\", \"running\")", (run_id,))
conn.commit()
print(f"Grundyoke run {{run_id}}", file=sys.stderr, flush=True)
' "{state}/grundyoke.sqlite3"
sleep 60
"#,
                state = state_dir.display()
            ),
        )?;
        fs::set_permissions(&worker, fs::Permissions::from_mode(0o755))?;

        let token = "t".repeat(64);
        let server_lock = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .open(state_dir.join("server.lock"))?;
        server_lock.try_lock()?;
        let (_shutdown_tx, shutdown_rx) = watch::channel(false);
        let app_state = Arc::new(AppState {
            config: ServeConfig {
                state: state_dir.clone(),
                max_download_mib: 64,
                allow_full_import: false,
                execution_slots: 2,
                compiled_cache_mib: 16,
                max_input_kib: 1024,
                bind: "127.0.0.1:0".parse()?,
                model: "test-model".to_owned(),
                token_file: None,
                cancel_grace: Duration::from_millis(600),
                shutdown_drain: Duration::from_secs(5),
                inhibit_sleep: false,
                worker_exe: worker,
            },
            token: token.clone(),
            _server_lock: server_lock,
            slot: Mutex::new(SlotState::Idle),
            draining: AtomicBool::new(false),
            slot_changed: Notify::new(),
            shutdown_rx,
            last_activity: Mutex::new(Instant::now()),
        });

        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let addr = listener.local_addr()?;
        let router = build_router(Arc::clone(&app_state));
        let server_task = tokio::spawn(async move {
            let _ = axum::serve(listener, router).await;
        });

        let client = reqwest::Client::builder().no_proxy().build()?;
        let base = format!("http://{addr}");

        // idle_seconds: /health polls do not count as activity; other
        // authenticated requests do (decision 0025).
        *app_state.last_activity.lock().unwrap() = Instant::now() - Duration::from_secs(120);
        let idle = |health: &Value| health["idle_seconds"].as_u64().unwrap();
        let health: Value = client
            .get(format!("{base}/health"))
            .bearer_auth(&token)
            .send()
            .await?
            .json()
            .await?;
        assert!(idle(&health) >= 120, "{health}");
        let health: Value = client
            .get(format!("{base}/health"))
            .bearer_auth(&token)
            .send()
            .await?
            .json()
            .await?;
        assert!(
            idle(&health) >= 120,
            "a /health poll reset the idle time: {health}"
        );
        client
            .get(format!("{base}/runs"))
            .bearer_auth(&token)
            .send()
            .await?;
        let health: Value = client
            .get(format!("{base}/health"))
            .bearer_auth(&token)
            .send()
            .await?
            .json()
            .await?;
        assert!(idle(&health) < 5, "{health}");

        // Submit run 1.
        let resp: Value = client
            .post(format!("{base}/runs"))
            .bearer_auth(&token)
            .json(&json!({"objective": "stubborn run"}))
            .send()
            .await?
            .json()
            .await?;
        let run_id = resp["run_id"].as_i64().unwrap();

        // Request cancellation; worker ignores SIGTERM for 600ms grace period.
        let cancel_resp = client
            .post(format!("{base}/runs/{run_id}/cancel"))
            .bearer_auth(&token)
            .send()
            .await?;
        assert_eq!(cancel_resp.status(), 202);

        // Immediately submitting a second run while cancelling MUST receive 409 busy.
        let busy_resp = client
            .post(format!("{base}/runs"))
            .bearer_auth(&token)
            .json(&json!({"objective": "too early"}))
            .send()
            .await?;
        assert_eq!(busy_resp.status(), 409);
        let busy_body: Value = busy_resp.json().await?;
        assert_eq!(busy_body["code"], "busy");
        assert_eq!(busy_body["active_state"], "cancelling");

        // Wait for grace period escalation + SIGKILL + cpm::recover settlement.
        tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                let changed = app_state.slot_changed.notified();
                if matches!(*app_state.slot.lock().unwrap(), SlotState::Idle) {
                    break;
                }
                changed.await;
            }
        })
        .await
        .expect("slot did not settle after SIGKILL escalation");

        // Run and unfinished attempt were recovered as `interrupted`, and `.tmp` file removed.
        let report: Value = client
            .get(format!("{base}/runs/{run_id}"))
            .bearer_auth(&token)
            .send()
            .await?
            .json()
            .await?;
        assert_eq!(report["run"]["status"], "interrupted");
        assert_eq!(report["attempts"][0]["status"], "interrupted");
        assert!(!state_dir.join("artifacts/.incoming/.tmp-stubborn").exists());

        server_task.abort();
        Ok(())
    }
}
