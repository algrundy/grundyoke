# 0022 — Smackstation service, sleep during runs, and wake

- Status: **completed 2026-12-24.** Owner: development agent (Claude Code), directed by the human lead ("do the 14 follow-ups"). [Decision 0024](../../decisions/0024-smackstation-service-and-wake.md) is Proposed and awaits the lead's review. Implementation is verified below.
- Implements: 0024, the systemd and Wake-on-LAN items that [0014](../../decisions/0014-remote-wallace-execution.md) deferred. GitLab deployment stays deferred.
- Runbook: [Remote Wallace execution](../../runbooks/remote.md#run-as-a-systemd-user-service-smackstations-setup).
- Invariants: 09 and 16 (inhibitor held, released and refused are logged; the 409 busy refusal still works), 17 (verified through the launcher and the HTTP API the desktop uses), 20 (only the deferred items 0014 named; the flag is off by default), and 23 (removal is listed in 0024). The inhibitor's test gap is recorded in the [invariant map](../../invariant-checks.md).

## What changed

| Area | Change |
|---|---|
| `crates/grundyoke/src/serve.rs`, `main.rs` | `serve --inhibit-sleep-during-runs`. `SleepInhibitor` takes `systemd-inhibit --what=sleep --mode=block … cat` at the start of `supervise_run` and drops it once the slot is idle, after settlement. If the lock is refused, the server logs it and the run goes on. |
| `scripts/systemd/grundyoke-serve.service` | A user unit: `KillMode=mixed`, so a stop drains instead of cancelling; `TimeoutStopSec=360`; `Restart=on-failure`. |
| `run-smackstation.py` | `wake()` sends a magic packet to `22:63:A5:16:BE:6B` and waits up to 90 s for SSH (`--no-wake`). When the unit is installed, it starts the server with `systemctl --user start`. Otherwise it uses tmux, never both. |
| `scripts/test_smackstation.py` | Tests for the packet format, the wake wait and timeout, and the exclusive systemd and tmux paths. |

## Deployment (2026-12-24)

- The live state was snapshotted before the change as `~/.local/state/grundyoke/remote-verify.pre-0024-20261224`, a reflink copy of 9.8 GB.
- The live checkout went from `f062514` to `b6ccb5f` through `incoming`, then was rebuilt.
- The tmux `grundyoke-remote` server was stopped, and so were the `labels-serve` (4811) and `threads-serve` (4812) test servers. The unit is installed and enabled. Port 4810 now runs under systemd (main PID 331939 at install) on `qwen3:32b-8k`, with `thread_context: true`.

## Verification

| Check | Where | Result |
|---|---|---|
| `cargo test --workspace --locked` | Smackstation, Fedora 45 | 99 passed, 0 failed. |
| `cargo clippy -p grundyoke --all-targets --locked -D warnings` | Mac | Pass. |
| `python3 scripts/test_smackstation.py` | Mac | 4 tests pass. |
| `check-crate-edges.py`, `check-doc-links.py` | Mac | Pass. |
| Inhibitor, run 24 | Live 4810 | `systemd-inhibit --list` showed `grundyoke serve … sleep Wallace run 24 is active … block` during the run and nothing before or after. Journal: `run 24: sleep inhibitor held` at 13:17:09, `released` at 13:17:41. |
| Inhibitor, run 25 | Live 4810 | Held during the run (`Wallace run 25 is active`). |
| Wake | Live box | The lead suspended the box. The journal shows `PM: suspend entry (deep)` at 13:19:20, and SSH was refused from the Mac. `run-smackstation.py` sent the packet at 13:19:53 (Mac clock), and SSH answered at 13:19:58. The box journal shows `System returned from sleep` at 13:20:01 (box clock, a few seconds ahead) and WoWLAN keeping the link. The launcher then fetched the token, opened the tunnel, passed `/health`, and opened the desktop. |

Plan [0017](0017-thread-controls.md)'s live check ran on the same deployment (runs 24 and 25, thread 4).

## Not verified

- The inhibitor actually blocking GNOME's idle suspend in the middle of a run. Both runs finished in under a minute, well before the idle timeout. The lock was observed, but not a suspend attempt against it.
- Reboot behavior. The unit is enabled for `default.target`, but lingering is off, so it starts with the user's session. No reboot was performed.
- A stop or restart of the unit during an active run. The drain under `KillMode=mixed` follows 0014's tested SIGTERM path, but it was not exercised under systemd.
- Waking from a full power-off, which Wi-Fi can't do. Waking from a different network was not tried either.
