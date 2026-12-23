"""Exercise the real CLI with an isolated state and scripted Responses endpoint."""
import json
import os
from pathlib import Path
import subprocess
import tempfile
from http.server import BaseHTTPRequestHandler, HTTPServer
from threading import Thread

calls = []
write_note = False
call_catalog = False


class Responses(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_POST(self):
        request = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        calls.append(request)
        if (write_note or call_catalog) and not any(i.get("type") == "function_call_output" for i in request["input"]):
            item = dict(type="function_call", id="fc_1", call_id="call_1", name="note_write",
                        arguments=json.dumps(dict(text="Remember the first prompt", run=1)))
            if call_catalog:
                item.update(name="dataset_catalog", arguments="{}")
        else:
            item = dict(type="message", id="msg_1", role="assistant",
                        content=[dict(type="output_text", text="Scripted reply", annotations=[])])
        body = dict(id="resp_1", object="response", created_at=1700000000, status="completed",
                    model=request["model"], output=[dict(item, status="completed")],
                    usage=dict(input_tokens=10, output_tokens=5, total_tokens=15))
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.end_headers()
        self.wfile.write(json.dumps(body).encode())


with tempfile.TemporaryDirectory() as state, HTTPServer(("127.0.0.1", 0), Responses) as server:
    Thread(target=server.serve_forever, daemon=True).start()
    os.environ["DYLD_LIBRARY_PATH"] = str(Path("target/debug/deps").resolve())
    env = dict(os.environ, OPENAI_BASE_URL=f"http://127.0.0.1:{server.server_port}/v1",
               OPENAI_API_KEY="fixture")
    def cli(*args, fail=False):
        result = subprocess.run(["target/debug/grundyoke", "--state", state, *args],
                                text=True, capture_output=True, env=env, timeout=40)
        if fail:
            assert result.returncode and "missing handoff" in result.stderr, result
            return
        assert not result.returncode, result.stderr
        return json.loads(result.stdout)

    cli("thread", "new", "--model", "fixture")
    cli("wallace", "--thread", "1", "marker-123")
    cli("wallace", "--thread", "1", "follow up")
    original = calls[-1]["input"]
    assert "marker-123" in str(original) and "Scripted reply" in str(original)
    cli("thread", "note", "1", "--run", "1", "--", "later note")
    cli("wallace", "--rerun", "2", "--model", "alternative")
    assert calls[-1]["input"] == original and calls[-1]["model"] == "alternative"
    first, replay = [cli("inspect", n)["run"]["input"] for n in ("2", "3")]
    assert first["context_digest"] == replay["context_digest"] and replay["rerun_of"] == 2
    print("thread 1 runs 2/3 replay", first["context_digest"])
    cli("wallace", "--model", "fixture", "new thread")
    assert "marker-123" not in str(calls[-1]["input"])
    assert "later note" not in str(calls[-1]["input"])
    cli("thread", "change", "1", "--budgets", '{"full":0,"reduced":1000,"notes":500}')
    write_note = True
    cli("wallace", "--thread", "1", "roll")
    assert [t["name"] for t in calls[-2]["tools"]] == ["note_write"]
    receipt = cli("inspect", "5")["run"]["input"]
    assert receipt["notes_written"] == [2] and receipt["leaving"]
    print("run 5", receipt["leaving"], "wrote note 2")
    write_note = False
    cli("wallace", "--thread", "1", "skip", fail=True)
    call_catalog = True
    env["GRUNDYOKE_TRACES"] = str(Path("crates/preference/tests/fixtures/temperament.parquet").resolve())
    neutral = Path("profiles/neutral.toml").read_text() + 'style = "brief-fixture"'
    receipts = []
    requests = []
    for n, config in enumerate([neutral, neutral.replace("deference = 0.0", "deference = 1.0")], 7):
        cli("thread", "change", "2", "--temperament-toml", config)
        if n == 7:
            cli("wallace", "--thread", "2", "try selection")
        else:
            cli("wallace", "--rerun", "7")
        requests.append(calls[-2])
        assert "brief-fixture" in str(calls[-2])
        report = cli("inspect", str(n))
        assert report["attempts"][0]["status"] == "completed", report["attempts"]
        receipt = report["run"]["input"]
        assert receipt["style_digest"] and receipt["observed"]["attempts"] == 1
        receipts.append(receipt)
        print("thread 2 run", n, "tools", len(calls[-2]["tools"]), receipt["temperament_digest"])
    assert requests[0]["input"] == requests[1]["input"]
    assert len(requests[0]["tools"]) > 1
    assert [t["name"] for t in requests[1]["tools"]] == ["dataset_catalog"]
    assert receipts[0]["choices"] == [] and receipts[1]["choices"][0]["tool"] == "dataset_catalog"
    for field in ("style_digest", "context_digest"):
        assert receipts[0][field] == receipts[1][field]
    assert receipts[0]["temperament_digest"] != receipts[1]["temperament_digest"]
    server.shutdown()
