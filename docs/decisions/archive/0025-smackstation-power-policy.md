# 0025 — Smackstation power policy: an opt-in sleep policy for a local Linux development box

- Status: Accepted
- Date: 2026-12-24
- Decided by: the human lead, 2026-12-24 ("0025 looks solid"), after the revision below. The lead set the direction on 2026-12-24: the box should sleep at times rather than run always on, and the desktop should be able to wake it. The lead answered the open questions and directed slices 1 and 3 the same day (30 minutes; a busy GPU counts; Ethernet connected), and slice 2 after reporting that a prompt wouldn't wake the box.
- Revised: 2026-12-24, at the lead's direction, before acceptance. The record is now scoped to one opt-in setup for a local Linux development box, not a Grundyoke feature for every host. Scheduled wake is dropped. Hibernate and a smart plug are declined.
- Subsystems: Smackstation host configuration (`scripts/smackstation/`, `scripts/systemd/`), `grundyoke serve` (`/health`), `run-grundyoke.py` and `scripts/smackstation.py` (launcher), `ui/desktop` remote transport
- Invariants: 09, 13, 16, 20, 23, 25
- Builds on: [0014](0014-remote-wallace-execution.md), [0024](0024-smackstation-service-and-wake.md)

## Scope

This record is about **one kind of host: a personal Linux workstation that runs Wallace for local development**, which today means Smackstation (Fedora, systemd, NetworkManager, an NVIDIA GPU). It records how that box sleeps and wakes, so the lead understands it and anyone else with a similar box can copy it.

It isn't a general Grundyoke capability:

- **Everything is opt-in.** Grundyoke runs the same way when none of it is installed: always on, in the cloud, or on a laptop. A cloud host doesn't need to sleep and installs nothing from here.
- **Linux with systemd only.** There is no promise to support macOS, Windows, other init systems, or other wake methods. If this becomes too specific to maintain, removing it costs little (see Consequences).
- **Grundyoke's part is small and generic.** It's the `serve --inhibit-sleep-during-runs` flag from 0024, which is off by default, and `idle_seconds` in `/health`. Both mean the same thing on any host. The host decides everything else.

## Context

Facts found on 2026-12-24:

- **Nothing put the box to sleep automatically.** It boots to `multi-user.target` and `gdm` is inactive. There was no logind idle action and no sleep timer. Every suspend in the journal was a manual `systemctl suspend`.
- **Wake works.** The Wi-Fi magic packet from 0024 woke a deep suspend in about 5 s. The lead then connected Ethernet (`enp3s0`, 2.5 Gb/s).
- **Runs are already protected.** Since 0024, an active run holds a block sleep inhibitor. Lingering is enabled, so `serve` runs with no login.
- **The desktop is quiet when idle.** It sends requests to `serve` only on human actions, and streams events only during a run. It does not poll.
- **logind's idle hints aren't usable here.** Ten or more of `smackman`'s logind sessions have no TTY and report "not idle", so logind's `IdleAction` would never fire.
- **Wallace is probabilistic.** A run can't say in advance how long it needs, so a fixed working window would cut off runs that are still making progress.

## Decision

1. **The host owns sleep. Grundyoke only reports.** A root system timer, `smackstation-idle-suspend.timer`, runs a short script every minute. The script suspends once all of the following have held for the configured idle period (default 30 minutes):
   - no block sleep inhibitor is held, which covers runs and anything an operator wraps in `systemd-inhibit`;
   - `serve` reports `busy: false` and `idle_seconds` of at least the threshold;
   - no SSH TTY session has had input within the threshold;
   - GPU utilization is below the busy level (default 10 %).

   Root's `systemctl suspend` doesn't wait for inhibitors, so the script checks inhibitors and `serve` again right before it suspends. Each decision is logged to the journal with its reasons. The threshold and the busy level are host configuration in `/etc/smackstation/idle.conf`, not code (invariant 25). An operator can disable the policy with `systemctl disable --now smackstation-idle-suspend.timer`, or hold the box awake with `systemd-inhibit` (invariant 13).
