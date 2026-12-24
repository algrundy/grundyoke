#!/usr/bin/env python3
"""Open the Grundyoke desktop (Electron).

By default the desktop runs against Wallace on Smackstation: it wakes the box
if needed, starts `grundyoke serve` there, and tunnels to it over SSH.
--local runs the Grundyoke runtime on this machine instead, and --remote URL
connects to another `grundyoke serve` you have already tunnelled to.
"""

import argparse
import http.client
import os
from pathlib import Path
import shlex
import shutil
import subprocess
import sys

from scripts import smackstation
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


def parse_args(argv=None):
    parser = argparse.ArgumentParser(
        description=__doc__,
        formatter_class=argparse.RawDescriptionHelpFormatter,
        epilog="Arguments after -- are passed to Electron.",
    )
    target = parser.add_mutually_exclusive_group()
    target.add_argument("--local", action="store_true",
                        help="run the Grundyoke runtime on this machine instead of Smackstation")
    target.add_argument("--remote", metavar="URL", default=None,
                        help="connect to a `grundyoke serve` loopback URL you have tunnelled yourself")
    parser.add_argument("--model", metavar="TAG", default=None,
                        help=f"model for new threads (default: {smackstation.DEFAULT_MODEL}; "
                             "with --remote, the server's default)")
    parser.add_argument("--state", type=Path, default=default_state_path(),
                        help="state directory (--local) or Electron profile root (otherwise)")
    parser.add_argument("--token-file", type=Path, default=None,
                        help="0600 bearer token file for --remote")
    parser.add_argument("--allow-full-import", action="store_true",
                        help="authorize full imports requested from this window (--local only)")
    parser.add_argument("--pull", action="store_true",
                        help="pull --model on Smackstation before opening (Smackstation only)")
    parser.add_argument("--no-wake", action="store_true",
                        help="never send Wake-on-LAN to Smackstation (Smackstation only)")
    parser.add_argument("electron_args", nargs=argparse.REMAINDER, help=argparse.SUPPRESS)
    args = parser.parse_args(argv)
    on_smackstation = not args.local and not args.remote
    if args.model is not None and not smackstation.valid_model(args.model):
        parser.error("--model must be a printable model tag without spaces or a leading hyphen")
    if args.allow_full_import and not args.local:
        parser.error("--allow-full-import needs --local; a server grants it with its own flag")
    if args.token_file is not None and not args.remote:
        parser.error("--token-file needs --remote")
    if (args.pull or args.no_wake) and not on_smackstation:
        parser.error("--pull and --no-wake apply to Smackstation only")
    if args.pull and args.model is None:
        parser.error("--pull requires --model TAG")
    args.electron_args = args.electron_args[1:] if args.electron_args[:1] == ["--"] else args.electron_args
    return args


def launch_remote(env, electron_args, state, url, token_file, model):
    electron = prepare_desktop(env)
    env["GRUNDYOKE_DESKTOP_REMOTE_URL"] = url
    if token_file is not None:
        env["GRUNDYOKE_DESKTOP_REMOTE_TOKEN_FILE"] = str(Path(token_file).resolve())
    elif not env.get("GRUNDYOKE_DESKTOP_REMOTE_TOKEN_FILE") and not env.get("GRUNDYOKE_DESKTOP_REMOTE_TOKEN"):
        raise RuntimeError("--remote requires --token-file PATH (or GRUNDYOKE_DESKTOP_REMOTE_TOKEN_FILE)")
    if model is not None:
        env["GRUNDYOKE_DESKTOP_MODEL"] = model
    else:
        env.pop("GRUNDYOKE_DESKTOP_MODEL", None)
    return open_electron(electron, electron_args, state, env, f"remote {url}")


def launch_local(env, electron_args, state, model, allow_full_import):
    binary, _ = build_grundyoke(env)
    electron = prepare_desktop(env)
    model = model or smackstation.DEFAULT_MODEL
    for name in ("GRUNDYOKE_DESKTOP_REMOTE_URL", "GRUNDYOKE_DESKTOP_REMOTE_TOKEN_FILE",
                 "GRUNDYOKE_DESKTOP_REMOTE_TOKEN", "GRUNDYOKE_DESKTOP_WAKE_HOST", "GRUNDYOKE_DESKTOP_WAKE_MACS"):
        env.pop(name, None)
    env["GRUNDYOKE_DESKTOP_BINARY"] = str(binary)
    env["GRUNDYOKE_DESKTOP_STATE"] = str(state)
    env["GRUNDYOKE_DESKTOP_MODEL"] = model
    env["GRUNDYOKE_DESKTOP_FULL_IMPORT"] = "1" if allow_full_import else "0"
    return open_electron(electron, electron_args, state, env, f"{model} · {state}")


def open_electron(electron, electron_args, state, env, label):
    electron_args = list(electron_args)
    if not any(arg == "--user-data-dir" or arg.startswith("--user-data-dir=") for arg in electron_args):
        electron_args.insert(0, f"--user-data-dir={state / 'desktop-profile'}")
    print(f"Opening Grundyoke with {label}", flush=True)
    return subprocess.call([str(electron), *electron_args, str(DESKTOP)], cwd=ROOT, env=env)


def main(argv=None):
    args = parse_args(argv)
    env = model_environment()
    # Unset ELECTRON_RUN_AS_NODE in case the launcher is invoked from an
    # Electron-based IDE terminal, which would otherwise start Electron as Node.
    env.pop("ELECTRON_RUN_AS_NODE", None)
    state = args.state.resolve()
    state.mkdir(parents=True, exist_ok=True)

    if args.local:
        return launch_local(env, args.electron_args, state, args.model, args.allow_full_import)
    if args.remote:
        return launch_remote(env, args.electron_args, state, args.remote, args.token_file, args.model)
    pull = args.model if args.pull else None
    with smackstation.session(wake_enabled=not args.no_wake, pull_model=pull) as (url, token_file, extra):
        env.update(extra)
        # An already-running server may still have an older default model.
        return launch_remote(env, args.electron_args, state, url, token_file,
                             args.model or smackstation.DEFAULT_MODEL)


if __name__ == "__main__":
    try:
        sys.exit(main())
    except subprocess.CalledProcessError as error:
        sys.exit(f"Grundyoke launcher stopped: {shlex.join(map(str, error.cmd[:2]))} exited with status {error.returncode}.")
    except subprocess.TimeoutExpired:
        sys.exit("Grundyoke launcher stopped: an SSH command to Smackstation timed out.")
    except (OSError, RuntimeError, http.client.HTTPException) as error:
        sys.exit(f"Grundyoke launcher stopped. {error}")
    except KeyboardInterrupt:
        sys.exit(130)
