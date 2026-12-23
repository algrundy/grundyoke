"""Shared setup for the local Grundyoke launchers."""

import json
import os
from pathlib import Path
import subprocess
import sys


ROOT = Path(__file__).resolve().parents[1]
LOCAL_MODEL_URL = "http://127.0.0.1:11434/v1"


def default_state_path():
    current = ROOT / ".grundyoke"
    legacy = ROOT / ".codiak"
    if not current.exists() and legacy.is_dir():
        return legacy
    return current


def model_environment():
    env = os.environ.copy()
    if not env.get("OPENAI_BASE_URL") and not env.get("OPENAI_API_KEY"):
        env["OPENAI_BASE_URL"] = LOCAL_MODEL_URL
    local_urls = (LOCAL_MODEL_URL, "http://localhost:11434/v1")
    if env.get("OPENAI_BASE_URL", "").rstrip("/") in local_urls and not env.get("OPENAI_API_KEY"):
        env["OPENAI_API_KEY"] = "ollama"
    return env


def run_json(command, env):
    result = subprocess.run(
        command, cwd=ROOT, env=env, text=True, stdout=subprocess.PIPE, check=True
    )
    return json.loads(result.stdout)


def build_grundyoke(env):
    env.setdefault("DUCKDB_DOWNLOAD_LIB", "1")
    metadata = run_json([
        "cargo", "metadata", "--locked", "--no-deps", "--format-version", "1",
    ], env)
    target = Path(metadata["target_directory"])
    if sys.platform == "darwin":
        # ld needs the download directory at link time as well as at runtime.
        paths = [str(target / "debug" / "deps")]
        if env.get("LIBRARY_PATH"):
            paths.append(env["LIBRARY_PATH"])
        env["LIBRARY_PATH"] = os.pathsep.join(paths)
    print("Building Grundyoke", flush=True)
    subprocess.run(["cargo", "build", "--locked", "-p", "grundyoke"],
                   cwd=ROOT, env=env, check=True)
    variable = "DYLD_LIBRARY_PATH" if sys.platform == "darwin" else "LD_LIBRARY_PATH"
    paths = [str(target / "debug" / "deps")]
    if env.get(variable):
        paths.append(env[variable])
    env[variable] = os.pathsep.join(paths)
    return target / "debug" / "grundyoke", variable