2. **Suspend only.** Suspend to RAM is enough. There is no hibernate and no power cut.
3. **`serve` adds `idle_seconds` to `/health`.** This is the number of seconds since the last authenticated request other than `/health`, or since the end of the last run. It reads 0 while a run is active. It is additive and read-only, and makes no power decision.
4. **Wake on demand, over the wire or Wi-Fi.** The launcher and the desktop send magic packets to both the wired and the Wi-Fi MAC. NetworkManager's `wake-on-lan magic` is enabled on the wired connection, and the Wi-Fi WoWLAN setting stays from 0024. In remote mode, when a request can't connect and the host doesn't answer on SSH, the desktop's main process wakes the box, waits for the tunnel, and sends the request once more. The wake settings reach the desktop through environment variables, and the desktop never wakes anything when they're unset.
5. **Runs are never cut off for power.** A run keeps the box awake for as long as it runs, however long that is. There are no working hours and no wall-clock limit from the power policy. The operator ends a run with the desktop's **Cancel**, which lets the worker stop and records the run as `cancelled`, or stops `serve`, which drains and then cancels (both from [0014](0014-remote-wallace-execution.md)).
6. **No scheduled wake.** Nothing wakes the box on a timer. When autonomous Wallace is designed, its record decides how work starts and whether it needs a wake. Until then, work starts from the desktop or the launcher, and both can wake the box.

## Alternatives

- **Always on.** Simplest, with nothing to wake. The lead declined it for this box because of wear and power cost. It stays the right choice for a host that should never sleep, and it needs no setup.
- **logind `IdleAction=suspend`.** One config line, but its idle hints are wrong on this host (see Context), and it can't see `serve`'s activity.
- **`serve` suspends the host itself.** Host power isn't Grundyoke state. It would need root, it would tie Grundyoke to one platform's power API, and it would ignore the box's other workloads (Ollama, the OpenClaw gateway, builds).
- **A cross-platform power module in Grundyoke.** It would make Grundyoke responsible for sleep on every host. The lead declined that work, because the need is one box's.
- **An open desktop counts as activity.** A forgotten window would keep the box awake indefinitely. Desktop self-wake (decision 4) makes sleeping under an idle window cheap instead.
- **Suspend-then-hibernate.** Declined by the lead, because suspend is enough. Hibernate would also need encrypted swap sized for RAM on a LUKS system, and it resumes slowly.
- **A smart plug or BIOS power-on schedule.** Declined by the lead. They cut power, so in-flight state is lost, and a plug can't wake a suspended box.
- **Scheduled RTC wake (`WakeSystem=true`), or working hours for autonomous runs.** Dropped from an earlier draft of this record. A schedule would either wake the box with no work to do or cut off a run that was still making progress (see Context). Autonomy will get its own record.

## Consequences

- The box sleeps after 30 idle minutes. Launching the desktop, or acting in an open desktop, wakes it in seconds. A run keeps it awake until it settles.
- **Setup is opt-in, and the lead runs the sudo steps.** `scripts/smackstation/install-power-policy.sh` installs the timer, script and config, and enables wired WoL. An agent can't, because sudo needs a password. The [install runbook](../../runbooks/install.md) treats it as optional.
- **The launcher's default host is the lead's box.** `./run-grundyoke.py` with no options connects to Smackstation, whose address and MACs are constants in `scripts/smackstation.py`. A contributor without that box uses `--local` or `--remote URL`, which don't touch it. Moving the host to local configuration waits until a second such box exists.
- Slices:
  1. `idle_seconds` in `/health`, plus the timer and script, with the 0024 launcher wake.
  2. Desktop self-wake.
  3. Wired WoL.

  All three are built and verified live in [plan 0023](../../plans/backlog/0023-smackstation-power-policy.md). There is no fourth slice.
- Checks: unit tests for the script's decision function (each signal alone keeps the box awake), for `idle_seconds`, and for the desktop's wake. The rest is live evidence on Smackstation. The suspend itself can't run in CI, and that gap is in the [invariant map](../../invariant-checks.md).
- Removal: disable the timer, delete the script, units and config, and drop the wake settings from the launcher. The box returns to always on. Grundyoke itself only loses `idle_seconds`, which can stay, since it's harmless.

## Lead's answers (2026-12-24)

- The idle threshold is 30 minutes.
- A busy GPU counts as activity. Today Wallace is the GPU's main user.
- Ethernet is connected (`enp3s0`, 2.5 Gb/s, `192.168.0.250`), so slice 3 shipped with slice 1.
- The idle action is suspend. Hibernate and a smart plug aren't needed. Wired and wireless wake are both good.
- This is a local development box setup, Linux only, and opt-in. Someone may run Grundyoke always on, or in the cloud.
- No scheduled wake for now. Wallace is probabilistic, so its working time shouldn't be fenced in. A run should run as long as it needs, as long as the lead can terminate it gracefully.
