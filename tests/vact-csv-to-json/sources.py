"""Run decision 0022 against a real CSV guest. Pass its component .wasm path."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from mcp_client import Client

bin_dir = Path(os.environ.get("GY_BIN", "target/debug")).resolve()
guest = Path(sys.argv[1]).resolve()
component = "virgil.csv-to-json"
tool = "virgil_csv-to-json"


def invoke(*args, fail=False):
    env = os.environ.copy()
    if sys.platform == "darwin":
        env["DYLD_LIBRARY_PATH"] = str(bin_dir / "deps")
    p = subprocess.run(args, text=True, capture_output=True, env=env, timeout=60)
    assert bool(p.returncode) == fail, (args, p.stdout, p.stderr)
    return json.loads(p.stdout) if p.stdout else p.stderr


def ctl(*args, **kwargs):
    return invoke(bin_dir / "grundyctl", *args, **kwargs)


def gy(*args, **kwargs):
    return invoke(bin_dir / "grundyoke", "--state", state, *args, **kwargs)


def source(*args, **kwargs):
    return gy("source", *args, **kwargs)


def sign(directory, key):
    return ["--out", directory, "--signing-key-id", "dev", "--signing-key-file", root / key]


def publish(directory, version, key="a", name=component, display="CSV converter", fail=False):
    return ctl("publish", "--wasm", guest, "--input", "document.csv", "--output",
               "records.csv.json", "--component-id", name, "--version", version,
               "--display-name", display, *sign(directory, key), fail=fail)


def outcomes(report):
    return [a["result"]["outcome"] for a in report["attempts"]]


def tools(call=None):
    with tempfile.TemporaryFile() as log:
        client = Client([bin_dir / "grundyoke", "--state", state, "mcp"], log)
        try:
            client.request("initialize", {"protocolVersion": "2025-06-18", "capabilities": {},
                                         "clientInfo": {"name": "sources", "version": "1"}})
            client.send("notifications/initialized", notify=True)
            if call:
                result = client.request("tools/call", {"name": tool, "arguments": call})["result"]
                assert not result.get("isError"), result
                return result["structuredContent"]["receipt"]
            return [t["name"] for t in client.request("tools/list")["result"]["tools"]]
        finally:
            client.close()


with tempfile.TemporaryDirectory() as tmp:
    root = Path(tmp).resolve()
    state, repo, other = root / "state", root / "repo", root / "other"
    if sys.platform == "darwin":
        os.environ["DYLD_LIBRARY_PATH"] = str(bin_dir / "deps")
    assert source("list") == {"sources": []} and not state.exists()
    for key in ("a", "b"):
        keys = ctl("keygen", "--key-id", "dev", "--name", "Publisher " + key,
                   "--secret-key-out", root / key)
        (root / (key + ".json")).write_text(json.dumps(keys))
    a, b = root / "a.json", root / "b.json"
    legacy = root / "legacy.json"
    legacy.write_text(json.dumps({"dev": json.loads(a.read_text())["dev"]["public_key"]}))
    assert "name" in source("add", "bad", "--dir", repo, "--keyring", legacy, fail=True)["error"]
    source("add", "local", "--dir", repo, "--keyring", a)
    source("add", "wrong", "--dir", repo, "--keyring", b, "--auto-approve")
    source("add", "second", "--dir", other, "--keyring", b, "--auto-approve")
    assert "display" in publish(repo, "1", display=component, fail=True)
    release = publish(repo, "1")
    doc = repo / "releases" / component / "1.json"
    assert json.loads(doc.read_text()) == release == publish(repo, "1")
    assert "immutable" in publish(repo, "1", display="Changed", fail=True)
    assert not source("sync", "wrong", fail=True)["attempts"]
    assert gy("releases")["releases"] == []
    index = json.loads((repo / "index.json").read_text())["object"]
    for path in (repo / index["object_key"], doc,
                 repo / release["descriptor_ref"]["object"]["object_key"],
                 repo / release["descriptor"]["artifact"]["object_key"]):
        saved = path.read_bytes()
        path.write_bytes(saved[:-1] + bytes([saved[-1] ^ 1]))
        failed = source("sync", "local", fail=True)
        assert failed["status"] == "failed" and gy("releases")["releases"] == []
        path.write_bytes(saved)
    # An index with a valid signature cannot authorize a foreign signing key.
    ctl("index", *sign(repo, "b"))
    assert "signature" in str(source("sync", "wrong", fail=True)["attempts"])
    ctl("index", *sign(repo, "a"))
    # Only the signed set matters. A later malformed document is ignored.
    stray = doc.with_name("stray.json")
    stray.write_text("{")
    first = source("sync", "local")
    stray.unlink()
    assert outcomes(first) == ["staged"] and first["staged"] == [component + "@1"]
    assert outcomes(source("sync", "local")) == ["skipped"]
    names = tools()
    assert tool not in names and not any(n.startswith("source_") and n != "source_lines" for n in names)
    data = root / "sample.csv"
    data.write_text("name,count\nAlice,5\nBob,9\n")
    arg = {"input": gy("artifact", "add", data)["digest"]}
    for args in (arg, dict(arg, version="1")):
        error = gy("call", tool, json.dumps(args), fail=True)
        assert "denied" in error and "source approve local --release " + component + "@1" in error
    approval = source("approve", "local", "--release", component + "@1")
    assert "is approved" in str(source("approve", "local", "--release", component + "@1", fail=True))
    summary = source("list")["sources"][0]["approved"][0]
    assert summary["registered_by_attempt"] == first["attempts"][0]["attempt_id"]
    assert summary["index_digest"] == first["index_digest"]
    assert summary["source"] == "local" and summary["approved_by"] == f"operator:run {approval['run_id']}"
    assert summary["owner"]["name"] == "Publisher a"
    assert tool in tools()
    receipt = tools(arg)
    assert receipt["outputs"][0]["emitted_records"] == 2
    assert gy("call", tool, json.dumps(arg))["output"]["receipt"]["outputs"]
    grant = source("trust", "local", "--auto-approve", "on")
    publish(repo, "2")
    publish(repo, "3")
    middle = doc.with_name("2.json")
    saved = middle.read_bytes()
    middle.write_bytes(b"broken")
    partial = source("sync", "local", fail=True)
    assert outcomes(partial) == ["skipped", "refused", "approved"]
    assert partial["failed_attempts"] == [partial["attempts"][1]["attempt_id"]]
    assert gy("inspect", str(partial["run_id"]))["run"]["status"] == "failed"
    assert gy("releases")["releases"][-1]["approved_by"] == f"source:local auto-approve (set by run {grant['run_id']})"
    middle.write_bytes(saved)
    assert outcomes(source("sync", "local")) == ["skipped", "approved", "skipped"]
    assert outcomes(source("sync", "local")) == ["skipped"] * 3
    source("trust", "local", "--auto-approve", "off")
    publish(repo, "4")
    a.write_text(b.read_text())  # changing the file cannot change a source snapshot
    assert source("sync", "local")["staged"] == [component + "@4"]
    assert tools(arg)["release"]["version"] != "4"
    error = gy("call", tool, json.dumps(dict(arg, version="4")), fail=True)
    assert "denied" in error and component + "@4" in error
    assert outcomes(source("approve", "local", "--all-staged")) == ["approved"]
    publish(other, "5", key="b")
    foreign = other / "releases" / component / "5.json"
    for refusal in (str(source("sync", "second", fail=True)),
                    gy("register", "--release", foreign, "--objects", other, "--keyring", b, fail=True)):
        assert "Publisher a" in refusal and summary["owner"]["fingerprint"] in refusal
    publish(other, "6", key="b", name="virgil_csv-to-json")
    assert "duplicate tool" in source("sync", "second", fail=True)["error"]
    state = root / "manual"
    gy("register", "--release", doc, "--objects", repo, "--keyring", legacy)
    named = json.loads(legacy.read_text())
    a.write_text(json.dumps({"dev": {"public_key": named["dev"], "name": "New label"}}))
    source("add", "moved", "--dir", repo, "--keyring", a, "--auto-approve")
    assert outcomes(source("sync", "moved")) == ["skipped"] + ["approved"] * 3
    assert gy("releases")["releases"][-1]["owner"]["name"] == "dev"
    print("0022 CLI and MCP checks passed. Partial sync", partial["run_id"], partial["failed_attempts"])
