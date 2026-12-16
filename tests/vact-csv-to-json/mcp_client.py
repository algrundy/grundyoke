#!/usr/bin/env python3
"""Drive one long-lived `grundyoke mcp` process as an external MCP client.

Every call goes over the same stdio JSON-RPC interface any MCP client uses.
While calls are in flight a sampler reads CPM's SQLite state (read-only, so it
never contends with the writer lock) and /proc for the server process.

Examples:

  # Two calls in one process, one after the other (compiled-cache reuse).
  mcp_client.py --grundyoke target/debug/grundyoke --state .grundyoke \
      --tool virgil_csv-to-json --input blake3:... --calls 2 --sequential

  # 67 concurrent calls against four execution slots.
  mcp_client.py --grundyoke target/debug/grundyoke --state .grundyoke \
      --tool virgil_csv-to-json --input blake3:... --calls 67 --slots 4

Prints one JSON summary on stdout and exits non-zero if any check fails.
Linux only (the sampler reads /proc). Uses only the Python standard library.
"""

import argparse
import json
import os
import re
import sqlite3
import subprocess
import sys
import tempfile
import threading
import time


class Client:
    def __init__(self, command, stderr):
        self.process = subprocess.Popen(
            command, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=stderr
        )
        self.responses = {}
        self.ready = threading.Condition()
        self.next_id = 0
        self.write_lock = threading.Lock()
        threading.Thread(target=self._read, daemon=True).start()

    def _read(self):
        for line in self.process.stdout:
            message = json.loads(line)
            if "id" in message and ("result" in message or "error" in message):
                with self.ready:
                    self.responses[message["id"]] = message
                    self.ready.notify_all()

    def send(self, method, params=None, notify=False):
        message = {"jsonrpc": "2.0", "method": method}
        if params is not None:
            message["params"] = params
        with self.write_lock:
            if not notify:
                message["id"] = self.next_id
                self.next_id += 1
            self.process.stdin.write((json.dumps(message) + "\n").encode())
            self.process.stdin.flush()
        return message.get("id")

    def wait(self, request_id, timeout=300):
        deadline = time.monotonic() + timeout
        with self.ready:
            while request_id not in self.responses:
                remaining = deadline - time.monotonic()
                if remaining <= 0:
                    raise TimeoutError(f"no response to request {request_id}")
                self.ready.wait(remaining)
            return self.responses[request_id]

    def request(self, method, params=None):
        return self.wait(self.send(method, params))

    def close(self):
        self.process.stdin.close()
        return self.process.wait(timeout=60)


def children(pid):
    count = 0
    for entry in os.listdir("/proc"):
        if entry.isdigit():
            try:
                with open(f"/proc/{entry}/stat") as stat:
                    fields = stat.read().rsplit(")", 1)[1].split()
                if int(fields[1]) == pid:
                    count += 1
            except (OSError, IndexError):
                pass
    return count


def threads(pid):
    with open(f"/proc/{pid}/status") as status:
        for line in status:
            if line.startswith("Threads:"):
                return int(line.split()[1])
    return 0


