# Remote Wallace execution

Run the Electron desktop on a MacBook while a Linux workstation (Smackstation, `192.168.0.73`, Fedora, RTX 4090) hosts Ollama, Wallace, SQLite operational receipts, DuckDB datasets, and retained artifacts. Decision [0014](decisions/0014-remote-wallace-execution.md) records the architecture.

## 1. Launch `grundyoke serve` on Smackstation (Fedora)

`grundyoke serve` binds **only** to loopback (`127.0.0.1:4810` by default) and creates a private `0600` bearer token at `<state>/serve.token` on first launch.

```bash
ssh smackman@192.168.0.73
cd ~/grundycraft/grundyoke
source ~/grundycraft/headless-smoke.env
state="$HOME/.local/state/grundyoke/remote-verify"

"$gy" --state "$state" serve \
  --bind 127.0.0.1:4810 \
  --model qwen3.5:9b
```

Useful server options:

- `--token-file PATH` overrides `<state>/serve.token` (must be `0600` if it already exists).
- `--allow-full-import` authorizes explicit full-import requests on this server (clients cannot grant this themselves).
- `--cancel-grace-seconds N` (default `10`) controls `SIGTERM` → `SIGKILL` escalation on cancelled runs.
- `--shutdown-drain-seconds N` (default `300`) controls how long `SIGTERM`/`SIGINT` waits for an active run to finish before cancelling it.

## 2. Open the SSH tunnel and copy the token on the Mac

Copy the private bearer token once into a `0600` file on the Mac:

```bash
mkdir -p ~/.config/grundyoke && chmod 700 ~/.config/grundyoke
umask 077
ssh smackman@192.168.0.73 'cat ~/.local/state/grundyoke/remote-verify/serve.token' \
  > ~/.config/grundyoke/smackstation.token
chmod 600 ~/.config/grundyoke/smackstation.token
```

Keep an SSH local port forward open in a terminal:

```bash
ssh -N -o ExitOnForwardFailure=yes -L 127.0.0.1:4810:127.0.0.1:4810 smackman@192.168.0.73
```

## 3. Launch the Mac Electron app in remote mode

From the Mac Grundyoke checkout (no local Rust build is required in `--remote` mode):

```bash
./run-grundyoke.py \
  --remote http://127.0.0.1:4810 \
  --token-file ~/.config/grundyoke/smackstation.token
```

- **Close mid-run:** Closing the Mac window releases SSE subscriptions without cancelling the server-side run.
- **Reopen:** Reopening connects to `GET /health` (auto-attaching live SSE if a run is still active) and populates **Server runs** from `GET /runs`. Click any run (or enter its ID) to view its answer and full tool receipts/evidence digests.
- **Explicit cancel:** Clicking **Cancel** sends `POST /runs/{id}/cancel`. The server keeps the writer slot occupied until the child exits and settles.

## 4. Second-client observation from a terminal

Any authorized client can observe the active run or inspect artifacts over the same tunnel while Wallace works:

```bash
TOKEN="$(cat ~/.config/grundyoke/smackstation.token)"

# Health and active run status
curl -sS -H "Authorization: Bearer $TOKEN" http://127.0.0.1:4810/health

# Stream committed progress for run 1 (sends persisted snapshot immediately on connect)
curl -N -H "Authorization: Bearer $TOKEN" http://127.0.0.1:4810/runs/1/events

# Read full persisted receipt
curl -sS -H "Authorization: Bearer $TOKEN" http://127.0.0.1:4810/runs/1

# Fetch a verified recorded artifact by digest
curl -sS -H "Authorization: Bearer $TOKEN" \
  http://127.0.0.1:4810/artifacts/blake3:06cd4767a23b463c8452cce6b792c08bf89de74493066ba7b2ac2ab19d4c3f9c
```

## Architecture, control flow, and failure modes

