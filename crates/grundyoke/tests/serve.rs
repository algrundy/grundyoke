use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use axum::extract::State;
use axum::http::Uri;
use axum::routing::post;
use axum::{Json, Router};
use reqwest::Client;
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::net::TcpListener;
use tokio::process::{Child, Command};
use tokio::sync::watch;

fn grundyoke_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_grundyoke"))
}

/// The server binds port 0 itself and prints the address it owns. Choosing a
/// port here and handing it over would let another parallel test take it first.
const ANY_LOOPBACK_PORT: &str = "127.0.0.1:0";

/// The base URL in the server's ready line.
fn listening_url(line: &str) -> Option<String> {
    let rest = line.split_once("Grundyoke server listening on ")?.1;
    Some(rest.split_whitespace().next()?.to_owned())
}

struct MockLlm {
    base_url: String,
    turn: Arc<AtomicUsize>,
    turn2_arrived_rx: watch::Receiver<usize>,
    turn2_release_tx: watch::Sender<usize>,
    hold_turn2: Arc<std::sync::atomic::AtomicBool>,
    _task: tokio::task::JoinHandle<()>,
}

impl MockLlm {
    async fn start(hold_turn2: bool) -> Self {
        let turn = Arc::new(AtomicUsize::new(0));
        let (turn2_arrived_tx, turn2_arrived_rx) = watch::channel(0usize);
        let (turn2_release_tx, turn2_release_rx) = watch::channel(0usize);
        let hold_turn2 = Arc::new(std::sync::atomic::AtomicBool::new(hold_turn2));

        #[derive(Clone)]
        struct LlmState {
            turn: Arc<AtomicUsize>,
            turn2_arrived_tx: watch::Sender<usize>,
            turn2_release_rx: watch::Receiver<usize>,
            hold_turn2: Arc<std::sync::atomic::AtomicBool>,
        }

        let state = LlmState {
            turn: Arc::clone(&turn),
            turn2_arrived_tx,
            turn2_release_rx,
            hold_turn2: Arc::clone(&hold_turn2),
        };

        let handler = |State(state): State<LlmState>, Json(req): Json<Value>| async move {
            let input = req["input"].as_array().cloned().unwrap_or_default();
            let has_tool_result = input
                .iter()
                .any(|m| m["type"].as_str() == Some("function_call_output"));
            let model = req["model"].as_str().unwrap_or("test-model").to_owned();
            if !has_tool_result {
                state.turn.fetch_add(1, Ordering::SeqCst);
                return Json(json!({
                    "id": "resp_turn1",
                    "object": "response",
                    "created_at": 1700000000,
                    "status": "completed",
                    "model": model,
                    "output": [{
                        "type": "function_call",
                        "id": "fc_1",
                        "call_id": "call_1",
                        "name": "dataset_catalog",
                        "arguments": "{}",
                        "status": "completed"
                    }],
                    "usage": {"input_tokens": 10, "output_tokens": 5, "total_tokens": 15}
                }));
            }

            // Second turn: tool call has already been committed by CPM!
            state.turn.fetch_add(1, Ordering::SeqCst);
            if state.hold_turn2.load(Ordering::SeqCst) {
                let mut rx = state.turn2_release_rx.clone();
                let before = *rx.borrow_and_update();
                state.turn2_arrived_tx.send_modify(|n| *n += 1);
                let _ = rx.wait_for(|v| *v > before).await;
            }
            Json(json!({
                "id": "resp_turn2",
                "object": "response",
                "created_at": 1700000001,
                "status": "completed",
                "model": model,
                "output": [{
                    "type": "message",
                    "id": "msg_1",
                    "status": "completed",
                    "role": "assistant",
                    "content": [{
                        "type": "output_text",
                        "text": "Verified catalog via dataset_catalog tool.",
                        "annotations": []
                    }]
                }],
                "usage": {"input_tokens": 20, "output_tokens": 10, "total_tokens": 30}
            }))
        };

        let fallback = |uri: Uri| async move {
            eprintln!("MOCK LLM unexpected route: {uri}");
            axum::http::StatusCode::NOT_FOUND
        };

        let app = Router::new()
            .route("/v1/chat/completions", post(handler))
            .route("/v1/responses", post(handler))
            .fallback(fallback)
            .with_state(state);
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let task = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        Self {
            base_url: format!("http://{addr}/v1"),
            turn,
            turn2_arrived_rx,
            turn2_release_tx,
            hold_turn2,
            _task: task,
        }
    }

    async fn wait_for_turn2(&mut self, expected_count: usize) {
        tokio::time::timeout(
            Duration::from_secs(15),
            self.turn2_arrived_rx.wait_for(|v| *v >= expected_count),
        )
        .await
        .expect("turn 2 did not arrive")
        .unwrap();
    }

    fn set_hold_turn2(&self, hold: bool) {
        self.hold_turn2.store(hold, Ordering::SeqCst);
    }

    fn release_turn2(&self) {
        self.turn2_release_tx.send_modify(|n| *n += 1);
    }
}

struct TestServer {
    child: Child,
    base_url: String,
    token: String,
    token_path: PathBuf,
}

impl TestServer {
    async fn start(state: &Path, llm_url: &str, extra_args: &[&str]) -> Self {
        Self::spawn(state, llm_url, extra_args, false).await
    }

    /// Starts the server as the leader of a new process group, standing in
    /// for the foreground job of an interactive terminal: a terminal's Ctrl+C
    /// delivers SIGINT to every process in that group.
    #[cfg(unix)]
    async fn start_as_foreground_job(state: &Path, llm_url: &str, extra_args: &[&str]) -> Self {
        Self::spawn(state, llm_url, extra_args, true).await
    }

