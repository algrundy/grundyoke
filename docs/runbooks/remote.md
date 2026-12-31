# Remote Wallace execution

Run the Electron desktop on a MacBook while a Linux workstation (Smackstation, `192.168.0.73`, Fedora, RTX 4090) hosts Ollama, Wallace, SQLite operational receipts, DuckDB datasets, and retained artifacts. Decision [0014](../decisions/0039-desktop-and-remote-execution.md) records the architecture.

For the usual Mac workflow, run `./run-grundyoke.py`; first-time setup is in [install](install.md). The launcher starts an absent server with `qwen3:32b-16k` and explicitly requests that model for new threads even if the server is already running with a different default. Use `--model TAG` to choose another new-thread model. Existing threads follow their own profile. To change one, use **Edit thread & model** in Runs. The generic `run-grundyoke.py --remote` still honors the target server's default when no model is specified.

The launcher also wakes Smackstation ([decision 0024](../plans/backlog/0023-smackstation-power-policy.md)). If SSH doesn't answer, it broadcasts a Wake-on-LAN magic packet to the Wi-Fi MAC `22:63:A5:16:BE:6B`, resends it every 10 s, and waits up to 90 s for SSH. Pass `--no-wake` to skip this. If the systemd user unit below is installed, the launcher starts the server with `systemctl --user start grundyoke-serve`. Otherwise it uses the `grundyoke-remote` tmux session. Wake depends on NetworkManager keeping wake-on-WLAN armed for magic packets (`nmcli -g 802-11-wireless.wake-on-wlan connection show smokecrack` prints `0x8`). A powered-off box can't be woken over Wi-Fi.

The launcher refuses to open against Smackstation while `smackstation-comfyui.service` is active (Krita mode), since ComfyUI and Ollama share the GPU. Switch back with `smackstation --mode wallace`. `install-serve.sh` and `push-smackstation.sh` do not check this and will start `serve` in Krita mode.

## 1. Launch `grundyoke serve` on Smackstation (Fedora)

`grundyoke serve` binds **only** to loopback (`127.0.0.1:4810` by default) and creates a private `0600` bearer token at `<state>/serve.token` on first launch.

On Smackstation, `scripts/smackstation/install-serve.sh` does this section's build and systemd steps in one go ([install](install.md#smackstation-runtime-host)). By hand: build once per checkout update. DuckDB's shared library is downloaded into `target/debug/deps` and must be on the loader path at run time:

```bash
ssh smackman@192.168.0.73
cd ~/grundycraft/grundyoke
DUCKDB_DOWNLOAD_LIB=1 cargo build --locked -p grundyoke
```

Launch from the checkout root (the default `--component` path is relative to it). The server passes its environment to each Wallace worker, so the model endpoint is set here:

```bash
cd ~/grundycraft/grundyoke
export LD_LIBRARY_PATH="$PWD/target/debug/deps"
export OPENAI_BASE_URL=http://127.0.0.1:11434/v1   # Ollama
export OPENAI_API_KEY=ollama
./target/debug/grundyoke --state "$HOME/.local/state/grundyoke/remote-verify" serve \
  --bind 127.0.0.1:4810 \
  --model qwen3:32b-16k
```

### Run as a systemd user service (Smackstation's setup)

`scripts/systemd/grundyoke-serve.service` runs the command above as a user unit, beside Ollama's. Its additions:

- `--inhibit-sleep-during-runs` holds a logind sleep inhibitor while a run occupies the slot. That covers the worker, cancellation and settlement. A plain `systemctl suspend`, or any idle policy that respects inhibitors, can't freeze a run in progress. An idle server lets the box sleep.
- `KillMode=mixed` sends a stop's SIGTERM to `serve` alone, so it drains instead of cancelling.
- `Restart=on-failure` restarts a crashed server.

Install or update the unit:

```bash
mkdir -p ~/.config/systemd/user
cp ~/grundycraft/grundyoke/scripts/systemd/grundyoke-serve.service ~/.config/systemd/user/
systemctl --user daemon-reload
systemctl --user enable --now grundyoke-serve.service
```

- **Deploy new code:** from the Mac, `scripts/push-smackstation.sh [branch]` does this, backing up the state first. By hand: push to `incoming`, run `git reset --hard incoming`, then `DUCKDB_DOWNLOAD_LIB=1 cargo build --locked -p grundyoke`, then `systemctl --user restart grundyoke-serve`. A restart drains an active run first (up to 300 s).
- **Check it:** `systemctl --user status grundyoke-serve`. Logs: `journalctl --user -u grundyoke-serve -f`. During a run, `systemd-inhibit --list` shows `grundyoke serve … Wallace run N is active`. The journal logs `sleep inhibitor held`, `released`, or `refused`. A refused lock leaves the run going, but unprotected.
- **Stop it (drain):** `systemctl --user stop grundyoke-serve`.
- Lingering is enabled for `smackman` (2026-12-24). The user unit starts at boot and runs with no login session.

