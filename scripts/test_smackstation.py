"""Verify the launcher selects the requested profile even on a warm server."""

import itertools
import runpy
import unittest
from pathlib import Path
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[1]


class LauncherTest(unittest.TestCase):
    def test_new_thread_model(self):
        launcher = runpy.run_path(str(ROOT / "run-smackstation.py"))
        self.assertIn("--model qwen3:32b-8k", launcher["PREPARE_SERVER"])
        for options, expected in [([], "qwen3:32b-8k"), (["--model", "other"], "other")]:
            with self.subTest(options=options), patch("sys.argv", ["launcher", *options]), \
                    patch.dict(launcher["main"].__globals__, fetch_token=lambda: b"test",
                               check_runtime=lambda port, token: None, wake=lambda: None,
                               keep_tunnel=lambda *args: None), \
                    patch("subprocess.run"), patch("subprocess.call", return_value=0) as start:
                self.assertEqual(launcher["main"](), 0)
                self.assertEqual(start.call_args.args[0][-2:], ["--model", expected])
                env = start.call_args.kwargs["env"]
                self.assertEqual(env["GRUNDYOKE_DESKTOP_WAKE_HOST"], "192.168.0.73")
                self.assertEqual(env["GRUNDYOKE_DESKTOP_WAKE_MACS"], "9C:6B:00:1D:8F:A7,22:63:A5:16:BE:6B")

    def test_managed_server_skips_tmux(self):
        prepare = runpy.run_path(str(ROOT / "run-smackstation.py"))["PREPARE_SERVER"]
        self.assertIn("systemctl --user start grundyoke-serve.service", prepare)
        self.assertIn('if ! listening && [ "$managed" = 0 ]; then', prepare)

    def test_magic_packet(self):
        launcher = runpy.run_path(str(ROOT / "run-smackstation.py"))
        sent = []

        class Socket:
            def __init__(self, *args): pass
            def __enter__(self): return self
            def __exit__(self, *args): return False
            def setsockopt(self, *args): pass
            def sendto(self, payload, address): sent.append((payload, address))

        with patch("socket.socket", Socket):
            launcher["send_magic_packet"]()
        payloads = {payload for payload, _ in sent}
        for mac in ("9C6B001D8FA7", "2263A516BE6B"):
            self.assertIn(b"\xff" * 6 + bytes.fromhex(mac) * 16, payloads)
        self.assertTrue(all(len(payload) == 102 for payload in payloads))
        self.assertIn(("192.168.0.255", 9), [address for _, address in sent])

    def test_wake_waits_for_ssh(self):
        launcher = runpy.run_path(str(ROOT / "run-smackstation.py"))
        answers = iter([False, False, True])
        packets = []
        globals_ = launcher["wake"].__globals__
        with patch.dict(globals_, reachable=lambda timeout=3.0: next(answers),
                        send_magic_packet=lambda: packets.append(1)), patch("time.sleep"):
            launcher["wake"](timeout=30)
        self.assertEqual(len(packets), 1)
        with patch.dict(globals_, reachable=lambda timeout=3.0: False,
                        send_magic_packet=lambda: None), patch("time.sleep"), \
                patch("time.monotonic", side_effect=itertools.count(0, 2)):
            with self.assertRaises(RuntimeError):
                launcher["wake"](timeout=5)

    def test_keep_tunnel_reopens_only_when_the_box_is_back(self):
        launcher = runpy.run_path(str(ROOT / "run-smackstation.py"))
        globals_ = launcher["keep_tunnel"].__globals__
        opened = []

        class Stop:
            """Lets the loop run `ticks` times."""
            def __init__(self, ticks): self.ticks = ticks
            def wait(self, interval):
                self.ticks -= 1
                return self.ticks < 0

        # Tunnel down and the box asleep: nothing is opened, nothing is woken.
        with patch.dict(globals_, tunnel_alive=lambda control: False, reachable=lambda timeout=3.0: False,
                        open_tunnel=lambda control, port: opened.append(port)):
            launcher["keep_tunnel"]("sock", 4321, Stop(3))
        self.assertEqual(opened, [])
        # Tunnel down and the box back: reopened on the same local port.
        with patch.dict(globals_, tunnel_alive=lambda control: False, reachable=lambda timeout=3.0: True,
                        open_tunnel=lambda control, port: opened.append(port)):
            launcher["keep_tunnel"]("sock", 4321, Stop(1))
        self.assertEqual(opened, [4321])
        # Tunnel alive: left alone.
        with patch.dict(globals_, tunnel_alive=lambda control: True, reachable=lambda timeout=3.0: True,
                        open_tunnel=lambda control, port: opened.append(port)):
            launcher["keep_tunnel"]("sock", 4321, Stop(2))
        self.assertEqual(opened, [4321])


if __name__ == "__main__":
    unittest.main()