| Component | Entry point | Ownership |
|---|---|---|
| Loopback HTTP/SSE server | `crates/grundyoke/src/serve.rs` (`grundyoke serve`) | Holds `<state>/server.lock`, enforces bearer auth, tracks the single active run slot, broadcasts committed SQLite snapshots over SSE, coordinates drain and cancellation settlement. |
| Supervised run worker | `crates/grundyoke/src/main.rs` (`grundyoke wallace --abort-on-stdin-eof`) | Holds `<state>/writer.lock` for one run, runs CPM admission, MCP, Starlark policies, Wallace, and `cpm::cancel`. |
| CPM recovery & read-only views | `crates/cpm/src/local.rs`, `runs.rs`, `components.rs` | Authoritative SQLite/DuckDB/artifact state (`cpm::recover`, `cpm::run_list`, `cpm::try_inspect`, `cpm::lookup_artifact`, `cpm::observe`). |
| Electron remote transport | `ui/desktop/electron/remote.cjs` | Main-process HTTP/SSE client and `0600` bearer token reader behind the sandboxed preload bridge (`preload.cjs`). |

Failure modes:

- **Competing submission while busy:** `POST /runs` returns `409 Conflict` (`code: "busy"`) naming `active_run_id` and `active_state` (`starting`, `running`, `cancelling`, or `external_writer`).
- **Tunnel drops mid-run:** The server run continues unaffected. Electron automatically reconnects to `GET /runs/{id}/events` and receives a fresh committed `snapshot` (or `terminal` if finished).
- **Planned server shutdown (`SIGTERM`/`SIGINT`):** New submissions receive `503 Service Unavailable` (`code: "draining"`). The active run finishes before the server exits; a second signal cancels and settles immediately.
- **Unexpected server crash (`SIGKILL` / host reboot):** The child's private stdin watchdog exits (`137`) without recording `cancelled`, releasing `writer.lock`. The next `grundyoke serve` startup calls `cpm::recover`, marking the run and unfinished attempts `interrupted` and removing `.tmp*` partial files while keeping earlier committed attempts intact.

### Extending or removing

- Add read-only endpoints in `crates/grundyoke/src/serve.rs` backed exclusively by `cpm` read-only helpers (`try_inspect`, `run_list`, `lookup_artifact`, `observe`).
- To remove remote execution without affecting local CLI or local Electron mode, delete `crates/grundyoke/src/serve.rs`, `ui/desktop/electron/remote.cjs`, and the `--remote` branch in `run-grundyoke.py`.

## Verification run IDs (2026-12-22)

Verified end-to-end from MacBook Electron (`./run-grundyoke.py --remote http://127.0.0.1:4810 --token-file ...`) over SSH port forwarding to Smackstation (`192.168.0.73`, Fedora, RTX 4090, `qwen3.5:9b`) against isolated state `~/.local/state/grundyoke/remote-verify` with registered component `virgil.csv-to-json@0.2.0` (`grundy:capability@1.0.0`) and input artifact `blake3:decd180d5b6ad807aebaee4465d9c48c4203e9ef2641fbbd77e32a428064e06c`:

| Run ID | Scenario | Outcome | Recorded evidence |
|---|---|---|---|
| **Run 1** | Submitted CSV-to-JSON investigation from Mac Electron; observed live by second SSE client; competing `POST /runs` returned `409 busy`; closed Electron mid-run (`exit 0`); reopened Electron after completion. | `completed` | Attempt `#1` (`virgil_csv-to-json`, `completed`), output digest `blake3:06cd4767a23b463c8452cce6b792c08bf89de74493066ba7b2ac2ab19d4c3f9c` (2 records, 61 B, 17,870 fuel), bytes verified via `GET /artifacts/{digest}` (`[{"amount":"10","name":"alice"},{"amount":"20","name":"bob"}]`) and inspected in reopened Electron Activity panel. |
| **Run 2** | Submitted multi-step investigation from Mac Electron; observed live by second SSE client; competing `POST /runs` returned `409 busy`; clicked explicit **Cancel** in Electron. | `cancelled` | Recorded `cancelled by the operator (SIGTERM)` in CPM and delivered `terminal` SSE frame to both Electron and second observer. |
| **Run 3** | Submitted `dataset_catalog` check immediately after Run 2 cancellation settled. | `completed` | Cleanly admitted on first try; Attempt `#2` (`dataset_catalog`, `completed`), answer confirmed empty revisions list. |