### Power policy: sleep when idle, wake on demand

[Decision 0025](../plans/backlog/0023-smackstation-power-policy.md) lets Smackstation sleep. Every minute, the root timer `smackstation-idle-suspend.timer` runs `scripts/smackstation/idle-suspend.py`. The script suspends the box after `IDLE_MINUTES` (30) in which none of the following happened:

- a block sleep inhibitor was held (a Grundyoke run holds one);
- `serve` was busy, or received a request (`idle_seconds` in `/health`, where `/health` itself doesn't count);
- someone typed in an SSH or tmux terminal;
- the GPU was at or above `GPU_BUSY_PERCENT` (10).

A resume restarts the idle period. `run-grundyoke.py` sends magic packets to the wired MAC (`9C:6B:00:1D:8F:A7`) and the Wi-Fi MAC.

- **Install or update** (lead, on Smackstation): `sudo sh ~/grundycraft/grundyoke/scripts/smackstation/install-power-policy.sh`. It installs the script, the units and `/etc/smackstation/idle.conf` (an existing config is kept). It enables the timer, sets `wake-on-lan magic` on "Wired connection 1", and prints a dry run.
- **Watch it:** `journalctl -u smackstation-idle-suspend -f`. Each tick logs `awake`, `waiting` or `suspend` with its reasons. To see a decision without acting: `python3 -I /usr/local/libexec/smackstation-idle-suspend --dry-run` (as root, or as `smackman` with a config whose `STATE_FILE` is writable).
- **Keep the box awake** for something long that isn't a Grundyoke run: `systemd-inhibit --what=sleep --why='reason' COMMAND`.
- **Turn it off:** `sudo systemctl disable --now smackstation-idle-suspend.timer`.
- **Change the period or GPU level:** edit `/etc/smackstation/idle.conf`. It is read on each tick.
- Root's `systemctl suspend` is not refused by inhibitors, so the script checks inhibitors and `serve` again right before suspending. An open desktop that makes no requests doesn't keep the box awake. When the box is asleep, the next action in the desktop wakes it: the chip shows "Waking Smackstation…", the launcher reopens its tunnel when SSH answers, and the request is sent once more. This needs the default launch, `./run-grundyoke.py`, which supplies the wake settings and keeps the tunnel. `--remote URL` gives neither.

### Keep it running in `tmux` (hosts without the unit)

Run the same commands inside a detached `tmux` session so the server outlives the SSH login:

```bash
tmux new-session -d -s grundyoke-serve -c ~/grundycraft/grundyoke \
  'export LD_LIBRARY_PATH="$PWD/target/debug/deps" OPENAI_BASE_URL=http://127.0.0.1:11434/v1 OPENAI_API_KEY=ollama;
   ./target/debug/grundyoke --state "$HOME/.local/state/grundyoke/remote-verify" serve --bind 127.0.0.1:4810 --model qwen3:32b-16k;
   echo "grundyoke serve exited with $?"; read -r'
```

- **Check it:** `tmux capture-pane -p -t grundyoke-serve` shows the `Grundyoke server listening on …` line and later log lines. `tmux attach -t grundyoke-serve` to watch it (detach with `Ctrl+B D`).
- **Stop it (drain):** `tmux send-keys -t grundyoke-serve C-c`, or press Ctrl+C while attached. The server stops admitting runs and gives an active run time to finish. The trailing `read` keeps the pane open to show the exit status. A second Ctrl+C requests cancellation. The server keeps retrying blocked recovery until the run settles.
- Ctrl+C reaches only the server. Each Wallace worker runs in its own process group, so the terminal's interrupt never cancels a run directly.

Useful server options:

- `--token-file PATH` overrides `<state>/serve.token` (must be `0600` if it already exists).
- `--allow-full-import` authorizes explicit full-import requests on this server (clients cannot grant this themselves). Without it, each request waits for the operator: approve it in the desktop (`GET /imports`, `POST /imports/{id}` with `{"approve": true}`) or with `grundyoke --state DIR imports approve N`. Approval is refused while a run is active.
- `--cancel-grace-seconds N` (default `10`) controls `SIGTERM` → `SIGKILL` escalation on cancelled runs.
- `--shutdown-drain-seconds N` (default `300`) sets the time allowed for an active worker to finish before the server requests cancellation. Shutdown waits for CPM settlement after that deadline.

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
- **Reopen:** Reopening connects to `GET /health` (auto-attaching live SSE if a run is still active) and lists threads from `GET /threads`. Click any run (or enter its ID) to view its answer and full tool receipts/evidence digests.
- **Explicit cancel:** Clicking **Cancel** sends `POST /runs/{id}/cancel`. The server keeps the writer slot occupied until the child exits and CPM records a terminal status (`cancelled`, or `interrupted` if the worker had to be killed).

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

# Fetch a verified recorded artifact by digest (up to 64 MiB)
curl -sS -H "Authorization: Bearer $TOKEN" \
  http://127.0.0.1:4810/artifacts/blake3:06cd4767a23b463c8452cce6b792c08bf89de74493066ba7b2ac2ab19d4c3f9c
```

HTTP artifact reads over 64 MiB return `413 artifact_too_large`. To retrieve a larger artifact, run `grundyoke --state PATH artifact get DIGEST > FILE` on Smackstation.

## Architecture, control flow, and failure modes

| Component | Entry point | Ownership |
|---|---|---|
| Loopback HTTP/SSE server | `crates/grundyoke/src/serve.rs` (`grundyoke serve`) | Holds `<state>/server.lock`, enforces bearer auth, tracks the single active run slot, broadcasts committed SQLite snapshots over SSE, coordinates drain and cancellation settlement. |
| Supervised run worker | `crates/grundyoke/src/main.rs` (`grundyoke wallace --abort-on-stdin-eof`) | Holds `<state>/writer.lock` for one run, runs CPM admission, MCP, Starlark policies, Wallace, and `cpm::cancel`. |
| CPM recovery & read-only views | `crates/cpm/src/local.rs`, `runs.rs`, `components.rs` | Authoritative SQLite/DuckDB/artifact state (`cpm::recover`, `cpm::run_list`, `cpm::try_inspect`, `cpm::lookup_artifact`, `cpm::observe`). |
| Electron remote transport | `ui/desktop/electron/remote.cjs` | Main-process HTTP/SSE client and `0600` bearer token reader behind the sandboxed preload bridge (`preload.cjs`). |

Failure modes:

- **Summary views.** `GET /views?thread=N` returns views with their owning thread IDs. `POST /threads/{id}/views` with `{"chart":"tool"}` and optional `title` saves a snapshot (201). Charts are `status`, `model` or `tool`. The run slot refuses concurrent saves (409). Unknown threads return 404.
- **Threads:** `POST /runs` takes an optional `thread`. Without one, the run starts a thread on the given or default model. `GET /threads`, `GET /threads/{id}`, `POST /threads`, and `POST /threads/{id}/events` list, inspect, create, and change threads. A thread change answers `409 busy` while a run is active, because it needs the writer lock. See [Threads and prompt runs](components/threads.md).
- **Competing submission while busy:** `POST /runs` returns `409 Conflict` (`code: "busy"`) naming `active_run_id`, `active_state` (`starting`, `running`, `cancelling`, or `external_writer`), and `recovery_error` (non-null while settlement is retrying).
- **Tunnel drops mid-run:** The server run continues unaffected. Electron automatically reconnects to `GET /runs/{id}/events` and receives a fresh committed `snapshot` (or `terminal` if finished).
- **Planned server shutdown (`SIGTERM`/`SIGINT`, including Ctrl+C in the server's terminal):** New submissions receive `503 Service Unavailable` (`code: "draining"`). The worker can finish during the drain window. A second signal or the drain timeout requests cancellation. The server exits after CPM records a terminal result. A terminal interrupt reaches the server's process group, while the worker runs in its own group.
- **Settlement blocked after a worker exits:** If CPM cannot record the run's terminal status (for example, another SQLite connection holds the write lock, or an operator CLI took `writer.lock`), the server logs the error, keeps the slot busy, and retries recovery after 250 ms, doubling to at most 5 s between attempts. Meanwhile `GET /health` and `409 busy` responses carry `recovery_error`, active SSE observers receive a `recovery_error` event, and no `terminal` frame is sent until the run is `completed`, `failed`, `cancelled`, or `interrupted`. During planned shutdown the same retries continue, so release the external lock and let the drain finish. After a forced stop, startup recovery marks a still-running run `interrupted`.
- **Unexpected server crash (`SIGKILL` / host reboot):** The child's private stdin watchdog exits (`137`) without recording `cancelled`, releasing `writer.lock`. The next `grundyoke serve` startup calls `cpm::recover`, marking the run and unfinished attempts `interrupted` and removing `.tmp*` partial files while keeping earlier committed attempts intact.
- **Box suspended:** with the unit installed, an active run holds a sleep inhibitor, so idle suspend waits until the run settles. A suspended box answers SSH with "No route to host" until the launcher's magic packet wakes it.
- **Deferred operations and untested live edges:** GitLab deployment and concurrent recorded runs are deferred (systemd and Wake-on-LAN: [0024](../plans/backlog/0023-smackstation-power-policy.md)); unexpected `SIGKILL` recovery and live mid-run auto-reattach were verified through automated integration and desktop tests rather than killing a live GPU run ([plan 0014](../plans/completed/0014-remote-wallace.md#unverified--limitations)).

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

## Thread memory

Check for `thread_context: true` in health. Send `POST /runs` with `{"rerun_of":2}` and optionally a model. Omit thread and objective for a rerun. Use `POST /threads/{id}/notes` with text and optional run and supersedes IDs. Thread events accept budgets and inline temperament TOML. These writes share the writer slot and require normal authentication. Inspect the resulting run's input and the thread's notepad and note_history. See [threads](components/threads.md).