    async fn spawn(state: &Path, llm_url: &str, extra_args: &[&str], own_group: bool) -> Self {
        let token_path = state.join("serve.token");
        let mut cmd = Command::new(grundyoke_bin());
        cmd.arg("--state")
            .arg(state)
            .arg("serve")
            .arg("--bind")
            .arg(ANY_LOOPBACK_PORT)
            .arg("--model")
            .arg("test-model")
            .args(extra_args)
            .env("OPENAI_BASE_URL", llm_url)
            .env("OPENAI_API_KEY", "test-key")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            // A failed assertion must not leave the server running.
            .kill_on_drop(true);
        #[cfg(unix)]
        if own_group {
            cmd.process_group(0);
        }
        #[cfg(not(unix))]
        let _ = own_group;

        let mut child = cmd.spawn().expect("spawn grundyoke serve");
        let stderr = child.stderr.take().expect("stderr");
        let mut reader = BufReader::new(stderr);
        let mut line = String::new();
        // Keep what the server wrote before it was ready, so a failed start
        // reports the server's own error instead of only that it exited.
        let mut startup_stderr = String::new();
        let started = tokio::time::timeout(Duration::from_secs(15), async {
            loop {
                line.clear();
                let n = reader.read_line(&mut line).await.expect("read stderr");
                assert!(
                    n > 0,
                    "grundyoke serve exited prematurely; its stderr was:\n{startup_stderr}"
                );
                if let Some(url) = listening_url(&line) {
                    break url;
                }
                startup_stderr.push_str(&line);
            }
        })
        .await;
        let base_url = started.unwrap_or_else(|_| {
            panic!("timed out waiting for server startup; its stderr was:\n{startup_stderr}")
        });

        tokio::spawn(async move {
            let mut sink = String::new();
            while reader.read_line(&mut sink).await.unwrap_or(0) > 0 {
                sink.clear();
            }
        });

        let token = fs::read_to_string(&token_path)
            .expect("read auto-generated token file")
            .trim()
            .to_owned();
        Self {
            child,
            base_url,
            token,
            token_path,
        }
    }

    async fn stop_gracefully(mut self) -> std::process::ExitStatus {
        #[cfg(unix)]
        if let Some(pid) = self.child.id() {
            let _ = Command::new("kill")
                .args(["-TERM", &pid.to_string()])
                .status()
                .await;
        }
        tokio::time::timeout(Duration::from_secs(15), self.child.wait())
            .await
            .expect("server graceful stop timeout")
            .expect("wait server")
    }

    async fn kill_abruptly(mut self) {
        let _ = self.child.kill().await;
        let _ = self.child.wait().await;
    }
}

#[derive(Debug)]
struct SseFrame {
    event: String,
    data: Value,
}

async fn read_sse_frame(response: &mut reqwest::Response, buf: &mut String) -> Option<SseFrame> {
    loop {
        if let Some(pos) = buf.find("\n\n") {
            let raw = buf[..pos].to_owned();
            buf.drain(..pos + 2);
            let mut event = String::new();
            let mut data_lines = Vec::new();
            for line in raw.lines() {
                if let Some(rest) = line.strip_prefix("event:") {
                    event = rest.trim().to_owned();
                } else if let Some(rest) = line.strip_prefix("data:") {
                    data_lines.push(rest.trim_start().to_owned());
                }
            }
            if data_lines.is_empty() {
                continue;
            }
            let data: Value =
                serde_json::from_str(&data_lines.join("\n")).expect("parse SSE JSON payload");
            return Some(SseFrame { event, data });
        }
        match response.chunk().await.expect("read SSE chunk") {
            Some(chunk) => buf.push_str(&String::from_utf8_lossy(&chunk)),
            None => return None,
        }
    }
}

