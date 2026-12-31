"""Desktop launcher tests: run-grundyoke.py and its Smackstation session."""

import contextlib
import itertools
import runpy
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))
from scripts import smackstation  # noqa: E402

LAUNCHER = runpy.run_path(str(ROOT / "run-grundyoke.py"), run_name="launcher")


def run_launcher(argv):
    """Runs main() with Electron, the build and the session replaced by fakes."""
    calls = {}

    @contextlib.contextmanager
    def session(wake_enabled=True, pull_model=None):
        calls["session"] = {"wake_enabled": wake_enabled, "pull_model": pull_model}
        env = {"GRUNDYOKE_DESKTOP_WAKE_HOST": "192.168.0.73"} if wake_enabled else {}
        yield "http://127.0.0.1:5555", "/tmp/token", env

    def remote(env, electron_args, state, url, token_file, model):
        calls["remote"] = {"url": url, "token_file": token_file, "model": model, "env": dict(env)}
        return 0

    def local(env, electron_args, state, model, allow_full_import):
        calls["local"] = {"model": model, "full": allow_full_import}
        return 0

    globals_ = LAUNCHER["main"].__globals__
    with patch.object(smackstation, "session", session), \
            patch.dict(globals_, launch_remote=remote, launch_local=local), \
            patch("pathlib.Path.mkdir"):
        assert LAUNCHER["main"](argv) == 0
    return calls


class LauncherTest(unittest.TestCase):
    def test_default_opens_smackstation_with_the_new_thread_model(self):
        for argv, expected in [([], "qwen3:32b-16k"), (["--model", "other"], "other")]:
            with self.subTest(argv=argv):
                calls = run_launcher(argv)
                self.assertNotIn("local", calls)
                self.assertEqual(calls["remote"]["url"], "http://127.0.0.1:5555")
                self.assertEqual(calls["remote"]["model"], expected)
                self.assertEqual(calls["session"], {"wake_enabled": True, "pull_model": None})
                self.assertEqual(calls["remote"]["env"]["GRUNDYOKE_DESKTOP_WAKE_HOST"], "192.168.0.73")

    def test_modes_and_flags(self):
        calls = run_launcher(["--local", "--allow-full-import"])
        self.assertEqual(calls["local"], {"model": None, "full": True})
        self.assertNotIn("session", calls)
        calls = run_launcher(["--remote", "http://127.0.0.1:4810", "--token-file", "t"])
        self.assertEqual(calls["remote"]["model"], None)
        self.assertNotIn("session", calls)
        calls = run_launcher(["--no-wake", "--model", "m", "--pull"])
        self.assertEqual(calls["session"], {"wake_enabled": False, "pull_model": "m"})
        self.assertNotIn("GRUNDYOKE_DESKTOP_WAKE_HOST", calls["remote"]["env"])
        for bad in (["--allow-full-import"], ["--local", "--pull", "--model", "m"], ["--pull"],
                    ["--token-file", "t"], ["--local", "--remote", "x"], ["--model", "-x"]):
            with self.subTest(bad=bad), self.assertRaises(SystemExit), \
                    patch("sys.stderr"):
                LAUNCHER["parse_args"](bad)

    def test_server_preparation_checks_but_never_starts_the_service(self):
        """Runs the remote script against stand-in systemctl and curl."""
        cases = [(True, True, "Krita mode"), (False, True, None), (False, False, "not answering")]
        for comfy_active, listening, refusal in cases:
            with self.subTest(comfy=comfy_active, listening=listening), \
                    tempfile.TemporaryDirectory() as home:
                log = Path(home) / "systemctl.log"
                stubs = {
                    "systemctl": f'echo "$*" >> "{log}"\n'
                                 f'case "$*" in *is-active*) exit {0 if comfy_active else 3};; esac',
                    "curl": f"exit {0 if listening else 7}",
                    "sleep": "exit 0",
                }
                for name, body in stubs.items():
                    stub = Path(home) / name
                    stub.write_text(f"#!/bin/sh\n{body}\n")
                    stub.chmod(0o755)
                result = subprocess.run(
                    ["/bin/sh", "-c", smackstation.PREPARE_SERVER], capture_output=True, text=True,
                    env={"HOME": home, "PATH": f"{home}:/usr/bin:/bin"})
                self.assertEqual(result.returncode == 0, refusal is None, result.stderr)
                if refusal:
                    self.assertIn(refusal, result.stderr)
                self.assertNotIn(" start ", log.read_text())

    def test_token_is_read_from_a_private_file(self):
        with tempfile.TemporaryDirectory() as home:
            path = Path(home) / "token"
            with self.assertRaisesRegex(RuntimeError, "fetch-smackstation-token"):
                smackstation.read_token(path)
            path.write_text("t" * 40 + "\n")
            path.chmod(0o644)
            with self.assertRaisesRegex(RuntimeError, "chmod 600"):
                smackstation.read_token(path)
            path.chmod(0o600)
            self.assertEqual(smackstation.read_token(path), b"t" * 40)
            path.write_text("not a token")
            with self.assertRaisesRegex(RuntimeError, "does not hold"):
                smackstation.read_token(path)

    def test_magic_packet(self):
        sent = []

        class Socket:
            def __init__(self, *args): pass
            def __enter__(self): return self
            def __exit__(self, *args): return False
            def setsockopt(self, *args): pass
            def sendto(self, payload, address): sent.append((payload, address))

        with patch("socket.socket", Socket):
            smackstation.send_magic_packet()
        payloads = {payload for payload, _ in sent}
        for mac in ("9C6B001D8FA7", "2263A516BE6B"):
            self.assertIn(b"\xff" * 6 + bytes.fromhex(mac) * 16, payloads)
        self.assertTrue(all(len(payload) == 102 for payload in payloads))
        self.assertIn(("192.168.0.255", 9), [address for _, address in sent])

    def test_wake_waits_for_ssh(self):
        answers = iter([False, False, True])
        packets = []
        with patch.object(smackstation, "reachable", lambda timeout=3.0: next(answers)), \
                patch.object(smackstation, "send_magic_packet", lambda: packets.append(1)), \
                patch("time.sleep"):
            smackstation.wake(timeout=30)
        self.assertEqual(len(packets), 1)
        with patch.object(smackstation, "reachable", lambda timeout=3.0: False), \
                patch.object(smackstation, "send_magic_packet", lambda: None), patch("time.sleep"), \
                patch("time.monotonic", side_effect=itertools.count(0, 2)):
            with self.assertRaises(RuntimeError):
                smackstation.wake(timeout=5)

    def test_keep_tunnel_reopens_only_when_the_box_is_back(self):
        opened = []

        class Stop:
            """Lets the loop run `ticks` times."""
            def __init__(self, ticks): self.ticks = ticks
            def wait(self, interval):
                self.ticks -= 1
                return self.ticks < 0

        def run(alive, back, ticks):
            with patch.object(smackstation, "tunnel_alive", lambda control: alive), \
                    patch.object(smackstation, "reachable", lambda timeout=3.0: back), \
                    patch.object(smackstation, "open_tunnel", lambda control, port: opened.append(port)):
                smackstation.keep_tunnel("sock", 4321, Stop(ticks))

        run(alive=False, back=False, ticks=3)   # asleep: nothing opened, nothing woken
        self.assertEqual(opened, [])
        run(alive=False, back=True, ticks=1)    # back: reopened on the same port
        self.assertEqual(opened, [4321])
        run(alive=True, back=True, ticks=2)     # alive: left alone
        self.assertEqual(opened, [4321])


if __name__ == "__main__":
    unittest.main()
