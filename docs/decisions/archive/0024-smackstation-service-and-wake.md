# 0024 — Run `serve` as a systemd user service, hold sleep during runs, and wake Smackstation over LAN

- Status: Accepted
- Date: 2026-12-24
- Decided by: the human lead, 2026-12-24 (accepted after deployment and verification). The lead directed implementation on 2026-12-24 ("do the 14 follow-ups") and chose, when asked, to block sleep only while a run is active, to deploy to the live server with a state snapshot, and to test the wake on the real box.
- Subsystems: `grundyoke serve`, `run-smackstation.py`, `scripts/systemd/grundyoke-serve.service`, Smackstation operation
- Invariants: 09, 16, 17, 20, 23
- Builds on: [0014](0014-remote-wallace-execution.md), which deferred systemd setup and Wake-on-LAN

## Context

[0014](0014-remote-wallace-execution.md) runs Wallace on Smackstation behind `grundyoke serve` on loopback, reached through an SSH tunnel. It deferred three operational pieces: a systemd unit, Wake-on-LAN, and GitLab deployment. On 2026-12-24 the box showed what that costs:

- Smackstation suspends, about six times in three days. A suspended box answers SSH with "No route to host", which blocked plan 0017's verification. A suspend during a Wallace run freezes the run in mid-inference.

  *Correction at acceptance (2026-12-24):* this record first blamed GNOME's idle suspend. That was wrong. The box boots to `multi-user.target`, and `gdm` is inactive. Every suspend in the journal was a manual `systemctl suspend` from an SSH session. The decision is unchanged. A block inhibitor makes a plain `systemctl suspend` refuse while a run is active, and an automatic idle policy would respect it too. Automatic idle sleep is proposed separately in [0025](0025-smackstation-power-policy.md).
- `serve` was started by hand or by the launcher in a tmux session. A reboot or crash leaves no server until someone starts one, and a deploy means finding and restarting that session.
- Ethernet is unplugged, and the box is on Wi-Fi. Its card supports wake on magic packet, NetworkManager already arms it (`wake-on-wlan` magic), and the connection pins a stable MAC.
- Ollama already runs as a systemd **user** unit. The `smackman` account has no passwordless sudo, and logind asks for authentication to suspend over SSH.

## Decision

1. **A systemd user unit runs `serve`.** `scripts/systemd/grundyoke-serve.service` is installed as `~/.config/systemd/user/grundyoke-serve.service`, beside Ollama's, with the same state, bind and model as the launcher. `KillMode=mixed` sends SIGTERM to `serve` alone. That keeps 0014's drain: `serve` stops admitting runs, lets the active worker finish, then cancels it and waits for CPM to settle. `TimeoutStopSec` exceeds the drain and cancel grace periods. `Restart=on-failure` brings back a crashed server, and startup recovery settles any run that the crash interrupted (0014).
2. **`serve --inhibit-sleep-during-runs`** takes a logind sleep inhibitor (`systemd-inhibit --what=sleep --mode=block`) for as long as a run occupies the slot. That covers the worker, cancellation, and settlement, and it ends when the slot is idle. The inhibitor is a child process that holds a pipe from `serve`. If `serve` dies, the pipe closes and the lock goes with it. If logind or polkit refuses the lock, the server logs the refusal and the run goes on without it. The flag is off by default, and the unit turns it on. An idle server never holds the lock, so the box still sleeps when nothing is running.
3. **`run-smackstation.py` wakes the box.** If SSH doesn't answer, the launcher broadcasts a magic packet to the pinned MAC, resends it every 10 s, and waits up to 90 s for SSH. `--no-wake` turns this off. When the unit is installed, the launcher starts the server with `systemctl --user start`. Otherwise it falls back to the tmux session it used before. It never uses both.

GitLab deployment stays deferred. Smackstation has no GitLab credentials, and the push-to-`incoming` path still works.

## Alternatives

- **A system unit with sudo.** It would start without a login session. But it needs root to install, runs outside the user's session where Ollama lives, and moves state ownership to a system account. The user unit matches how Ollama already runs. The lead enabled lingering for `smackman` on 2026-12-24, so the unit runs with no login session and starts at boot.
- **Never sleep while `serve` is up** (wrap the unit in a permanent inhibitor). No code change, but the RTX 4090 workstation would stay awake whenever the server runs, which is always. The lead preferred inhibiting only during runs.
- **Disable GNOME idle suspend.** Not applicable. The box runs no desktop session (see the correction above).
- **No inhibitor; rely on wake only.** Wake cannot thaw a run frozen in mid-inference. The model request times out, or the run fails.
- **Inhibit inside the worker.** The worker exits before CPM settles the run, so the lock would not cover settlement. `serve` owns the slot, so it owns the lock.
- **Wired Wake-on-LAN.** Ethernet is not connected. Wake-on-WLAN is already armed.
- **Expose `serve` on the LAN so a wake is the only step.** Already rejected in 0014.

## Consequences

- A launch from the Mac works against a suspended box. A run in progress keeps the box awake until it settles. A deploy is `systemctl --user restart grundyoke-serve`, which drains first.
- The inhibitor adds one helper process per active run. It is visible in `systemd-inhibit --list` with the run ID and in the journal (`grundyoke serve: run N: sleep inhibitor held` / `released` / `refused`). That covers invariants 09 and 16.
- Removal: delete the unit, the `--inhibit-sleep-during-runs` flag with its `SleepInhibitor`, and the launcher's `wake()`. The tmux fallback stays.
- Checks: `scripts/test_smackstation.py` covers the magic-packet format, the wake wait and timeout, and the exclusive systemd and tmux paths. The inhibitor and the wake were exercised on Smackstation, recorded in [plan 0022](../../plans/completed/0022-smackstation-service-and-wake.md). No automated test covers the inhibitor, because it needs logind. This gap is recorded in the [invariant map](../../invariant-checks.md).
- Wake depends on the Wi-Fi card staying associated while suspended. A full power-off cannot be woken over Wi-Fi.
