#!/usr/bin/env python3
"""Suspend Smackstation after a period with no activity (decision 0025).

Run as root by smackstation-idle-suspend.timer once a minute. Each tick takes
a snapshot of the host, decides, logs one line to the journal, and suspends
only when nothing has been active for the configured idle period.

Activity, any of which keeps the box awake:
  - a block sleep inhibitor (Grundyoke runs hold one; so can `systemd-inhibit`);
  - `grundyoke serve` busy, or a client request within the idle period
    (`idle_seconds` in /health);
  - input on any pseudo-terminal (an SSH or tmux session) within the period;
  - GPU utilization at or above GPU_BUSY_PERCENT.

Point-in-time signals (inhibitor, busy, GPU) reset the idle clock kept in
STATE_FILE. Duration signals (serve, terminal input) report when they were
last active. A resume from suspend also resets the clock, so a box woken by
Wake-on-LAN gets a full idle period before it can sleep again.

Configuration: /etc/smackstation/idle.conf, KEY=VALUE lines (see DEFAULTS).
Disable with `systemctl disable --now smackstation-idle-suspend.timer`.
"""

import argparse
import glob
import json
import os
from pathlib import Path
import subprocess
import sys
import time
import urllib.request

DEFAULTS = {
    "IDLE_MINUTES": "30",
    "SERVE_URL": "http://127.0.0.1:4810",
    "SERVE_TOKEN_FILE": "/home/smackman/.local/state/grundyoke/remote-verify/serve.token",
    "GPU_BUSY_PERCENT": "10",
    "STATE_FILE": "/run/smackstation-idle/state.json",
}


def load_config(path):
    config = dict(DEFAULTS)
    if path and Path(path).is_file():
        for raw in Path(path).read_text().splitlines():
            line = raw.strip()
            if not line or line.startswith("#"):
                continue
            key, sep, value = line.partition("=")
            if not sep or key.strip() not in DEFAULTS:
                raise SystemExit(f"idle-suspend: bad config line in {path}: {raw!r}")
            config[key.strip()] = value.strip()
    return config


# ---- Snapshot ---------------------------------------------------------------

def sleep_blockers():
    """Block-mode sleep inhibitors from logind, as (who, why) pairs."""
    output = subprocess.run(
        ["busctl", "call", "--json=short", "org.freedesktop.login1", "/org/freedesktop/login1",
         "org.freedesktop.login1.Manager", "ListInhibitors"],
        capture_output=True, text=True, check=True, timeout=10,
    ).stdout
    blockers = []
    for what, who, why, mode, _uid, _pid in json.loads(output)["data"][0]:
        if mode == "block" and "sleep" in what.split(":"):
            blockers.append((who, why))
    return blockers


def serve_health(url, token_file):
    try:
        token = Path(token_file).read_text().strip()
        request = urllib.request.Request(f"{url}/health", headers={"Authorization": f"Bearer {token}"})
        with urllib.request.urlopen(request, timeout=5) as response:
            return json.loads(response.read(64 * 1024))
    except (OSError, ValueError) as error:
        return {"error": str(error)}


def terminal_idle_seconds(now_wall):
    """Seconds since the most recent input on any /dev/pts terminal, or None."""
    ages = []
    for path in glob.glob("/dev/pts/[0-9]*"):
        try:
            ages.append(max(0.0, now_wall - os.stat(path).st_atime))
        except OSError:
            pass
    return min(ages) if ages else None


def gpu_utilization():
    try:
        output = subprocess.run(
            ["nvidia-smi", "--query-gpu=utilization.gpu", "--format=csv,noheader,nounits"],
            capture_output=True, text=True, check=True, timeout=15,
        ).stdout
        return max(int(line) for line in output.split())
    except (OSError, ValueError, subprocess.SubprocessError):
        return None


def suspended_total():
    """Seconds spent suspended since boot (boot time minus monotonic time)."""
    return time.clock_gettime(time.CLOCK_BOOTTIME) - time.clock_gettime(time.CLOCK_MONOTONIC)


# ---- Decision (pure) ---------------------------------------------------------