class Sampler(threading.Thread):
    """Samples durable attempt states and server process resources."""

    def __init__(self, database, pid, run_id, interval):
        super().__init__(daemon=True)
        self.uri = f"file:{database}?mode=ro"
        self.pid, self.run_id, self.interval = pid, run_id, interval
        self.stop = threading.Event()
        self.samples = []

    def run(self):
        db = sqlite3.connect(self.uri, uri=True, timeout=5)
        while not self.stop.is_set():
            counts = dict(
                db.execute(
                    "SELECT status, count(*) FROM attempts WHERE run_id=? GROUP BY status",
                    (self.run_id,),
                ).fetchall()
            )
            self.samples.append(
                {
                    "t": time.monotonic(),
                    "queued": counts.get("queued", 0),
                    "running": counts.get("running", 0),
                    "completed": counts.get("completed", 0),
                    "fds": len(os.listdir(f"/proc/{self.pid}/fd")),
                    "threads": threads(self.pid),
                    "children": children(self.pid),
                }
            )
            time.sleep(self.interval)
        db.close()


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--grundyoke", required=True)
    parser.add_argument("--state", required=True)
    parser.add_argument("--tool", required=True)
    parser.add_argument("--input", required=True, help="artifact digest")
    parser.add_argument("--version", help="release version to pin")
    parser.add_argument("--calls", type=int, default=67)
    parser.add_argument("--slots", type=int, default=4)
    parser.add_argument("--sequential", action="store_true")
    parser.add_argument("--interval", type=float, default=0.005)
    args = parser.parse_args()

    stderr = tempfile.TemporaryFile(mode="w+")
    command = [args.grundyoke, "--state", args.state, "--execution-slots", str(args.slots), "mcp"]
    client = Client(command, stderr)
    pid = client.process.pid

    init = client.request(
        "initialize",
        {
            "protocolVersion": "2025-06-18",
            "capabilities": {},
            "clientInfo": {"name": "grundyoke-mcp-client", "version": "0"},
        },
    )
    assert "result" in init, init
    client.send("notifications/initialized", notify=True)
    tools = [tool["name"] for tool in client.request("tools/list")["result"]["tools"]]
    assert args.tool in tools, f"{args.tool} is not discoverable: {tools}"
    # Baseline once the runtime is up and the client is initialized.
    baseline = {"fds": len(os.listdir(f"/proc/{pid}/fd")), "threads": threads(pid)}

    stderr.seek(0)
    match = re.search(r"Grundyoke run (\d+)", stderr.read())
    assert match, "server did not report its run ID"
    run_id = int(match.group(1))
    database = os.path.join(args.state, "grundyoke.sqlite3")
    if not os.path.exists(database):
        database = os.path.join(args.state, "codiak.sqlite3")
    sampler = Sampler(database, pid, run_id, args.interval)
    sampler.start()

    arguments = {"input": args.input}
    if args.version:
        arguments["version"] = args.version
    params = {"name": args.tool, "arguments": arguments}
    started = time.monotonic()
    if args.sequential:
        responses = [client.request("tools/call", params) for _ in range(args.calls)]
    else:
        ids = [client.send("tools/call", params) for _ in range(args.calls)]
        responses = [client.wait(request_id) for request_id in ids]
    elapsed = time.monotonic() - started
    sampler.stop.set()
    sampler.join()
    exit_code = client.close()
    stderr.seek(0)
    log = stderr.read()
    runtime = re.search(r"runtime: (\{.*\})", log)

    receipts, errors = [], []
    for response in responses:
        result = response.get("result", {})
        if result.get("isError") or "error" in response:
            errors.append(response)
        else:
            receipts.append(result["structuredContent"])

    db = sqlite3.connect(f"file:{database}?mode=ro", uri=True)
    rows = db.execute(
        """SELECT a.id, a.status, c.compiled_cache, c.active_at_start, c.admitted_at,
                  c.started_at, c.released_at,
                  (SELECT count(*) FROM component_outputs o WHERE o.attempt_id = a.id)
           FROM attempts a JOIN component_calls c ON c.attempt_id = a.id
           WHERE a.run_id = ? ORDER BY a.id""",
        (run_id,),
    ).fetchall()
    events = []
    for row in rows:
        events += [(row[5], 1), (row[6], -1)]
    active = peak_overlap = 0
    for _, delta in sorted(events, key=lambda event: (event[0], event[1])):
        active += delta
        peak_overlap = max(peak_overlap, active)

    samples = sampler.samples
    summary = {
        "run_id": run_id,
        "server_exit_code": exit_code,
        "tool_discovered": args.tool in tools,
        "calls": args.calls,
        "slots": args.slots,
        "mode": "sequential" if args.sequential else "concurrent",
        "elapsed_seconds": round(elapsed, 3),
        "responses_with_receipt": len(receipts),
        "error_responses": len(errors),
        "durable": {
            "attempts": len(rows),
            "completed": sum(1 for row in rows if row[1] == "completed"),
            "with_outputs": sum(1 for row in rows if row[7] > 0),
            "compiled_cache": [row[2] for row in rows]
            if args.sequential
            else {
                value: sum(1 for row in rows if row[2] == value) for value in ("miss", "hit")
            },
            "peak_active_at_start": max((row[3] or 0) for row in rows) if rows else 0,
            "peak_overlap_of_slot_tenures": peak_overlap,
        },
        "observed": {
            "samples": len(samples),
            "max_queued": max((s["queued"] for s in samples), default=0),
            "max_running": max((s["running"] for s in samples), default=0),
            "fds": {"baseline": baseline["fds"], "max": max((s["fds"] for s in samples), default=0)},
            "threads": {
                "baseline": baseline["threads"],
                "max": max((s["threads"] for s in samples), default=0),
            },
            "max_child_processes": max((s["children"] for s in samples), default=0),
        },
        "runtime": json.loads(runtime.group(1)) if runtime else None,
        "receipt_digests": sorted(
            {
                (r["receipt"]["release"]["artifact"], r["receipt"]["outputs"][0]["digest"])
                for r in receipts
            }
        ),
        "first_error": errors[0] if errors else None,
    }
    checks = {
        "every_call_has_a_receipt": len(receipts) == args.calls
        and summary["durable"]["completed"] == args.calls
        and summary["durable"]["with_outputs"] == args.calls,
        "active_never_exceeds_slots": summary["durable"]["peak_active_at_start"] <= args.slots
        and peak_overlap <= args.slots
        and summary["observed"]["max_running"] <= args.slots,
        "no_child_processes": summary["observed"]["max_child_processes"] == 0,
        "server_exited_cleanly": exit_code == 0,
    }
    if not args.sequential:
        checks["queued_work_was_visible"] = summary["observed"]["max_queued"] > 0
    summary["checks"] = checks
    print(json.dumps(summary, indent=2))
    return 0 if all(checks.values()) else 1


if __name__ == "__main__":
    sys.exit(main())
