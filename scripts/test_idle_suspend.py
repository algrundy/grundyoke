"""Decision tests for Smackstation's idle policy (decision 0025)."""

import runpy
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
decide = runpy.run_path(str(ROOT / "scripts" / "smackstation" / "idle-suspend.py"))["decide"]
THRESHOLD, GPU_BUSY = 1800.0, 10


def quiet(mono=10_000.0, **overrides):
    """A snapshot in which nothing is active."""
    snapshot = {
        "mono": mono, "suspended_total": 50.0, "blockers": [],
        "serve": {"busy": False, "idle_seconds": 5000}, "terminal_idle": 5000.0, "gpu": 0,
    }
    snapshot.update(overrides)
    return snapshot


IDLE_STATE = {"last_active": 10_000.0 - 2000, "suspended_total": 50.0}


class DecideTest(unittest.TestCase):
    def test_suspends_after_the_idle_period(self):
        action, state, reasons = decide(quiet(), IDLE_STATE, THRESHOLD, GPU_BUSY)
        self.assertEqual(action, "suspend", reasons)
        self.assertEqual(state["last_active"], IDLE_STATE["last_active"])

    def test_waits_inside_the_idle_period(self):
        state = {"last_active": 10_000.0 - 600, "suspended_total": 50.0}
        action, _, reasons = decide(quiet(), state, THRESHOLD, GPU_BUSY)
        self.assertEqual(action, "waiting", reasons)

    def test_each_signal_alone_keeps_the_box_awake(self):
        cases = {
            "inhibitor": quiet(blockers=[("grundyoke serve", "Wallace run 7 is active")]),
            "serve busy": quiet(serve={"busy": True, "active_run_id": 7, "idle_seconds": 0}),
            "gpu": quiet(gpu=GPU_BUSY),
            "serve request": quiet(serve={"busy": False, "idle_seconds": 60}),
            "terminal": quiet(terminal_idle=60.0),
            "resume": quiet(suspended_total=50.0 + 3600),
        }
        for name, snapshot in cases.items():
            with self.subTest(name):
                action, _, reasons = decide(snapshot, IDLE_STATE, THRESHOLD, GPU_BUSY)
                self.assertNotEqual(action, "suspend", reasons)

    def test_point_signals_reset_the_idle_clock(self):
        _, state, _ = decide(quiet(gpu=90), IDLE_STATE, THRESHOLD, GPU_BUSY)
        self.assertEqual(state["last_active"], 10_000.0)
        # One quiet minute later the box waits a full period again.
        action, _, _ = decide(quiet(mono=10_060.0), state, THRESHOLD, GPU_BUSY)
        self.assertEqual(action, "waiting")

    def test_serve_idle_is_counted_once_not_twice(self):
        # Serve last saw a request 1800 s ago and nothing else happened since:
        # the box sleeps now, not after a second period.
        snapshot = quiet(serve={"busy": False, "idle_seconds": 1800})
        action, _, reasons = decide(snapshot, IDLE_STATE, THRESHOLD, GPU_BUSY)
        self.assertEqual(action, "suspend", reasons)

    def test_first_tick_and_unknowns(self):
        action, state, _ = decide(quiet(), {}, THRESHOLD, GPU_BUSY)
        self.assertEqual(action, "awake")
        self.assertEqual(state["last_active"], 10_000.0)
        # An unreachable serve or unknown GPU neither blocks nor triggers sleep.
        snapshot = quiet(serve={"error": "connection refused"}, gpu=None, terminal_idle=None)
        action, _, reasons = decide(snapshot, IDLE_STATE, THRESHOLD, GPU_BUSY)
        self.assertEqual(action, "suspend", reasons)


if __name__ == "__main__":
    unittest.main()