#[tokio::test]
async fn lifecycle_auth_busy_multi_observer_disconnect_and_reconnect() {
    let dir = tempfile::tempdir().unwrap();
    let mut llm = MockLlm::start(true).await;
    let server = TestServer::start(dir.path(), &llm.base_url, &[]).await;
    let client = Client::builder().no_proxy().build().unwrap();

    // Token file was created with 0600 permissions on Unix.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(&server.token_path)
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600, "token file must be mode 0600");
    }

    // Missing and invalid auth are rejected on every endpoint.
    let unauth = client
        .get(format!("{}/health", server.base_url))
        .send()
        .await
        .unwrap();
    assert_eq!(unauth.status(), 401);
    let bad_auth = client
        .get(format!("{}/health", server.base_url))
        .bearer_auth("wrong-token-value-12345678901234567890")
        .send()
        .await
        .unwrap();
    assert_eq!(bad_auth.status(), 401);

    let health: Value = client
        .get(format!("{}/health", server.base_url))
        .bearer_auth(&server.token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(health["status"], "ok");
    assert_eq!(health["busy"], false);

    // Submit a run; server waits until CPM records it and returns run_id.
    let created = client
        .post(format!("{}/runs", server.base_url))
        .bearer_auth(&server.token)
        .json(&json!({"objective": "Check the catalog"}))
        .send()
        .await
        .unwrap();
    assert_eq!(created.status(), 201);
    let created_body: Value = created.json().await.unwrap();
    let run_id = created_body["run_id"].as_i64().unwrap();
    assert_eq!(run_id, 1);

    // Wait until turn 2 arrives (meaning attempt 1 `dataset_catalog` is already committed).
    llm.wait_for_turn2(1).await;

    // Second submission while active receives 409 busy.
    let busy = client
        .post(format!("{}/runs", server.base_url))
        .bearer_auth(&server.token)
        .json(&json!({"objective": "Second overlapping question"}))
        .send()
        .await
        .unwrap();
    assert_eq!(busy.status(), 409);
    let busy_body: Value = busy.json().await.unwrap();
    assert_eq!(busy_body["code"], "busy");
    assert_eq!(busy_body["active_run_id"], run_id);

    // Observer A connects to SSE, gets persisted snapshot, then disconnects mid-run.
    let mut obs_a = client
        .get(format!("{}/runs/{run_id}/events", server.base_url))
        .bearer_auth(&server.token)
        .send()
        .await
        .unwrap();
    assert_eq!(obs_a.status(), 200);
    let mut buf_a = String::new();
    let snap_a = tokio::time::timeout(
        Duration::from_secs(5),
        read_sse_frame(&mut obs_a, &mut buf_a),
    )
    .await
    .unwrap()
    .expect("initial snapshot for observer A");
    assert_eq!(snap_a.event, "snapshot");
    assert_eq!(snap_a.data["status"], "running");
    assert_eq!(snap_a.data["attempt_count"], 1);
    drop(obs_a); // Disconnect client A mid-run!

    // Observer B connects and sees the same active run still running.
    let mut obs_b = client
        .get(format!("{}/runs/{run_id}/events", server.base_url))
        .bearer_auth(&server.token)
        .send()
        .await
        .unwrap();
    let mut buf_b = String::new();
    let snap_b = tokio::time::timeout(
        Duration::from_secs(5),
        read_sse_frame(&mut obs_b, &mut buf_b),
    )
    .await
    .unwrap()
    .expect("initial snapshot for observer B");
    assert_eq!(snap_b.event, "snapshot");
    assert_eq!(snap_b.data["status"], "running");

    // Release turn 2 so Wallace finishes on the server.
    llm.release_turn2();

    // Observer B receives the terminal event with the full answer and receipt.
    let terminal_b = tokio::time::timeout(Duration::from_secs(15), async {
        loop {
            let frame = read_sse_frame(&mut obs_b, &mut buf_b)
                .await
                .expect("stream ended before terminal");
            if frame.event == "terminal" {
                return frame;
            }
        }
    })
    .await
    .expect("timed out waiting for terminal SSE");
    assert_eq!(terminal_b.data["status"], "completed");
    let answer_json: Value =
        serde_json::from_str(terminal_b.data["report"]["run"]["result"].as_str().unwrap()).unwrap();
    assert_eq!(
        answer_json["answer"],
        "Verified catalog via dataset_catalog tool."
    );
    assert_eq!(
        terminal_b.data["report"]["attempts"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        terminal_b.data["report"]["attempts"][0]["capability"],
        "dataset_catalog"
    );

    // Observer A reconnects AFTER completion and immediately receives snapshot + terminal.
    let mut obs_a2 = client
        .get(format!("{}/runs/{run_id}/events", server.base_url))
        .bearer_auth(&server.token)
        .send()
        .await
        .unwrap();
    let mut buf_a2 = String::new();
    let snap_a2 = read_sse_frame(&mut obs_a2, &mut buf_a2).await.unwrap();
    let term_a2 = read_sse_frame(&mut obs_a2, &mut buf_a2).await.unwrap();
    assert_eq!(snap_a2.event, "snapshot");
    assert_eq!(snap_a2.data["status"], "completed");
    assert_eq!(term_a2.event, "terminal");
    assert_eq!(term_a2.data["status"], "completed");

    // GET /runs lists run 1 as completed; GET /runs/1 returns full persisted receipt.
    let list: Value = client
        .get(format!("{}/runs", server.base_url))
        .bearer_auth(&server.token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(list["runs"][0]["run_id"], run_id);
    assert_eq!(list["runs"][0]["status"], "completed");

    let status = server.stop_gracefully().await;
    assert!(status.success(), "expected clean exit, got {status}");
    assert!(llm.turn.load(Ordering::SeqCst) >= 2);
}

#[tokio::test]
async fn explicit_cancellation_settles_and_admits_next_run() {
    let dir = tempfile::tempdir().unwrap();
    let mut llm = MockLlm::start(true).await;
    let server = TestServer::start(dir.path(), &llm.base_url, &[]).await;
    let client = Client::builder().no_proxy().build().unwrap();

    // Run 1: pauses at turn 2 after committing attempt 1 (`dataset_catalog`).
    let created: Value = client
        .post(format!("{}/runs", server.base_url))
        .bearer_auth(&server.token)
        .json(&json!({"objective": "Run to cancel"}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let run1 = created["run_id"].as_i64().unwrap();

    llm.wait_for_turn2(1).await;

    let mut obs = client
        .get(format!("{}/runs/{run1}/events", server.base_url))
        .bearer_auth(&server.token)
        .send()
        .await
        .unwrap();
    let mut buf = String::new();
    let snap = read_sse_frame(&mut obs, &mut buf).await.unwrap();
    assert_eq!(snap.event, "snapshot");

    // Explicitly cancel run 1.
    let cancel_resp = client
        .post(format!("{}/runs/{run1}/cancel", server.base_url))
        .bearer_auth(&server.token)
        .send()
        .await
        .unwrap();
    assert_eq!(cancel_resp.status(), 202);

    // Wait for settled terminal event on SSE.
    let terminal = tokio::time::timeout(Duration::from_secs(15), async {
        loop {
            let frame = read_sse_frame(&mut obs, &mut buf)
                .await
                .expect("stream ended before terminal");
            if frame.event == "terminal" {
                return frame;
            }
        }
    })
    .await
    .expect("timed out waiting for cancelled terminal event");
    assert_eq!(terminal.data["status"], "cancelled");
    assert!(
        terminal.data["report"]["run"]["result"]
            .as_str()
            .unwrap()
            .contains("cancelled by the operator")
    );
    // Earlier committed attempt is preserved!
    assert_eq!(
        terminal.data["report"]["attempts"][0]["status"],
        "completed"
    );

    // Cancelling an already-ended run returns 409 already_ended.
    let cancel_again = client
        .post(format!("{}/runs/{run1}/cancel", server.base_url))
        .bearer_auth(&server.token)
        .send()
        .await
        .unwrap();
    assert_eq!(cancel_again.status(), 409);

    // Immediately admit run 2 after settlement (no hold on turn 2).
    llm.set_hold_turn2(false);
    let created2 = client
        .post(format!("{}/runs", server.base_url))
        .bearer_auth(&server.token)
        .json(&json!({"objective": "Next run after cancel"}))
        .send()
        .await
        .unwrap();
    assert_eq!(created2.status(), 201);
    let run2 = created2.json::<Value>().await.unwrap()["run_id"]
        .as_i64()
        .unwrap();
    assert!(run2 > run1);

    let mut obs2 = client
        .get(format!("{}/runs/{run2}/events", server.base_url))
        .bearer_auth(&server.token)
        .send()
        .await
        .unwrap();
    let mut buf2 = String::new();
    let term2 = tokio::time::timeout(Duration::from_secs(15), async {
        loop {
            let frame = read_sse_frame(&mut obs2, &mut buf2).await.unwrap();
            if frame.event == "terminal" {
                return frame;
            }
        }
    })
    .await
    .expect("run 2 did not complete");
    assert_eq!(term2.data["status"], "completed");

    let status = server.stop_gracefully().await;
    assert!(status.success());
}

#[tokio::test]
async fn planned_shutdown_drains_active_run() {
    let dir = tempfile::tempdir().unwrap();
    let mut llm = MockLlm::start(true).await;
    let mut server = TestServer::start(dir.path(), &llm.base_url, &[]).await;
    let client = Client::builder().no_proxy().build().unwrap();

    let created: Value = client
        .post(format!("{}/runs", server.base_url))
        .bearer_auth(&server.token)
        .json(&json!({"objective": "Drain me cleanly"}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let run_id = created["run_id"].as_i64().unwrap();

    llm.wait_for_turn2(1).await;

    // Send SIGTERM to `grundyoke serve` while run is active.
    #[cfg(unix)]
    {
        let pid = server.child.id().unwrap();
        let _ = Command::new("kill")
            .args(["-TERM", &pid.to_string()])
            .status()
            .await;
    }

    // Wait briefly for draining flag to take effect.
    let mut saw_draining = false;
    for _ in 0..20 {
        if let Ok(resp) = client
            .get(format!("{}/health", server.base_url))
            .bearer_auth(&server.token)
            .send()
            .await
            && let Ok(body) = resp.json::<Value>().await
            && body["draining"] == Value::Bool(true)
        {
            saw_draining = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(saw_draining, "expected server to enter draining state");

    // New run submissions are refused with 503 while draining.
    let refused = client
        .post(format!("{}/runs", server.base_url))
        .bearer_auth(&server.token)
        .json(&json!({"objective": "Should not be admitted during drain"}))
        .send()
        .await
        .unwrap();
    assert_eq!(refused.status(), 503);

    // Server must still be alive waiting for the active run.
    assert!(server.child.try_wait().unwrap().is_none());

    // Let the active run finish; server should drain cleanly and exit 0.
    llm.release_turn2();
    let status = tokio::time::timeout(Duration::from_secs(15), server.child.wait())
        .await
        .expect("server did not exit after draining")
        .unwrap();
    assert!(
        status.success(),
        "expected exit 0 after drain, got {status}"
    );

    // Verify the drained run committed `completed` in CPM.
    let inspect = Command::new(grundyoke_bin())
        .arg("--state")
        .arg(dir.path())
        .arg("inspect")
        .arg(run_id.to_string())
        .output()
        .await
        .unwrap();
    assert!(inspect.status.success());
    let report: Value = serde_json::from_slice(&inspect.stdout).unwrap();
    assert_eq!(report["run"]["status"], "completed");
}

/// Reads a run's committed status through the read-only CLI observer path.
async fn inspect_status(state: &Path, run_id: i64) -> String {
    let inspect = Command::new(grundyoke_bin())
        .arg("--state")
        .arg(state)
        .arg("inspect")
        .arg(run_id.to_string())
        .output()
        .await
        .unwrap();
    assert!(
        inspect.status.success(),
        "inspect failed: {}",
        String::from_utf8_lossy(&inspect.stderr)
    );
    let report: Value = serde_json::from_slice(&inspect.stdout).unwrap();
    report["run"]["status"].as_str().unwrap().to_owned()
}

async fn health(client: &Client, server: &TestServer) -> Value {
    client
        .get(format!("{}/health", server.base_url))
        .bearer_auth(&server.token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap()
}

/// Ctrl+C in the terminal running `grundyoke serve` sends SIGINT to the whole
/// foreground process group. It must start a drain of the server only: the
/// supervised worker keeps running, finishes, and CPM records `completed`.
#[cfg(unix)]
#[tokio::test]
async fn foreground_interrupt_drains_without_cancelling_the_worker() {
    let dir = tempfile::tempdir().unwrap();
    let mut llm = MockLlm::start(true).await;
    let mut server = TestServer::start_as_foreground_job(dir.path(), &llm.base_url, &[]).await;
    let client = Client::builder().no_proxy().build().unwrap();

    let created: Value = client
        .post(format!("{}/runs", server.base_url))
        .bearer_auth(&server.token)
        .json(&json!({"objective": "Survive the terminal's Ctrl+C"}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let run_id = created["run_id"].as_i64().unwrap();
    llm.wait_for_turn2(1).await;

    // Ctrl+C: SIGINT to every member of the server's process group.
    let pgid = server.child.id().unwrap();
    let sent = Command::new("kill")
        .args(["-INT", "--", &format!("-{pgid}")])
        .status()
        .await
        .unwrap();
    assert!(sent.success(), "kill -INT to the process group failed");

    let mut saw_draining = false;
    for _ in 0..40 {
        if health(&client, &server).await["draining"] == Value::Bool(true) {
            saw_draining = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(saw_draining, "expected SIGINT to start a drain");

    // Give a worker that did receive SIGINT time to record `cancelled`.
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(inspect_status(dir.path(), run_id).await, "running");

    // Let the mock model finish; the drained server then exits 0.
    llm.release_turn2();
    let status = tokio::time::timeout(Duration::from_secs(15), server.child.wait())
        .await
        .expect("server did not exit after draining")
        .unwrap();
    assert!(
        status.success(),
        "expected exit 0 after drain, got {status}"
    );
    assert_eq!(inspect_status(dir.path(), run_id).await, "completed");
}

/// If CPM cannot record a cancelled run's terminal status (another SQLite
/// connection holds the write lock), the server keeps the slot busy, surfaces
/// the recovery error, and retries until the record settles.
#[tokio::test]
async fn blocked_cancellation_settlement_keeps_admission_busy_until_recorded() {
    let dir = tempfile::tempdir().unwrap();
    let mut llm = MockLlm::start(true).await;
    let server =
        TestServer::start(dir.path(), &llm.base_url, &["--cancel-grace-seconds", "1"]).await;
    let client = Client::builder().no_proxy().build().unwrap();

    let created: Value = client
        .post(format!("{}/runs", server.base_url))
        .bearer_auth(&server.token)
        .json(&json!({"objective": "Cancel me while SQLite is locked"}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let run_id = created["run_id"].as_i64().unwrap();
    llm.wait_for_turn2(1).await;

    // Hold a SQLite write transaction so neither the worker's `cpm::cancel`
    // nor the server's `cpm::recover` can commit.
    let blocker = rusqlite::Connection::open(dir.path().join("grundyoke.sqlite3")).unwrap();
    blocker.execute_batch("BEGIN IMMEDIATE").unwrap();

    let cancel = client
        .post(format!("{}/runs/{run_id}/cancel", server.base_url))
        .bearer_auth(&server.token)
        .send()
        .await
        .unwrap();
    assert_eq!(cancel.status(), 202);

    // The worker is killed after the 1 s grace; recovery then fails after
    // SQLite's 5 s busy timeout and the server reports it.
    let mut blocked = Value::Null;
    for _ in 0..200 {
        let body = health(&client, &server).await;
        if body["recovery_error"].is_string() {
            blocked = body;
            break;
        }
        assert_eq!(
            body["busy"], true,
            "slot released before settlement: {body}"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(
        blocked["recovery_error"].is_string(),
        "no recovery error surfaced"
    );
    assert_eq!(blocked["busy"], true);
    assert_eq!(blocked["active_run_id"], run_id);
    assert_eq!(inspect_status(dir.path(), run_id).await, "running");

    // A second submission is refused while recovery is blocked.
    let busy = client
        .post(format!("{}/runs", server.base_url))
        .bearer_auth(&server.token)
        .json(&json!({"objective": "Wait for settlement"}))
        .send()
        .await
        .unwrap();
    assert_eq!(busy.status(), 409);
    let busy: Value = busy.json().await.unwrap();
    assert_eq!(busy["code"], "busy");
    assert_eq!(busy["active_run_id"], run_id);
    assert!(busy["recovery_error"].is_string());

    // Clear the lock; the next retry settles the run as `interrupted`.
    blocker.execute_batch("ROLLBACK").unwrap();
    drop(blocker);
    let mut idle = false;
    for _ in 0..200 {
        if health(&client, &server).await["busy"] == false {
            idle = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(idle, "slot never released after the lock cleared");
    assert_eq!(inspect_status(dir.path(), run_id).await, "interrupted");

    // The next submission is admitted and completes.
    llm.set_hold_turn2(false);
    let next = client
        .post(format!("{}/runs", server.base_url))
        .bearer_auth(&server.token)
        .json(&json!({"objective": "Run after settlement"}))
        .send()
        .await
        .unwrap();
    assert_eq!(next.status(), 201);
    let next: Value = next.json().await.unwrap();
    let next_id = next["run_id"].as_i64().unwrap();
    let mut completed = false;
    for _ in 0..150 {
        if inspect_status(dir.path(), next_id).await == "completed" {
            completed = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(completed, "run after settlement did not complete");
    assert!(server.stop_gracefully().await.success());
}

#[cfg(unix)]
#[tokio::test]
async fn drain_timeout_waits_for_settlement_behind_writer_lock() {
    let dir = tempfile::tempdir().unwrap();
    let mut llm = MockLlm::start(true).await;
    let mut server = TestServer::start(
        dir.path(),
        &llm.base_url,
        &[
            "--shutdown-drain-seconds",
            "1",
            "--cancel-grace-seconds",
            "1",
        ],
    )
    .await;
    let client = Client::builder().no_proxy().build().unwrap();

    let created: Value = client
        .post(format!("{}/runs", server.base_url))
        .bearer_auth(&server.token)
        .json(&json!({"objective": "Drain while the writer lock is held"}))
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .await
        .unwrap();
    let run_id = created["run_id"].as_i64().unwrap();
    llm.wait_for_turn2(1).await;

    let mut events = client
        .get(format!("{}/runs/{run_id}/events", server.base_url))
        .bearer_auth(&server.token)
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();
    let blocker = rusqlite::Connection::open(dir.path().join("grundyoke.sqlite3")).unwrap();
    // Keep the worker's cancel handler from recording a terminal status.
    // Once it is killed, switch to the same file lock taken by a CLI writer.
    blocker.execute_batch("BEGIN IMMEDIATE").unwrap();
    let writer_lock = fs::OpenOptions::new()
        .write(true)
        .open(dir.path().join("writer.lock"))
        .unwrap();
    assert!(matches!(
        writer_lock.try_lock(),
        Err(std::fs::TryLockError::WouldBlock)
    ));

    let started = tokio::time::Instant::now();
    let pid = server.child.id().unwrap();
    assert!(
        Command::new("kill")
            .args(["-TERM", &pid.to_string()])
            .status()
            .await
            .unwrap()
            .success()
    );
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            match writer_lock.try_lock() {
                Ok(()) => break,
                Err(std::fs::TryLockError::WouldBlock) => {
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
                Err(error) => panic!("could not take writer.lock: {error}"),
            }
        }
    })
    .await
    .expect("drain timeout did not cancel and reap the worker");
    blocker.execute_batch("ROLLBACK").unwrap();
    drop(blocker);

    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let status = health(&client, &server).await;
            assert_eq!(status["draining"], true);
            assert_eq!(status["busy"], true);
            if status["recovery_error"]
                .as_str()
                .is_some_and(|error| error.contains("another Grundyoke process"))
            {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .expect("settlement did not report contention on writer.lock");

    // Cross the former exit deadline: drain (1 s) + cancel grace (1 s) + 5 s.
    tokio::time::sleep_until(started + Duration::from_millis(7500)).await;
    assert!(server.child.try_wait().unwrap().is_none());
    assert_eq!(inspect_status(dir.path(), run_id).await, "running");
    assert_eq!(health(&client, &server).await["busy"], true);
    let refused = client
        .post(format!("{}/runs", server.base_url))
        .bearer_auth(&server.token)
        .json(&json!({"objective": "Wait until shutdown is settled"}))
        .send()
        .await
        .unwrap();
    assert_eq!(refused.status(), 503);

    drop(writer_lock);
    let terminal = tokio::time::timeout(Duration::from_secs(10), async {
        let mut buffer = String::new();
        loop {
            let frame = read_sse_frame(&mut events, &mut buffer)
                .await
                .expect("SSE closed before terminal status");
            if frame.event == "terminal" {
                break frame;
            }
        }
    })
    .await
    .expect("run did not settle after writer.lock was released");
    assert_eq!(terminal.data["status"], "interrupted");
    drop(events);
    let status = tokio::time::timeout(Duration::from_secs(10), server.child.wait())
        .await
        .expect("server did not exit after settlement")
        .unwrap();
    assert!(status.success());
    assert_eq!(inspect_status(dir.path(), run_id).await, "interrupted");
}

#[tokio::test]
async fn unexpected_crash_recovers_interrupted_run_on_restart() {
    let dir = tempfile::tempdir().unwrap();
    let mut llm = MockLlm::start(true).await;
    let server = TestServer::start(dir.path(), &llm.base_url, &[]).await;
    let client = Client::builder().no_proxy().build().unwrap();

    let created: Value = client
        .post(format!("{}/runs", server.base_url))
        .bearer_auth(&server.token)
        .json(&json!({"objective": "Crash mid-run"}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let run_id = created["run_id"].as_i64().unwrap();

    llm.wait_for_turn2(1).await;

    // Abruptly SIGKILL `grundyoke serve`. The supervised child's stdin-EOF
    // watchdog exits without recording `cancelled`, releasing `writer.lock`.
    server.kill_abruptly().await;

    // Brief pause for the child's watchdog to exit and OS to close writer.lock.
    tokio::time::sleep(Duration::from_millis(250)).await;

    // Restarting `grundyoke serve` runs `cpm::recover` and marks the run interrupted.
    llm.set_hold_turn2(false);
    let restarted = TestServer::start(dir.path(), &llm.base_url, &[]).await;
    let report: Value = client
        .get(format!("{}/runs/{run_id}", restarted.base_url))
        .bearer_auth(&restarted.token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(report["run"]["status"], "interrupted");
    // Earlier committed attempt is still inspectable!
    assert_eq!(report["attempts"][0]["status"], "completed");

    // A new run admits cleanly after recovery.
    let created2 = client
        .post(format!("{}/runs", restarted.base_url))
        .bearer_auth(&restarted.token)
        .json(&json!({"objective": "Run after crash recovery"}))
        .send()
        .await
        .unwrap();
    assert_eq!(created2.status(), 201);

    let status = restarted.stop_gracefully().await;
    assert!(status.success());
}

#[tokio::test]
async fn artifacts_endpoint_serves_only_recorded_digests() {
    let dir = tempfile::tempdir().unwrap();
    let sample = dir.path().join("sample.csv");
    fs::write(&sample, b"name,amount\nalice,10\nbob,20\n").unwrap();

    let added = Command::new(grundyoke_bin())
        .arg("--state")
        .arg(dir.path())
        .args(["artifact", "add"])
        .arg(&sample)
        .output()
        .await
        .unwrap();
    assert!(added.status.success());
    let added_json: Value = serde_json::from_slice(&added.stdout).unwrap();
    let digest = added_json["digest"].as_str().unwrap().to_owned();

    // Plant an unrecorded file directly inside the artifact store layout.
    let fake_hex = "0".repeat(64);
    let unrecorded_path = dir.path().join("artifacts").join("blake3").join(&fake_hex);
    fs::create_dir_all(unrecorded_path.parent().unwrap()).unwrap();
    fs::write(&unrecorded_path, b"not recorded in sqlite").unwrap();

    let llm = MockLlm::start(false).await;
    let server = TestServer::start(dir.path(), &llm.base_url, &[]).await;
    let client = Client::builder().no_proxy().build().unwrap();

    // Recorded artifact (literal colon) succeeds with safe download headers.
    let resp = client
        .get(format!("{}/artifacts/{digest}", server.base_url))
        .bearer_auth(&server.token)
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 200);
    assert_eq!(
        resp.headers().get("content-type").unwrap(),
        "application/octet-stream"
    );
    assert_eq!(
        resp.headers().get("x-content-type-options").unwrap(),
        "nosniff"
    );
    assert_eq!(
        resp.bytes().await.unwrap().as_ref(),
        b"name,amount\nalice,10\nbob,20\n"
    );

    // Percent-encoded colon works identically.
    let encoded = digest.replace(':', "%3A");
    let resp2 = client
        .get(format!("{}/artifacts/{encoded}", server.base_url))
        .bearer_auth(&server.token)
        .send()
        .await
        .unwrap();
    assert_eq!(resp2.status(), 200);
    assert_eq!(
        resp2.bytes().await.unwrap().as_ref(),
        b"name,amount\nalice,10\nbob,20\n"
    );

    // Unrecorded file on disk is NOT served.
    let unrecorded = client
        .get(format!("{}/artifacts/blake3:{fake_hex}", server.base_url))
        .bearer_auth(&server.token)
        .send()
        .await
        .unwrap();
    assert_eq!(unrecorded.status(), 404);

    // Malformed / traversal paths are refused.
    let bad = client
        .get(format!(
            "{}/artifacts/..%2F..%2Fetc%2Fpasswd",
            server.base_url
        ))
        .bearer_auth(&server.token)
        .send()
        .await
        .unwrap();
    assert_eq!(bad.status(), 400);

    // A recorded size over the HTTP limit is rejected before opening the file.
    // No file is created for this fixture, so a premature open would yield an I/O error.
    let too_large = format!("blake3:{}", "1".repeat(64));
    let max_bytes = 64_i64 * 1024 * 1024;
    let db = rusqlite::Connection::open(dir.path().join("grundyoke.sqlite3")).unwrap();
    db.execute(
        "INSERT INTO artifacts(digest, bytes, origin) VALUES(?1, ?2, 'fixture')",
        rusqlite::params![too_large, max_bytes + 1],
    )
    .unwrap();
    drop(db);
    let response = client
        .get(format!("{}/artifacts/{too_large}", server.base_url))
        .bearer_auth(&server.token)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 413);
    let body: Value = response.json().await.unwrap();
    assert_eq!(body["code"], "artifact_too_large");
    assert_eq!(body["bytes"], max_bytes + 1);
    assert_eq!(body["max_bytes"], max_bytes);

    let status = server.stop_gracefully().await;
    assert!(status.success());
}

#[tokio::test]
async fn refuses_non_loopback_bind_and_loose_token_permissions() {
    let dir = tempfile::tempdir().unwrap();

    // Non-loopback address is refused immediately.
    let non_loopback = Command::new(grundyoke_bin())
        .arg("--state")
        .arg(dir.path())
        .args(["serve", "--bind", "0.0.0.0:4810"])
        .output()
        .await
        .unwrap();
    assert!(!non_loopback.status.success());
    let stderr = String::from_utf8_lossy(&non_loopback.stderr);
    assert!(
        stderr.contains("loopback"),
        "expected loopback refusal, got: {stderr}"
    );

    // Group/world-readable token file is refused on Unix.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let loose = dir.path().join("loose.token");
        fs::write(&loose, format!("{}\n", "a".repeat(64))).unwrap();
        fs::set_permissions(&loose, fs::Permissions::from_mode(0o644)).unwrap();

        let bad_perms = Command::new(grundyoke_bin())
            .arg("--state")
            .arg(dir.path())
            .arg("serve")
            .arg("--bind")
            .arg(ANY_LOOPBACK_PORT)
            .arg("--token-file")
            .arg(&loose)
            .output()
            .await
            .unwrap();
        assert!(!bad_perms.status.success());
        let stderr = String::from_utf8_lossy(&bad_perms.stderr);
        assert!(
            stderr.contains("chmod 600"),
            "expected chmod 600 error, got: {stderr}"
        );
    }
}

/// Waits until the server's run slot is free again.
async fn wait_idle(client: &Client, server: &TestServer) {
    tokio::time::timeout(Duration::from_secs(15), async {
        while health(client, server).await["busy"] != false {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .expect("server did not become idle");
}

/// Decision 0018, slice 1: prompt runs belong to threads, record their model
/// and preamble, and thread changes are appended only while no run is active.
#[tokio::test]
async fn threads_hold_prompt_runs_and_change_only_between_runs() {
    let dir = tempfile::tempdir().unwrap();
    let mut llm = MockLlm::start(true).await;
    let server = TestServer::start(dir.path(), &llm.base_url, &[]).await;
    let client = Client::builder().no_proxy().build().unwrap();
    let post = |path: &str, body: Value| {
        client
            .post(format!("{}{path}", server.base_url))
            .bearer_auth(&server.token)
            .json(&body)
            .send()
    };

    // A run without a thread starts one on the server's default model.
    let created = post("/runs", json!({"objective": "Which committees?"}))
        .await
        .unwrap();
    assert_eq!(created.status(), 201);
    let created: Value = created.json().await.unwrap();
    let first_run = &created["snapshot"]["run"];
    let thread = first_run["thread_id"]
        .as_i64()
        .expect("run records its thread");
    assert_eq!(first_run["model"], "test-model");
    assert_eq!(first_run["model_override"], false);
    assert_eq!(first_run["preamble_sha256"].as_str().unwrap().len(), 64);
    llm.wait_for_turn2(1).await;

    assert_eq!(
        post(
            &format!("/threads/{thread}/views"),
            json!({"chart":"status"})
        )
        .await
        .unwrap()
        .status(),
        409
    );
    assert_eq!(
        post(&format!("/threads/{thread}/notes"), json!({"text":"busy"}))
            .await
            .unwrap()
            .status(),
        409
    );
    // While the run is active, a thread change answers busy and changes nothing.
    let busy = post(
        &format!("/threads/{thread}/events"),
        json!({"add_labels": ["fec"]}),
    )
    .await
    .unwrap();
    assert_eq!(busy.status(), 409);
    let missing = post("/runs", json!({"objective": "x", "thread": 999}))
        .await
        .unwrap();
    assert_eq!(missing.status(), 404);
    llm.release_turn2();
    wait_idle(&client, &server).await;

    // Between runs: label, title, and a new profile model, appended together.
    llm.set_hold_turn2(false);
    let changed = post(
        &format!("/threads/{thread}/events"),
        json!({"title": "FEC committee labels", "add_labels": ["fec", "labels"], "model": "second-model"}),
    )
    .await
    .unwrap();
    assert_eq!(changed.status(), 200);
    let changed: Value = changed.json().await.unwrap();
    assert_eq!(changed["labels"], json!(["fec", "labels"]));
    assert_eq!(changed["profile"]["document"]["model"], "second-model");
    let repeated = post(
        &format!("/threads/{thread}/events"),
        json!({"add_labels": ["fec"]}),
    )
    .await
    .unwrap();
    assert_eq!(repeated.status(), 400);

    // The next prompt run joins the thread on its new profile.
    let joined: Value = post(
        "/runs",
        json!({"objective": "With names", "thread": thread}),
    )
    .await
    .unwrap()
    .json()
    .await
    .unwrap();
    assert_eq!(joined["snapshot"]["run"]["thread_id"], thread);
    assert_eq!(joined["snapshot"]["run"]["model"], "second-model");
    wait_idle(&client, &server).await;

    // A model given with a thread is a recorded override.
    let overridden: Value = post(
        "/runs",
        json!({"objective": "Again", "thread": thread, "model": "third-model"}),
    )
    .await
    .unwrap()
    .json()
    .await
    .unwrap();
    assert_eq!(overridden["snapshot"]["run"]["model"], "third-model");
    assert_eq!(overridden["snapshot"]["run"]["model_override"], true);
    wait_idle(&client, &server).await;

    // The thread shows its prompt runs in order, its history, and analytics.
    let shown: Value = client
        .get(format!("{}/threads/{thread}", server.base_url))
        .bearer_auth(&server.token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let prompts: Vec<_> = shown["runs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|run| run["prompt"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(prompts, ["Which committees?", "With names", "Again"]);
    assert_eq!(shown["title"], "FEC committee labels");
    assert_eq!(
        shown["analytics"]["runs_by_model"],
        json!({"second-model": 1, "test-model": 1, "third-model": 1})
    );
    assert_eq!(
        shown["analytics"]["runs_by_status"],
        json!({"completed": 3})
    );
    assert_eq!(
        shown["analytics"]["attempts_by_tool"]["dataset_catalog"]["total"],
        3
    );
    assert_eq!(shown["analytics"]["profiles"].as_array().unwrap().len(), 2);
    assert_eq!(shown["history"]["events"].as_array().unwrap().len(), 5);

    // Decision 0034, D4: the operator's diagnostics show what the model server
    // reported for each turn of a run.
    let diagnostics = Command::new(grundyoke_bin())
        .arg("--state")
        .arg(dir.path())
        .args(["diagnostics", "thread"])
        .arg(thread.to_string())
        .output()
        .await
        .unwrap();
    assert!(
        diagnostics.status.success(),
        "diagnostics failed: {}",
        String::from_utf8_lossy(&diagnostics.stderr)
    );
    let report: Value = serde_json::from_slice(&diagnostics.stdout).unwrap();
    assert_eq!(
        report["runs"][0]["turns"],
        json!([
            {"turn": 1, "input_tokens": 10, "output_tokens": 5, "finish_reason": "completed"},
            {"turn": 2, "input_tokens": 20, "output_tokens": 10, "finish_reason": "completed"},
        ])
    );

    // Lists filter by label, and run_list filters by thread.
    let listed: Value = client
        .get(format!("{}/threads?label=labels", server.base_url))
        .bearer_auth(&server.token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(listed["threads"][0]["thread_id"], thread);
    assert_eq!(listed["threads"][0]["runs"], 3);
    let runs: Value = client
        .get(format!("{}/runs?thread={thread}", server.base_url))
        .bearer_auth(&server.token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(runs["runs"].as_array().unwrap().len(), 3);

    // A thread created directly takes the default model unless given one.
    let fresh = post("/threads", json!({"labels": ["empty"]}))
        .await
        .unwrap();
    assert_eq!(fresh.status(), 201);
    let fresh: Value = fresh.json().await.unwrap();
    assert_eq!(fresh["profile"]["document"]["model"], "test-model");
    assert_eq!(fresh["title"], Value::Null);
    let original = &joined["snapshot"]["run"];
    assert_eq!(
        original["input"]["context"]["full"][0]["prompt"],
        "Which committees?"
    );
    assert!(
        original["input"]["context"]["full"][0]["answer"]
            .as_str()
            .unwrap()
            .contains("Verified catalog")
    );
    let note = post(
        &format!("/threads/{thread}/notes"),
        json!({"text":"new assertion","run":first_run["id"]}),
    )
    .await
    .unwrap();
    assert_eq!(note.status(), 201);
    let replay: Value = post(
        "/runs",
        json!({"rerun_of":original["id"],"model":"alternate"}),
    )
    .await
    .unwrap()
    .json()
    .await
    .unwrap();
    let copy = &replay["snapshot"]["run"];
    assert_eq!(copy["model"], "alternate");
    assert_eq!(copy["input"]["context"], original["input"]["context"]);
    assert_eq!(
        copy["input"]["context_digest"],
        original["input"]["context_digest"]
    );
    assert_eq!(copy["input"]["rerun_of"], original["id"]);
    assert_eq!(copy["objective"], "With names");
    wait_idle(&client, &server).await;
    assert_eq!(
        post("/runs", json!({"rerun_of":original["id"],"thread":thread}))
            .await
            .unwrap()
            .status(),
        400
    );

    let status = server.stop_gracefully().await;
    assert!(status.success(), "expected clean exit, got {status}");
}
