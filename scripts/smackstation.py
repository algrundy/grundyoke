"""Smackstation session for the desktop launcher (decisions 0014, 0024, 0025).

`run-grundyoke.py` uses `session()` by default: wake Smackstation if it is
asleep, start `grundyoke serve` there if it is not answering, fetch the bearer
token, open an SSH port forward on an ephemeral local port, and keep that
tunnel alive while the desktop is open.
"""

import contextlib
import http.client
import json
import os
from pathlib import Path
import re
import shlex
import socket
import subprocess
import tempfile
import threading
import time

HOST = "smackman@192.168.0.73"
HOST_ADDRESS = "192.168.0.73"
# Magic packets go to both interfaces: wired enp3s0 first (decision 0025),
# then Wi-Fi, whose connection pins this MAC with wake-on-WLAN armed (0024).
WAKE_MACS = ("9C:6B:00:1D:8F:A7", "22:63:A5:16:BE:6B")
WAKE_TIMEOUT_SECONDS = 90
SERVICE = "grundyoke-serve.service"
COMFY_SERVICE = "smackstation-comfyui.service"
REMOTE_PORT = 4810
DEFAULT_MODEL = "qwen3:32b-16k"
SSH = [
    "ssh", "-o", "BatchMode=yes", "-o", "StrictHostKeyChecking=yes",
    "-o", "ConnectTimeout=8", "-o", "ForwardAgent=no",
]
TOKEN_LINE = re.compile(rb"^Grundyoke bearer: ([!-~]{32,1024})\r?$", re.MULTILINE)
PREPARE_SERVER = fr"""
set -eu
state="$HOME/.local/state/grundyoke/remote-verify"
listening() {{
    curl --noproxy '*' -s --max-time 1 -o /dev/null http://127.0.0.1:{REMOTE_PORT}/health
}}

# The `smackstation` mode switcher runs ComfyUI for Krita on the same GPU.
# Starting serve would bring Ollama up beside it.
if systemctl --user is-active --quiet {COMFY_SERVICE} 2>/dev/null; then
    printf '%s\n' 'Smackstation is in Krita mode: ComfyUI holds the GPU.' \
        'Switch first, on this Mac: smackstation --mode wallace' >&2
    exit 1
fi

# A host with the user unit installed is managed by systemd only; the tmux
# path below is the fallback for hosts without it.
managed=0
if systemctl --user cat {SERVICE} >/dev/null 2>&1; then
    managed=1
fi
if ! listening && [ "$managed" = 1 ]; then
    systemctl --user start {SERVICE}
    for attempt in 1 2 3 4 5 6 7 8 9 10; do
        if listening; then break; fi
        sleep 1
    done
fi

if ! listening && [ "$managed" = 0 ]; then
    cd "$HOME/grundycraft/grundyoke"
    if [ ! -x ./target/debug/grundyoke ]; then
        printf '%s\n' 'Build once on Smackstation from ~/grundycraft/grundyoke:' \
            'DUCKDB_DOWNLOAD_LIB=1 cargo build --locked -p grundyoke' >&2
        exit 1
    fi
    if ! tmux has-session -t =grundyoke-remote 2>/dev/null; then
        tmux new-session -d -s grundyoke-remote -c "$PWD" '
            export LD_LIBRARY_PATH="$PWD/target/debug/deps"
            export OPENAI_BASE_URL=http://127.0.0.1:11434/v1 OPENAI_API_KEY=ollama
            exec ./target/debug/grundyoke --state "$HOME/.local/state/grundyoke/remote-verify" \
                serve --bind 127.0.0.1:{REMOTE_PORT} --model {DEFAULT_MODEL}
        ' || tmux has-session -t =grundyoke-remote
    fi

    for attempt in 1 2 3 4 5 6 7 8 9 10; do
        if listening; then break; fi
        sleep 1
    done
fi

if ! listening; then
    printf '%s\n' 'Grundyoke did not start on Smackstation.' \
        'Check: systemctl --user status {SERVICE} (or the grundyoke-remote tmux session).' >&2
    exit 1
fi
test -r "$state/serve.token" || {{
    printf '%s\n' "No readable bearer token at $state/serve.token" >&2
    exit 1
}}
printf '\nGrundyoke bearer: '
cat "$state/serve.token"
printf '\n'
"""


def reachable(timeout=3.0):
    """Whether Smackstation's SSH port accepts a connection."""
    try:
        with socket.create_connection((HOST_ADDRESS, 22), timeout=timeout):
            return True
    except OSError:
        return False


def send_magic_packet(macs=WAKE_MACS):
    """Broadcasts a Wake-on-LAN magic packet (6 x 0xFF, then the MAC 16 times) per MAC."""
    with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as sender:
        sender.setsockopt(socket.SOL_SOCKET, socket.SO_BROADCAST, 1)
        for mac in macs:
            payload = b"\xff" * 6 + bytes.fromhex(mac.replace(":", "")) * 16
            for target in ("255.255.255.255", HOST_ADDRESS.rsplit(".", 1)[0] + ".255", HOST_ADDRESS):
                for port in (9, 7):
                    try:
                        sender.sendto(payload, (target, port))
                    except OSError:
                        pass


