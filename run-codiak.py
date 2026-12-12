#!/usr/bin/env python3
"""Open the live Codiak desktop (Electron) with the local Codiak runtime."""

import argparse
from pathlib import Path
import shutil
import subprocess
import sys

from scripts.local_runtime import ROOT, build_codiak, model_environment

DESKTOP = ROOT / "ui" / "desktop"


def prepare_desktop():
    """Installs the desktop's locked dependencies if needed and builds it."""
    node, npm = shutil.which("node"), shutil.which("npm")
    if node is None or npm is None:
        raise RuntimeError("Node.js and npm must be on PATH")
    lock = DESKTOP / "package-lock.json"
    installed = DESKTOP / "node_modules" / ".package-lock.json"
    if not installed.is_file() or installed.stat().st_mtime < lock.stat().st_mtime:
        print("Installing desktop dependencies", flush=True)
        subprocess.run([npm, "ci", "--no-audit", "--no-fund"], cwd=DESKTOP, check=True)
    # npm does not run dependency install scripts by default, so fetch
    # Electron's binary with its own installer when it is missing.
    electron = DESKTOP / "node_modules" / "electron"
    if not (electron / "path.txt").is_file():
        print("Fetching Electron", flush=True)
        subprocess.run([node, "install.js"], cwd=electron, check=True)
    print("Building the desktop", flush=True)
    subprocess.run([npm, "run", "--silent", "build"], cwd=DESKTOP, check=True,
                   stdout=subprocess.DEVNULL)
    return DESKTOP / "node_modules" / ".bin" / "electron"


def main():
    parser = argparse.ArgumentParser(
        description=__doc__,
        epilog="Arguments after -- are passed to Electron.",
    )
    parser.add_argument("--state", type=Path, default=ROOT / ".codiak",
                        help="Codiak state directory (default: .codiak in this checkout)")
    parser.add_argument("--model", default="qwen3.5:9b", help="tool-capable model (default: qwen3.5:9b)")
    parser.add_argument("--allow-full-import", action="store_true",
                        help="authorize full imports requested from this window")
    parser.add_argument("electron_args", nargs=argparse.REMAINDER, help=argparse.SUPPRESS)
    args = parser.parse_args()
    electron_args = args.electron_args[1:] if args.electron_args[:1] == ["--"] else args.electron_args

    env = model_environment()
    binary, _ = build_codiak(env)
    electron = prepare_desktop()
    state = args.state.resolve()
    state.mkdir(parents=True, exist_ok=True)
    env["CODIAK_DESKTOP_BINARY"] = str(binary)
    env["CODIAK_DESKTOP_STATE"] = str(state)
    env["CODIAK_DESKTOP_MODEL"] = args.model
    env["CODIAK_DESKTOP_FULL_IMPORT"] = "1" if args.allow_full_import else "0"

    print(f"Opening Codiak with {args.model} · {state}", flush=True)
    return subprocess.call([str(electron), str(DESKTOP), *electron_args], cwd=ROOT, env=env)


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, RuntimeError, subprocess.CalledProcessError) as error:
        sys.exit(f"Codiak launcher stopped. {error}")
    except KeyboardInterrupt:
        sys.exit(130)
