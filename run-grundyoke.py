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
                        help="Grundyoke state directory (local mode) or Electron profile root (remote mode)")
    parser.add_argument("--model", default=None,
                        help="tool-capable model (local default: qwen3:32b-8k; remote default: server's --model)")
    parser.add_argument("--allow-full-import", action="store_true",
                        help="authorize full imports requested from this window (local mode only)")
    parser.add_argument("--remote", default=None,
                        help="connect to a remote `grundyoke serve` loopback URL (e.g. http://127.0.0.1:4810 over SSH)")
    parser.add_argument("--token-file", type=Path, default=None,
                        help="path to the 0600 bearer token file for --remote")
    parser.add_argument("electron_args", nargs=argparse.REMAINDER, help=argparse.SUPPRESS)
    args = parser.parse_args()
    electron_args = args.electron_args[1:] if args.electron_args[:1] == ["--"] else args.electron_args

    env = model_environment()
    # Unset ELECTRON_RUN_AS_NODE in case the launcher is invoked from an
    # Electron-based IDE terminal, which would otherwise start Electron as Node.
    env.pop("ELECTRON_RUN_AS_NODE", None)
    state = args.state.resolve()
    state.mkdir(parents=True, exist_ok=True)

    if args.remote:
        electron = prepare_desktop(env)
        env["GRUNDYOKE_DESKTOP_REMOTE_URL"] = args.remote
        if args.token_file is not None:
            env["GRUNDYOKE_DESKTOP_REMOTE_TOKEN_FILE"] = str(args.token_file.resolve())
        elif not env.get("GRUNDYOKE_DESKTOP_REMOTE_TOKEN_FILE") and not env.get("GRUNDYOKE_DESKTOP_REMOTE_TOKEN"):
            raise RuntimeError(
                "--remote requires --token-file PATH (or GRUNDYOKE_DESKTOP_REMOTE_TOKEN_FILE)"
            )
        if args.model is not None:
            env["GRUNDYOKE_DESKTOP_MODEL"] = args.model
        else:
            env.pop("GRUNDYOKE_DESKTOP_MODEL", None)
        target_label = f"remote {args.remote}"
    else:
        binary, _ = build_grundyoke(env)
        electron = prepare_desktop(env)
        model = args.model or "qwen3:32b-8k"
        env.pop("GRUNDYOKE_DESKTOP_REMOTE_URL", None)
        env.pop("GRUNDYOKE_DESKTOP_REMOTE_TOKEN_FILE", None)
        env.pop("GRUNDYOKE_DESKTOP_REMOTE_TOKEN", None)
        env["GRUNDYOKE_DESKTOP_BINARY"] = str(binary)
        env["GRUNDYOKE_DESKTOP_STATE"] = str(state)
        env["GRUNDYOKE_DESKTOP_MODEL"] = model
        env["GRUNDYOKE_DESKTOP_FULL_IMPORT"] = "1" if args.allow_full_import else "0"
        target_label = f"{model} · {state}"

    if not any(arg == "--user-data-dir" or arg.startswith("--user-data-dir=") for arg in electron_args):
        electron_args.insert(0, f"--user-data-dir={state / 'desktop-profile'}")

    print(f"Opening Grundyoke with {target_label}", flush=True)
    return subprocess.call([str(electron), *electron_args, str(DESKTOP)], cwd=ROOT, env=env)


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, RuntimeError, subprocess.CalledProcessError) as error:
        sys.exit(f"Grundyoke launcher stopped. {error}")
    except KeyboardInterrupt:
        sys.exit(130)
