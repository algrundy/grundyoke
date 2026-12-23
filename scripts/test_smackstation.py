"""Verify the launcher selects the requested profile even on a warm server."""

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
                               check_runtime=lambda port, token: None), \
                    patch("subprocess.run"), patch("subprocess.call", return_value=0) as start:
                self.assertEqual(launcher["main"](), 0)
                self.assertEqual(start.call_args.args[0][-2:], ["--model", expected])


if __name__ == "__main__":
    unittest.main()