def decide(snapshot, state, threshold, gpu_busy):
    """Returns (action, new_state, reasons).

    action is "awake", "waiting" or "suspend". Times in `snapshot["mono"]` and
    `state` are CLOCK_MONOTONIC seconds, which stop while suspended.
    """
    now = snapshot["mono"]
    reasons = []
    point_active = False
    last_active = state.get("last_active")

    # A resume since the last tick counts as activity.
    if state.get("suspended_total") is not None and snapshot["suspended_total"] > state["suspended_total"] + 1:
        reasons.append("resumed from suspend")
        point_active = True
    if last_active is None:
        reasons.append("first tick since boot")
        point_active = True

    for who, why in snapshot["blockers"]:
        reasons.append(f"sleep inhibitor held by {who}: {why}")
        point_active = True

    serve = snapshot["serve"]
    if "error" in serve:
        reasons.append(f"serve unreachable ({serve['error']}); not counted")
    elif serve.get("busy"):
        reasons.append(f"serve busy (run {serve.get('active_run_id')})")
        point_active = True

    gpu = snapshot["gpu"]
    if gpu is None:
        reasons.append("GPU utilization unknown; not counted")
    elif gpu >= gpu_busy:
        reasons.append(f"GPU at {gpu}%")
        point_active = True

    if point_active:
        last_active = now
    candidates = [last_active]
    serve_idle = serve.get("idle_seconds") if "error" not in serve else None
    if isinstance(serve_idle, (int, float)):
        candidates.append(now - serve_idle)
        if serve_idle < threshold:
            reasons.append(f"serve request {int(serve_idle)} s ago")
    terminal_idle = snapshot["terminal_idle"]
    if terminal_idle is not None:
        candidates.append(now - terminal_idle)
        if terminal_idle < threshold:
            reasons.append(f"terminal input {int(terminal_idle)} s ago")
    idle_since = max(candidates)
    idle_for = now - idle_since

    new_state = {"last_active": last_active, "suspended_total": snapshot["suspended_total"]}
    if point_active:
        return "awake", new_state, reasons
    if idle_for >= threshold:
        return "suspend", new_state, reasons + [f"idle for {int(idle_for)} s"]
    return "waiting", new_state, reasons + [f"idle for {int(idle_for)} of {int(threshold)} s"]


# ---- Main ------------------------------------------------------------------

def snapshot(config):
    return {
        "mono": time.clock_gettime(time.CLOCK_MONOTONIC),
        "suspended_total": suspended_total(),
        "blockers": sleep_blockers(),
        "serve": serve_health(config["SERVE_URL"], config["SERVE_TOKEN_FILE"]),
        "terminal_idle": terminal_idle_seconds(time.time()),
        "gpu": gpu_utilization(),
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--config", default="/etc/smackstation/idle.conf")
    parser.add_argument("--dry-run", action="store_true",
                        help="print the decision without saving state or suspending")
    args = parser.parse_args()
    config = load_config(args.config)
    threshold = float(config["IDLE_MINUTES"]) * 60
    gpu_busy = int(config["GPU_BUSY_PERCENT"])
    state_file = Path(config["STATE_FILE"])
    try:
        state = json.loads(state_file.read_text())
    except (OSError, ValueError):
        state = {}

    action, new_state, reasons = decide(snapshot(config), state, threshold, gpu_busy)
    print(f"idle-suspend: {action}: " + "; ".join(reasons), flush=True)
    if args.dry_run:
        return 0
    state_file.parent.mkdir(parents=True, exist_ok=True)
    state_file.write_text(json.dumps(new_state))
    if action != "suspend":
        return 0

    # Re-check the point signals right before suspending: a run may have just
    # started. Root's suspend is not refused by inhibitors, so this check is
    # what protects a run.
    if sleep_blockers() or serve_health(config["SERVE_URL"], config["SERVE_TOKEN_FILE"]).get("busy"):
        print("idle-suspend: awake: activity began during the decision", flush=True)
        return 0
    print("idle-suspend: suspending now", flush=True)
    return subprocess.run(["systemctl", "suspend"], check=False).returncode


if __name__ == "__main__":
    sys.exit(main())