def wake(timeout=WAKE_TIMEOUT_SECONDS):
    """Wakes a suspended Smackstation and waits until SSH answers."""
    if reachable():
        return
    print("Smackstation is not answering; sending Wake-on-LAN", flush=True)
    deadline = time.monotonic() + timeout
    resend = 0.0
    while time.monotonic() < deadline:
        if time.monotonic() >= resend:
            send_magic_packet()
            resend = time.monotonic() + 10
        if reachable(timeout=2):
            print("Smackstation is awake", flush=True)
            return
        time.sleep(1)
    raise RuntimeError(
        f"Smackstation did not answer within {timeout} s of Wake-on-LAN. "
        "It may be powered off, or wake-on-WLAN may be disarmed."
    )


def fetch_token():
    result = subprocess.run(
        [*SSH, "-nT", "-o", "ControlPath=none", "-o", "ClearAllForwardings=yes", HOST, PREPARE_SERVER],
        stdout=subprocess.PIPE, check=True, timeout=40,
    )
    matches = TOKEN_LINE.findall(result.stdout)
    if len(matches) != 1:
        raise RuntimeError("Smackstation did not return a valid bearer token")
    return matches[0]


def open_tunnel(control, local_port):
    """Starts the SSH port forward as a control master.

    Keepalives close the tunnel about 30 s after Smackstation suspends, so a
    request from the desktop fails at once (and triggers its wake, decision
    0025) instead of hanging on a dead connection.
    """
    subprocess.run(
        [*SSH, "-fNT", "-M", "-S", str(control), "-o", "ControlPersist=no",
         "-o", "ExitOnForwardFailure=yes", "-o", "ServerAliveInterval=10",
         "-o", "ServerAliveCountMax=3", "-L",
         f"127.0.0.1:{local_port}:127.0.0.1:{REMOTE_PORT}", HOST],
        check=True, timeout=15, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
    )


def tunnel_alive(control):
    return subprocess.run(
        [*SSH, "-S", str(control), "-O", "check", HOST],
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=5,
    ).returncode == 0


def keep_tunnel(control, local_port, stop, interval=3.0):
    """Reopens the tunnel on the same local port whenever Smackstation is back.

    Runs while the desktop is open. It never wakes the box itself: probing the
    SSH port does not wake a suspended host, and only the desktop's wake (on a
    human action) or the launcher's start-up wake sends magic packets.
    """
    while not stop.wait(interval):
        try:
            if tunnel_alive(control) or not reachable(timeout=1):
                continue
            open_tunnel(control, local_port)
            print("Reconnected to Smackstation", flush=True)
        except (OSError, subprocess.SubprocessError):
            pass


def check_runtime(port, token):
    connection = http.client.HTTPConnection("127.0.0.1", port, timeout=5)
    try:
        connection.request("GET", "/health", headers={"Authorization": b"Bearer " + token})
        response = connection.getresponse()
        if response.status != 200:
            raise RuntimeError(
                f"Grundyoke on Smackstation returned HTTP {response.status}. "
                "Check that port 4810 belongs to the remote-verify workspace."
            )
        try:
            health = json.loads(response.read(16 * 1024))
        except ValueError as error:
            raise RuntimeError("The SSH tunnel did not reach a Grundyoke runtime") from error
        if not isinstance(health, dict) or health.get("status") not in {"ok", "draining"}:
            raise RuntimeError("The SSH tunnel did not reach a Grundyoke runtime")
    finally:
        connection.close()


MODEL_TAG = re.compile(r"[!-~]{1,256}")


def valid_model(tag):
    return not tag.startswith("-") and MODEL_TAG.fullmatch(tag) is not None


@contextlib.contextmanager
def session(wake_enabled=True, pull_model=None):
    """Yields `(url, token_file, env)` for a desktop connected to Smackstation.

    `env` holds the desktop's wake settings (decision 0025, slice 2) unless
    wake is disabled. The tunnel and token file are removed on exit.
    """
    if wake_enabled:
        wake()
    if pull_model is not None:
        print(f"Pulling {pull_model} on Smackstation", flush=True)
        pull_command = shlex.join(["ollama", "pull", pull_model])
        subprocess.run(
            [*SSH, "-nT", "-o", "ControlPath=none", "-o", "ClearAllForwardings=yes", HOST, pull_command],
            check=True,
        )

    print("Connecting to Smackstation", flush=True)
    token = fetch_token()
    # An ephemeral local port lets the launcher coexist with a manual tunnel.
    with socket.socket() as port_picker:
        port_picker.bind(("127.0.0.1", 0))
        local_port = port_picker.getsockname()[1]

    # Keep the control socket path short enough for macOS OpenSSH.
    with tempfile.TemporaryDirectory(prefix="gy-", dir="/tmp") as directory:
        control = Path(directory) / "ssh.sock"
        token_file = Path(directory) / "serve.token"
        fd = os.open(token_file, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
        with os.fdopen(fd, "wb") as output:
            output.write(token + b"\n")

        stop = threading.Event()
        try:
            open_tunnel(control, local_port)
            check_runtime(local_port, token)
            threading.Thread(target=keep_tunnel, args=(control, local_port, stop), daemon=True).start()
            env = {}
            if wake_enabled:
                # The desktop wakes Smackstation when a request finds it asleep.
                env["GRUNDYOKE_DESKTOP_WAKE_HOST"] = HOST_ADDRESS
                env["GRUNDYOKE_DESKTOP_WAKE_MACS"] = ",".join(WAKE_MACS)
            yield f"http://127.0.0.1:{local_port}", token_file, env
        finally:
            stop.set()
            if control.exists():
                subprocess.run(
                    [*SSH, "-S", str(control), "-O", "exit", HOST],
                    stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=5,
                )
