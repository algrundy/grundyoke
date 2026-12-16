#!/usr/bin/env python3
"""Open the live Grundyoke desktop (Electron) with the local Grundyoke runtime."""

import argparse
import os
from pathlib import Path
import shutil
import subprocess
import sys

from scripts.local_runtime import ROOT, build_grundyoke, default_state_path, model_environment

DESKTOP = ROOT / "ui" / "desktop"


def prepare_desktop(env):
    """Installs the desktop's locked dependencies if needed and builds it."""
    node, npm = shutil.which("node"), shutil.which("npm")
    if node is None or npm is None:
        raise RuntimeError("Node.js and npm must be on PATH")
    lock = DESKTOP / "package-lock.json"
    modules = DESKTOP / "node_modules"
    installed = modules / ".package-lock.json"
    if (not installed.is_file() or installed.stat().st_mtime < lock.stat().st_mtime
            or not (modules / "electron" / "package.json").is_file()
            or not (modules / ".bin" / "vite").is_file()):
        print("Installing desktop dependencies", flush=True)
        subprocess.run([npm, "ci", "--no-audit", "--no-fund"], cwd=DESKTOP, env=env, check=True)

    # Electron's package finds the platform executable and downloads it if needed.
    # It can print installation progress before Node prints the resolved path.
    resolved = subprocess.check_output([node, "-p", "require('electron')"],
                                       cwd=DESKTOP, env=env, text=True)
    *progress, executable = resolved.rstrip("\n").split("\n")
    for line in progress:
        print(line, flush=True)
    electron = DESKTOP / executable
    if not electron.is_file() or not os.access(electron, os.X_OK):
        raise RuntimeError(f"Electron executable is missing or cannot run at {electron}")

    print("Building the desktop", flush=True)
    subprocess.run([npm, "run", "--silent", "build"], cwd=DESKTOP, env=env, check=True)
    return electron


def main():
    parser = argparse.ArgumentParser(
        description=__doc__,
        epilog="Arguments after -- are passed to Electron.",
    )
    parser.add_argument("--state", type=Path, default=default_state_path(),
                        help="Grundyoke state directory (default: .grundyoke or existing .codiak in this checkout)")
    parser.add_argument("--model", default="qwen3.5:9b", help="tool-capable model (default: qwen3.5:9b)")
    parser.add_argument("--allow-full-import", action="store_true",
                        help="authorize full imports requested from this window")
    parser.add_argument("electron_args", nargs=argparse.REMAINDER, help=argparse.SUPPRESS)
    args = parser.parse_args()
    electron_args = args.electron_args[1:] if args.electron_args[:1] == ["--"] else args.electron_args

    env = model_environment()
    binary, _ = build_grundyoke(env)
    electron = prepare_desktop(env)
    state = args.state.resolve()
    state.mkdir(parents=True, exist_ok=True)
    env["GRUNDYOKE_DESKTOP_BINARY"] = str(binary)
    env["GRUNDYOKE_DESKTOP_STATE"] = str(state)
    env["GRUNDYOKE_DESKTOP_MODEL"] = args.model
    env["GRUNDYOKE_DESKTOP_FULL_IMPORT"] = "1" if args.allow_full_import else "0"

    if not any(arg == "--user-data-dir" or arg.startswith("--user-data-dir=") for arg in electron_args):
        electron_args.insert(0, f"--user-data-dir={state / 'desktop-profile'}")

    print(f"Opening Grundyoke with {args.model} · {state}", flush=True)
    return subprocess.call([str(electron), *electron_args, str(DESKTOP)], cwd=ROOT, env=env)


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, RuntimeError, subprocess.CalledProcessError) as error:
        sys.exit(f"Grundyoke launcher stopped. {error}")
    except KeyboardInterrupt:
        sys.exit(130)
