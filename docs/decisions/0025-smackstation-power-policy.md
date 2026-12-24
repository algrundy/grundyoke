# 0025 — Smackstation power policy: sleep when idle, wake on demand or on schedule

- Status: Proposed
- Date: 2026-12-24
- Decided by: pending. The lead answered the open questions and directed slices 1 and 3 on 2026-12-24 (30 minutes; a busy GPU counts; Ethernet connected). The lead set the direction the same day: the box should sleep at times rather than run always on, the desktop should be able to wake it, and later Wallace will run semi-autonomously, so there needs to be a stable middle ground.
- Subsystems: Smackstation host configuration, `grundyoke serve` (`/health`), `run-grundyoke.py` and `scripts/smackstation.py` (launcher, formerly `run-smackstation.py`), `ui/desktop` remote transport, `scripts/systemd`
- Invariants: 09, 13, 16, 20, 23, 25
- Builds on: [0014](0014-remote-wallace-execution.md), [0024](0024-smackstation-service-and-wake.md)

## Context

Facts found on 2026-12-24:

- **Nothing puts the box to sleep automatically.** It boots to `multi-user.target`. `gdm` is inactive, and there is no logind idle action and no sleep timer. Every suspend in the journal was a manual `systemctl suspend`. Without one, the box is always on.
- **Wake works.** The Wi-Fi magic packet from 0024 woke a deep suspend in about 5 s. The Ethernet port `enp3s0` (MAC `9c:6b:00:1d:8f:a7`) is unplugged, and the lead can connect it.
- **Runs are already protected.** Since 0024, an active run holds a block sleep inhibitor, so a suspend that respects inhibitors waits for it. Lingering is enabled, so `serve` runs with no login.
- **The desktop is quiet when idle.** It sends requests to `serve` only on human actions, and streams events only during a run. It does not poll.
- **logind's idle hints aren't usable here.** Ten or more of `smackman`'s logind sessions have no TTY and report "not idle", so logind's `IdleAction` would never fire.
- **The GPU idles at 21 MiB and 3.8 W.** Most of the idle draw and fan wear comes from the rest of the workstation.
- **Wallace will run on a schedule.** Semi-autonomous investigation means work must start while no human is connected, possibly while the box is asleep.

## Decision

1. **The host owns sleep. Grundyoke only reports.** A root system timer, `smackstation-idle-suspend.timer`, runs a short script every 5 minutes. It suspends with a plain `systemctl suspend`, which respects inhibitors, once all of the following have held for the configured idle period (default 30 minutes):
   - no block sleep inhibitor is held, which covers runs and anything an operator wraps in `systemd-inhibit`;
   - `serve` reports `busy: false` and `idle_seconds` of at least the threshold;
   - no SSH TTY session has had input within the threshold;
   - the GPU is at 0 % utilization.

   Each check and each decision is logged to the journal with its reason. The threshold and the checks are host configuration in `/etc/smackstation/idle.conf`, not code (invariant 25). An operator can disable the policy with `systemctl disable --now smackstation-idle-suspend.timer`, or hold the box awake with `systemd-inhibit` (invariant 13).
2. **`serve` adds `idle_seconds` to `/health`.** This is the number of seconds since the last authenticated request or the end of the last run. It is additive, read-only, and owns no power decision.
3. **Wake on demand.** The launcher's 0024 wake stays. The desktop gets the same ability in remote mode. When a request can't connect, the Electron main process sends the magic packet, waits for the tunnel, and retries once. The launcher passes the MACs through the environment. Without this, an open desktop goes stale once the box sleeps under it.
4. **Wired wake is preferred once Ethernet is connected.** The launcher and the desktop send to both MACs. NetworkManager's `wake-on-lan magic` is enabled on "Wired connection 1", and the firmware's PCIe wake setting is checked. Wired wake doesn't depend on the access point keeping the suspended card associated or on Wi-Fi rekeying. Wi-Fi stays as the fallback.
5. **Scheduled wake is reserved for autonomous Wallace.** Scheduled work will wake the box with a system timer that sets `WakeSystem=true`, which programs the RTC alarm. It then runs through `serve`, holds the run inhibitor, and lets the idle policy suspend afterwards. Who schedules runs, and under which policy, needs its own record when autonomy is designed. This record only commits to the power path it will use.

## Alternatives

- **Always on.** Simplest, and nothing to wake. The lead rejected it for wear and power cost.
- **logind `IdleAction=suspend`.** One config line, but its idle hints are wrong on this host (see Context), and it can't see `serve`'s activity.
- **`serve` suspends the host itself.** Host power isn't Grundyoke state. It would need root, and it would ignore the box's other workloads (Ollama, the OpenClaw gateway, builds). `serve` reports and the host decides.
- **An open desktop counts as activity.** A forgotten window would keep the box awake indefinitely. Desktop self-wake (decision 3) makes sleeping under an idle window cheap instead.
- **Suspend-then-hibernate.** Hibernate saves more power, but needs encrypted swap sized for RAM on a LUKS system, resumes much more slowly, and can only be woken by wired WoL from S4. Revisit if suspend power is measured and found too high.
- **A smart plug or BIOS power-on schedule.** These cut power entirely, and in-flight state is lost. A plug can't wake a suspended box. Scheduled wake through the RTC (decision 5) covers the same need.

## Consequences

- The box sleeps after 30 idle minutes. Launching the desktop, or acting in an open desktop, wakes it in seconds. A run keeps it awake until settled, and scheduled autonomous work can wake it later.
- The lead runs the sudo steps: install the timer, script and config, and enable wired WoL. An agent can't, because sudo needs a password.
- Slices, in order:
  1. `idle_seconds` in `/health`, plus the timer and script, with the 0024 launcher wake. Verify a sleep after the threshold, no sleep during a long run, no sleep with recent SSH input, and a wake by the launcher.
  2. Desktop self-wake.
  3. Wired WoL, when Ethernet is connected.
  4. Scheduled wake, with the autonomy record.
- Checks: unit tests for the script's decision function (each condition alone keeps the box awake) and for `idle_seconds`. Live evidence on Smackstation. The suspend itself can't run in CI. That gap goes in the [invariant map](../invariant-checks.md).
- Removal: disable the timer, delete the script and config, and drop `idle_seconds`. The box returns to always on.

## Lead's answers (2026-12-24)

- The idle threshold is 30 minutes.
- A busy GPU counts as activity. Today Wallace is the GPU's main user.
- Ethernet is connected (`enp3s0`, 2.5 Gb/s, `192.168.0.250`), so slice 3 ships with slice 1.

Implementation is recorded in [plan 0023](../plans/active/0023-smackstation-power-policy.md).
