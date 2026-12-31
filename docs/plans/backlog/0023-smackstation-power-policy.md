# 0023 — Smackstation power policy 

- Status: **backlog** (moved 2026-12-29 at the lead's direction: largely done, low priority). Slices 1–3 are built and verified live. The lead installed the timer and wired WoL on 2026-12-24. Slice 1's long-run protection and a wake proven to come over the wire are still open. The lead revised 0025 the same day: there is no slice 4 (scheduled wake), and the setup is opt-in for a local Linux box.
- Owner: development agent (Claude Code), directed by the human lead on 2026-12-24 (30 minutes; a busy GPU counts; Ethernet connected). Slice 2 followed the lead's report that "it sleeps but a prompt won't wake it".
- Decision: this plan now holds the rules in force. They were decided in [ADR 0024](../../decisions/archive/0024-smackstation-service-and-wake.md) and [ADR 0025](../../decisions/archive/0025-smackstation-power-policy.md), both accepted 2026-12-24 and archived at the lead's direction on 2026-12-30.
- Runbook: [Remote Wallace execution, power policy](../../runbooks/remote.md#power-policy-sleep-when-idle-wake-on-demand).
- Invariants:
  - 09 and 16: every tick logs its decision and reasons to the journal.
  - 13: the lead can disable the timer or hold the box awake.
  - 20: no new service. It is a timer plus one script.
  - 23: removal is listed below.
  - 25: the threshold and GPU level are host configuration.

The live-only gap is recorded in the [invariant map](../../invariant-checks.md).

## Rules in force

Scope: a personal Linux box with systemd, today Smackstation. All of it is opt-in; Grundyoke runs the same without it.

- **Service.** A systemd user unit runs `serve`. Stopping it drains the active run first. It restarts on failure.
- **Runs hold sleep off.** `--inhibit-sleep-during-runs` takes a logind inhibitor only while a run holds the slot. It is off by default; the unit turns it on. A refusal is logged and the run continues.
- **The host owns sleep.** A root timer suspends after the idle period (default 30 minutes) when there is no inhibitor, `serve` is idle, no terminal has had input and the GPU is below the busy level (default 10 %). Settings are in `/etc/smackstation/idle.conf`. Each decision is logged.
- **Grundyoke only reports.** `/health` gives `idle_seconds`. Suspend only: no hibernate, no power cut.
- **Wake on demand.** The launcher and desktop send magic packets to the wired and Wi-Fi MACs. There is no scheduled wake.
- **Runs are never cut off for power.** The operator ends a run with Cancel or by stopping `serve`.
- **Removal.** Disable the timer, delete the script, units and config, and drop the wake settings.

## What changed

| Area | Change |
|---|---|
| `crates/grundyoke/src/serve.rs` | `AppState.last_activity` is touched by every authenticated request except `GET /health`, and when a run settles. `/health` reports `idle_seconds`, which is 0 while busy. |
| `scripts/smackstation/idle-suspend.py` | Takes a snapshot of block sleep inhibitors (logind `ListInhibitors`), `serve` health, `/dev/pts` input times, and `nvidia-smi` utilization. A pure `decide()` keeps the idle clock in `CLOCK_MONOTONIC` and treats a resume as activity. Before suspending, it checks inhibitors and `serve` again. `--dry-run` decides without saving state or suspending. |
| `scripts/systemd/smackstation-idle-suspend.{service,timer}` | A root oneshot run every minute, starting 5 minutes after boot. |
| `scripts/smackstation/idle.conf`, `install-power-policy.sh` | A config template, and an idempotent sudo installer that also enables wired `wake-on-lan magic`. |
| `run-smackstation.py` (since 2026-12-24 `scripts/smackstation.py`, used by `run-grundyoke.py`) | Sends magic packets to the wired and Wi-Fi MACs. The tunnel uses `ServerAliveInterval=10` and `ServerAliveCountMax=3`, so it closes about 30 s after the box sleeps instead of hanging. `keep_tunnel` checks every 3 s and reopens the tunnel on the same local port once SSH answers. It never sends a packet itself. It passes `GRUNDYOKE_DESKTOP_WAKE_HOST` and `GRUNDYOKE_DESKTOP_WAKE_MACS` to the desktop. |
| `ui/desktop/electron/wake.cjs`, `remote.cjs`, `WallacePane.svelte` | Slice 2. When a request can't connect and the host doesn't answer on SSH, the host is asleep and the request never reached `serve`. The main process then sends magic packets (resent every 10 s, for up to 90 s), waits for `/health` through the restored tunnel (up to 60 s), and sends the request once more, even a POST. A failure while the host answers, or any HTTP error, is reported unchanged. Concurrent requests share one wake. The connection chip shows "Waking Smackstation…". |

## Verification so far (2026-12-24)

| Check | Where | Result |
|---|---|---|
| `cargo test --workspace --locked` | Smackstation | 99 passed, 0 failed. `stubborn_cancel_…` now also checks that a `/health` poll leaves `idle_seconds` unchanged, and that another request resets it. |
| `cargo clippy -p grundyoke --all-targets -D warnings` | Mac | Pass. |
| `scripts/test_idle_suspend.py` | Mac | 6 tests pass. Each signal alone keeps the box awake; a quiet period suspends it; `serve` idle time is counted once; first tick and unknown signals are handled. |
| `scripts/test_smackstation.py` | Mac | 5 tests pass: packets for both MACs; the wake settings passed to the desktop; `keep_tunnel` reopens only when the box is back, on the same port, and leaves a live tunnel alone. |
| `ui/desktop` `npm test`, `npm run build` | Mac | 28 tests pass. The new `wake.test.cjs` covers: a request to a sleeping host wakes it and is sent once; a failure while the host answers is not retried; no wake settings keeps the old behavior; an HTTP error is never treated as sleep; the `Waker`'s shared wake and timeout; packet format and setting validation. |
| Live `/health` | Smackstation `e99c0da` | `idle_seconds` read 2, then 4 across `/health` polls. |
| Dry run as `smackman` | Smackstation | `awake: first tick since boot; serve request 5 s ago; terminal input 932 s ago`. |

## Live verification (2026-12-24, after the lead's install)

The times below are from the box's journal unless they are marked as Mac times.

- **Idle sleep.** `idle-suspend: waiting: terminal input 1761 s ago; idle for 1761 of 1800 s` at 14:20:01, then `suspend: idle for 1826 s` and `suspending now` at 14:21:06. logind logged `suspend requested … (unit smackstation-idle-suspend.service)`.
- **Launcher wake.** `run-smackstation.py` started at 14:26:51 (Mac) and got an SSH answer 10 s later. The box resumed at 14:26:56, and the next tick logged `awake: resumed from suspend; serve request 56 s ago`. The resume restarts the idle period.
- **Prompt wake (slice 2).** With the desktop open, the lead suspended the box: `suspend entry` at 14:28:55 and `returned` at 14:29:40. SSH stopped answering at 14:29:09 (Mac). The lead then sent "how much did apple make in the most current year?" in the open window. SSH answered at 14:29:56, and the launcher logged `Reconnected to Smackstation` at 14:30:00 (both Mac). `serve` admitted **run 26** (`qwen3:32b-8k`) at 14:30:00 and logged `run 26: sleep inhibitor held`.

## Remaining

- Which interface did the waking. Wake-on is armed on both (`nmcli`: `magic`; sysfs `wakeup` enabled on both). Both devices' `wakeup_count` stayed at 0 across the wakes, so the wake source isn't visible without root (`/sys/kernel/debug/wakeup_sources`).
- Run protection against the idle policy. No run has yet lasted past the threshold. The inhibitor path is the one 0024 verified, and the script checks inhibitors again right before suspending.
