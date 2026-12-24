# 0023 — Smackstation power policy (0025 slices 1 and 3)

- Status: **active.** Built, tested, and deployed to Smackstation's checkout and `serve`. It waits for the lead to run the sudo install, and then for a live sleep and wired wake.
- Owner: development agent (Claude Code), directed by the human lead on 2026-12-24 (30 minutes; a busy GPU counts; Ethernet connected).
- Decision: [0025](../../decisions/0025-smackstation-power-policy.md) (Proposed). It builds on accepted [0024](../../decisions/0024-smackstation-service-and-wake.md).
- Runbook: [Remote Wallace execution, power policy](../../runbooks/remote.md#power-policy-sleep-when-idle-wake-on-demand).
- Invariants:
  - 09 and 16: every tick logs its decision and reasons to the journal.
  - 13: the lead can disable the timer or hold the box awake.
  - 20: no new service. It is a timer plus one script.
  - 23: removal is listed in 0025.
  - 25: the threshold and GPU level are host configuration.

The live-only gap is recorded in the [invariant map](../../invariant-checks.md).

## What changed

| Area | Change |
|---|---|
| `crates/grundyoke/src/serve.rs` | `AppState.last_activity` is touched by every authenticated request except `GET /health`, and when a run settles. `/health` reports `idle_seconds`, which is 0 while busy. |
| `scripts/smackstation/idle-suspend.py` | Takes a snapshot of block sleep inhibitors (logind `ListInhibitors`), `serve` health, `/dev/pts` input times, and `nvidia-smi` utilization. A pure `decide()` keeps the idle clock in `CLOCK_MONOTONIC` and treats a resume as activity. Before suspending, it checks inhibitors and `serve` again. `--dry-run` decides without saving state or suspending. |
| `scripts/systemd/smackstation-idle-suspend.{service,timer}` | A root oneshot run every minute, starting 5 minutes after boot. |
| `scripts/smackstation/idle.conf`, `install-power-policy.sh` | A config template, and an idempotent sudo installer that also enables wired `wake-on-lan magic`. |
| `run-smackstation.py` | Sends magic packets to the wired and Wi-Fi MACs. |

## Verification so far (2026-12-24)

| Check | Where | Result |
|---|---|---|
| `cargo test --workspace --locked` | Smackstation | 99 passed, 0 failed. `stubborn_cancel_…` now also checks that a `/health` poll leaves `idle_seconds` unchanged, and that another request resets it. |
| `cargo clippy -p grundyoke --all-targets -D warnings` | Mac | Pass. |
| `scripts/test_idle_suspend.py` | Mac | 6 tests pass. Each signal alone keeps the box awake; a quiet period suspends it; `serve` idle time is counted once; first tick and unknown signals are handled. |
| `scripts/test_smackstation.py` | Mac | 4 tests pass, including packets for both MACs. |
| Live `/health` | Smackstation `e99c0da` | `idle_seconds` read 2, then 4 across `/health` polls. |
| Dry run as `smackman` | Smackstation | `awake: first tick since boot; serve request 5 s ago; terminal input 932 s ago`. |

## Remaining

1. The lead runs `sudo sh ~/grundycraft/grundyoke/scripts/smackstation/install-power-policy.sh`. Check that the timer is ticking in `journalctl -u smackstation-idle-suspend`, and that `ethtool enp3s0` shows `Wake-on: g`.
2. Live sleep: after 30 quiet minutes, the journal shows `suspend` and SSH stops answering.
3. Live wired wake: `run-smackstation.py` wakes the box. `/sys/class/net/enp3s0/device/power/wakeup_count` shows which interface woke it.
4. Live run protection: a run longer than the threshold is not suspended. The inhibitor shows as the reason.

Not yet built: desktop self-wake (slice 2), and scheduled wake (slice 4, with the autonomy record).
