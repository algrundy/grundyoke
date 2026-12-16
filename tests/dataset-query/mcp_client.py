#!/usr/bin/env python3
"""Verify dataset_query, saved results and queries, run_list, and run_inspect
through real MCP processes.

No model is involved. One `grundyoke mcp` process (the writer) serves a session
the way Wallace's tools are served. A second `grundyoke mcp --read-only` process
(the observer) and the `grundyoke inspect` CLI inspect that session while one of
its queries is still running. Every check reads back CPM's durable record.

Run it against a copy of a state directory that has at least two published
revisions in DuckDB. The script adds one run to that state.

  mcp_client.py --grundyoke target/debug/grundyoke --state /tmp/state-copy --revision 1

Prints a JSON report on stdout and exits non-zero if any check fails. Uses
only the Python standard library.
"""

import argparse
import json
import re
import sqlite3
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path


class Client:
    """A minimal MCP client over a child process's stdio."""

    def __init__(self, command):
        self.stderr = tempfile.TemporaryFile(mode="w+")
        self.process = subprocess.Popen(
            command, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=self.stderr
        )
        self.responses, self.next_id = {}, 0
        self.ready, self.write_lock = threading.Condition(), threading.Lock()
        threading.Thread(target=self._read, daemon=True).start()
        self.request("initialize", {
            "protocolVersion": "2025-06-18",
            "capabilities": {},
            "clientInfo": {"name": "dataset-query-check", "version": "0"},
        })
        self.send("notifications/initialized", notify=True)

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

    def wait(self, request_id, timeout=120):
        deadline = time.monotonic() + timeout
        with self.ready:
            while request_id not in self.responses:
                remaining = deadline - time.monotonic()
                if remaining <= 0:
                    raise TimeoutError(f"no response to request {request_id}")
                self.ready.wait(remaining)
            return self.responses.pop(request_id)

    def request(self, method, params=None):
        response = self.wait(self.send(method, params))
        if "error" in response:
            raise RuntimeError(response["error"])
        return response["result"]

    def call(self, tool, arguments):
        """Returns (structured output or None, error text or None, seconds)."""
        started = time.monotonic()
        result = self.request("tools/call", {"name": tool, "arguments": arguments})
        elapsed = time.monotonic() - started
        if result.get("isError"):
            return None, " ".join(block.get("text", "") for block in result["content"]), elapsed
        return result["structuredContent"], None, elapsed

    def run_id(self):
        self.stderr.seek(0)
        match = re.search(r"Grundyoke run (\d+)", self.stderr.read())
        return int(match.group(1)) if match else None

    def close(self):
        self.process.stdin.close()
        return self.process.wait(timeout=60)


class Report:
    def __init__(self):
        self.checks, self.facts = [], {}

    def check(self, name, passed, detail=None):
        self.checks.append({"check": name, "passed": bool(passed), "detail": detail})
        return passed


def slow_sql(joins):
    """A cross join of the relation with itself: little memory at 3 joins, too much at 18."""
    return "SELECT count(*) AS n FROM " + ", ".join(f"dataset d{i}" for i in range(joins))


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--grundyoke", required=True)
    parser.add_argument("--state", required=True)
    parser.add_argument("--revision", type=int, required=True)
    args = parser.parse_args()
    report = Report()
    state = Path(args.state)
    database = state / "grundyoke.sqlite3"
    if not database.exists():
        database = state / "codiak.sqlite3"
    read_only_database = f"{database.resolve().as_uri()}?mode=ro"

    writer = Client([args.grundyoke, "--state", args.state, "mcp"])
    run = None
    try:
        # Contracts are discoverable in tools/list.
        tools = {tool["name"]: tool for tool in writer.request("tools/list")["tools"]}
        contracts = {name: tool.get("_meta", {}).get("grundyoke/contract") for name, tool in tools.items()}
        query_contract = contracts.get("dataset_query") or {}
        report.check("every tool carries a contract", all(contracts.values()),
                     [name for name, contract in contracts.items() if not contract])
        report.check("dataset_query advertises duckdb over the relation dataset",
                     query_contract.get("syntax", {}).get("dialects") == ["duckdb"]
                     and query_contract["syntax"]["relation"] == "dataset"
                     and query_contract["accepts"][0]["target"] == "dataset_revision",
                     query_contract)
        report.check("read-only hints match contracts",
                     all(tools[name].get("annotations", {}).get("readOnlyHint") == contracts[name]["read_only"]
                         for name in ("dataset_query", "run_list", "run_inspect", "result_page",
                                      "query_save", "fec_publish_table")))

        # Discovery through the catalog.
        catalog, error, _ = writer.call("dataset_catalog", {})
        run = writer.run_id()
        revisions = catalog["result"]["revisions"]
        dialects = catalog["result"].get("dialects", [])
        report.check("the catalog advertises the installed dialects and their grammar",
                     [d["name"] for d in dialects] == ["duckdb"]
                     and set(dialects[0]["reads"]) == {"duckdb", "parquet"} and "QUALIFY" in dialects[0]["grammar"],
                     [d["name"] for d in dialects])
        others = [r for r in revisions if r["revision_id"] != args.revision]
        detail, error, _ = writer.call("dataset_catalog", {"revision": args.revision})
        detail = detail["result"]
        report.facts["coverage_note"] = detail["coverage_note"]
        report.check("catalog detail documents columns and the query relation",
                     detail["query"] == {"tool": "dataset_query", "relation": "dataset", "dialects": ["duckdb"]}
                     and any(column["name"] == "source_line" for column in detail["columns"]),
                     [c["name"] for c in detail["columns"]])

        # The ranking.
        ranking_sql = ("SELECT NAME, count(*) AS records, sum(TRANSACTION_AMT) AS reported_amount "
                       "FROM dataset GROUP BY NAME ORDER BY records DESC, NAME LIMIT 10")
        output, error, seconds = writer.call("dataset_query", {"revision": args.revision, "sql": ranking_sql})
        result = (output or {}).get("result", {})
        report.facts["ranking"] = {"rows": result.get("rows"), "seconds": round(seconds, 3)}
        report.check("the ranking returns exact decimal sums with its coverage",
                     error is None
                     and [c["sql_type"] for c in result["columns"]] == ["VARCHAR", "BIGINT", "DECIMAL(38,2)"]
                     and all(isinstance(row[2], str) and re.fullmatch(r"-?\d+\.\d\d", row[2]) for row in result["rows"])
                     and result["coverage_note"] == detail["coverage_note"]
                     and result["source"]["revision"]["revision_id"] == args.revision,
                     error)
        attempt = output["attempt_id"] if output else None
        with sqlite3.connect(read_only_database, uri=True) as db:
            status, recorded = db.execute("SELECT status, output FROM attempts WHERE id=?", (attempt,)).fetchone()
        recorded = json.loads(recorded)["result"]
        report.check("the receipt records SQL, revision, coverage, and source digest",
                     status == "completed" and recorded["query"]["sql"] == ranking_sql
                     and recorded["source"]["revision"]["coverage"] == detail["revision"]["coverage"]
                     and recorded["source"]["revision"]["source"]["sha256"] == detail["revision"]["source"]["sha256"]
                     and recorded["rows"] == result["rows"],
                     {"attempt": attempt, "status": status})

        # Access outside the selected revision is refused and recorded.
        refused = {
            "other revision's table": f"SELECT * FROM {others[0]['table']}_r{others[0]['revision_id']}" if others else None,
            "qualified attached table": "SELECT count(*) FROM grundyoke_source.main.fec_committee_master_r2",
            "file read": "SELECT * FROM read_csv('/etc/passwd')",
            "replacement scan": "SELECT * FROM '/etc/passwd'",
            "catalog view": "SELECT table_name FROM information_schema.tables",
            "second statement": "SELECT 1; SELECT * FROM grundyoke_source.main.fec_committee_master_r2",
            "write": "CREATE TABLE x AS SELECT 1",
            "extension": "INSTALL httpfs",
            "parquet read": "SELECT * FROM read_parquet('/etc/passwd')",
            "query function": "SELECT * FROM query('SELECT 1')",
        }
        outcomes = {}
        for label, sql in refused.items():
            if sql is None:
                continue
            output, error, _ = writer.call("dataset_query", {"revision": args.revision, "sql": sql})
            outcomes[label] = error
        with sqlite3.connect(read_only_database, uri=True) as db:
            statuses = [row[0] for row in db.execute(
                "SELECT status FROM attempts WHERE run_id=? AND capability='dataset_query' ORDER BY id DESC LIMIT ?",
                (run, len(outcomes)))]
        report.facts["refusals"] = outcomes
        report.check("every out-of-revision statement is refused and recorded as denied",
                     all(error for error in outcomes.values()) and statuses == ["denied"] * len(outcomes),
                     statuses)
        _, error, _ = writer.call("dataset_query", {"revision": 999999, "sql": "SELECT 1"})
        report.check("an unknown revision fails at admission", error and "no dataset revision 999999" in error, error)
        _, error, _ = writer.call("dataset_query", {"revision": args.revision, "sql": "SELECT 1", "dialect": "postgres"})
        report.check("an uninstalled dialect fails and names the installed ones",
                     error and "dialect postgres is not installed" in error and "duckdb" in error, error)

        # The grammar Wallace may choose from runs.
        grammar = {
            "decimal cast": "SELECT TRANSACTION_AMT::DECIMAL(16,1) AS amt FROM dataset LIMIT 1",
            "unnest table function": "SELECT d.NAME, u.k FROM dataset d, unnest(['a', 'b']) AS u(k) LIMIT 2",
            "unpivot": "UNPIVOT (SELECT source_line, TRANSACTION_AMT::DOUBLE AS amt, source_line::DOUBLE AS line FROM dataset LIMIT 2) ON amt, line INTO NAME k VALUE v",
            "qualify window": "SELECT STATE, NAME, TRANSACTION_AMT FROM dataset QUALIFY row_number() OVER (PARTITION BY STATE ORDER BY TRANSACTION_AMT DESC) = 1 ORDER BY STATE LIMIT 5",
            "conditional aggregation": "SELECT count(*) FILTER (WHERE TRANSACTION_AMT < 0) AS negative, sum(TRANSACTION_AMT) FILTER (WHERE STATE = 'CA') AS ca FROM dataset",
        }
        grammar_errors = {label: writer.call("dataset_query", {"revision": args.revision, "sql": sql})[1]
                          for label, sql in grammar.items()}
        report.check("the widened grammar runs", not any(grammar_errors.values()), grammar_errors)
        _, error, _ = writer.call("dataset_query", {"revision": args.revision, "sql": "PIVOT dataset ON STATE USING count(*)"})
        report.check("a PIVOT statement is refused with an alternative", error and "FILTER" in error, error)

        # A large result is saved whole while the response stays bounded.
        large_sql = "SELECT source_line, NAME, STATE, TRANSACTION_AMT FROM dataset WHERE TRANSACTION_AMT >= 500 ORDER BY source_line"
        saved, error, seconds = writer.call("dataset_query", {
            "revision": args.revision, "sql": large_sql, "save": True, "max_rows": 5, "label": "contributions of $500 or more"})
        kept = (saved or {}).get("result", {}).get("saved", {})
        counted, _, _ = writer.call("dataset_query", {"revision": args.revision,
                                                       "sql": "SELECT count(*) FROM dataset WHERE TRANSACTION_AMT >= 500"})
        expected_rows = counted["result"]["rows"][0][0] if counted else None
        with sqlite3.connect(read_only_database, uri=True) as db:
            row = db.execute("SELECT digest, rows, bytes, source_revision, coverage_note, label FROM query_results WHERE id=?",
                             (kept.get("result_id"),)).fetchone()
        artifact = f"{args.state}/artifacts/" + (row[0].replace(":", "/") if row else "missing")
        try:
            with open(artifact, "rb") as file:
                head = file.read(4)
            size = __import__("os").path.getsize(artifact)
        except OSError:
            head, size = b"", -1
        report.facts["saved_result"] = {"result_id": kept.get("result_id"), "rows": kept.get("rows"),
                                        "bytes": kept.get("bytes"), "seconds": round(seconds, 3)}
        report.check("a saved result keeps every row as a Parquet artifact and returns only the first rows",
                     error is None and kept.get("rows") == expected_rows and expected_rows > 5
                     and len(saved["result"]["rows"]) == 5 and saved["result"]["truncated"] == "max_rows"
                     and row and row[1] == expected_rows and row[3] == args.revision and row[5] == "contributions of $500 or more"
                     and head == b"PAR1" and size == row[2] == kept["bytes"]
                     and "prefix sample" in row[4], {"error": error, "row": row, "size": size})
        result_id = kept.get("result_id")

        # The saved result is a source like a revision, with its coverage.
        by_state = "SELECT STATE, count(*) AS records, sum(TRANSACTION_AMT) AS amount FROM dataset GROUP BY STATE ORDER BY records DESC, STATE LIMIT 5"
        from_result, error, _ = writer.call("dataset_query", {"result": result_id, "sql": by_state})
        direct, _, _ = writer.call("dataset_query", {"revision": args.revision, "sql": by_state.replace(
            "FROM dataset", "FROM dataset WHERE TRANSACTION_AMT >= 500")})
        aggregate_attempt = (from_result or {}).get("attempt_id")
        report.check("a query over the saved result matches the same filter on the revision and keeps its coverage",
                     error is None and from_result["result"]["rows"] == direct["result"]["rows"]
                     and from_result["result"]["coverage_note"].startswith(f"saved result {result_id}:")
                     and "prefix sample" in from_result["result"]["coverage_note"]
                     and from_result["result"]["source"]["result"]["result_id"] == result_id,
                     error or from_result["result"]["coverage_note"])
        nested, error, _ = writer.call("dataset_query", {"result": result_id, "sql": by_state, "save": True})
        with sqlite3.connect(read_only_database, uri=True) as db:
            lineage = db.execute("SELECT source_result, source_revision FROM query_results WHERE id=?",
                                 ((nested or {}).get("result", {}).get("saved", {}).get("result_id"),)).fetchone()
        report.check("a result saved from a result records its lineage", error is None and lineage == (result_id, None), lineage)

        # Paging needs no SQL and keeps the saved order.
        first, error, _ = writer.call("result_page", {"result": result_id, "limit": 5})
        second, error2, _ = writer.call("result_page", {"result": result_id, "offset": 5, "limit": 5})
        direct_page, _, _ = writer.call("dataset_query", {"revision": args.revision, "sql": large_sql, "max_rows": 10})
        report.check("result_page returns the saved order",
                     error is None and error2 is None
                     and first["result"]["rows"] + second["result"]["rows"] == direct_page["result"]["rows"]
                     and first["result"]["next_offset"] == 5 and first["result"]["rows_total"] == expected_rows,
                     error or error2)

        # A result over the saved bound fails without keeping anything.
        too_large = "SELECT r.range AS n FROM dataset, range(101) r"
        _, error, seconds = writer.call("dataset_query", {"revision": args.revision, "sql": too_large,
                                                           "save": True, "timeout_seconds": 120})
        with sqlite3.connect(read_only_database, uri=True) as db:
            status, code = db.execute("SELECT status, json_extract(output, '$.code') FROM attempts "
                                      "WHERE run_id=? ORDER BY id DESC LIMIT 1", (run,)).fetchone()
            results_after = db.execute("SELECT count(*) FROM query_results").fetchone()[0]
        leftovers = [name for name in __import__("os").listdir(f"{args.state}/artifacts/.incoming") if name.startswith(".tmp")]
        report.facts["too_large_seconds"] = round(seconds, 3)
        report.check("a result over the saved bound fails, keeps nothing, and leaves no partial file",
                     error and "saved-result bound" in error and (status, code) == ("failed", "too_large")
                     and not leftovers, {"error": error, "leftovers": leftovers, "results": results_after})

        # A statement worth rerunning is saved by name, from the attempt that ran it.
        named, error, _ = writer.call("query_save", {"attempt": aggregate_attempt, "name": "states by records",
                                                     "description": "states ranked by record count"})
        rerun, error2, _ = writer.call("dataset_query", {"revision": args.revision, "saved_query": "states by records"})
        again, error3, _ = writer.call("query_save", {"attempt": aggregate_attempt, "name": "states by records"})
        _, refused_save, _ = writer.call("query_save", {"attempt": attempt + 1, "name": "refused"})
        listed_catalog, _, _ = writer.call("dataset_catalog", {})
        listed = listed_catalog["result"]
        report.check("a saved query reruns against another source and versions append",
                     error is None and error2 is None and error3 is None
                     and named["result"]["version"] == 1 and again["result"]["version"] == 2
                     and rerun["result"]["query"]["sql"] == by_state
                     and rerun["result"]["query"]["saved_query"]["name"] == "states by records"
                     and rerun["result"]["source"]["revision"]["revision_id"] == args.revision
                     and refused_save and "completed dataset_query" in refused_save,
                     error or error2 or error3 or refused_save)
        report.check("the catalog lists saved results and saved queries",
                     [r["result_id"] for r in listed["results"]][:2] == [lineage and nested["result"]["saved"]["result_id"], result_id]
                     and listed["saved_queries"][0]["name"] == "states by records" and listed["saved_queries"][0]["version"] == 2,
                     {"results": [r["result_id"] for r in listed["results"]], "saved": listed["saved_queries"][:1]})

        # Views are presentation receipts over one small saved result.
        graph_data, graph_error, _ = writer.call("dataset_query", {
            "revision": args.revision, "save": True,
            "sql": "SELECT STATE, CMTE_ID, count(*) AS records FROM dataset "
                   "WHERE STATE IS NOT NULL GROUP BY ALL ORDER BY records DESC, STATE, CMTE_ID LIMIT 8",
        })
        if graph_error:
            raise RuntimeError(graph_error)
        graph_result = graph_data["result"]["saved"]
        graph_args = {
            "title": "State to committee",
            "result": graph_result["result_id"],
            "kind": "connections", "source": "STATE", "target": "CMTE_ID", "detail": "records",
        }
        graph, graph_error, _ = writer.call("view_save", graph_args)
        bar, bar_error, _ = writer.call("view_save", {
            "title": "Records by state and committee", "result": graph_result["result_id"],
            "kind": "bar", "label": "STATE", "value": "records",
        })
        if graph_error or bar_error:
            raise RuntimeError(graph_error or bar_error)
        graph_id = graph["result"]["view_id"]
        _, column_error, _ = writer.call("view_save", {
            "title": "Invalid chart", "result": graph_result["result_id"],
            "kind": "bar", "label": "STATE", "value": "CMTE_ID",
        })
        _, bound_error, _ = writer.call("view_save", {**graph_args, "result": result_id})
        report.check("views pin the saved output and enforce column and row bounds",
                     graph["result"]["digest"] == graph_result["digest"]
                     and graph["result"]["rows"] == 8
                     and graph["result"]["spec"] == {key: graph_args[key] for key in ("kind", "source", "target", "detail")}
                     and "prefix" in graph["result"]["coverage_note"]
                     and bar["result"]["spec"]["kind"] == "bar"
                     and column_error and "numeric" in column_error
                     and bound_error and "1 to 40" in bound_error,
                     column_error or bound_error)

        # The memory limit stops a query that would materialize too much.
        output, error, seconds = writer.call(
            "dataset_query", {"revision": args.revision, "sql": slow_sql(18), "timeout_seconds": 60})
        report.facts["memory_limit_error"] = (error or "")[:160]
        report.check("the memory limit stops an oversized query and records the failure",
                     error and "Out of Memory" in error and seconds < 30, {"seconds": seconds})

        # A timeout interrupts a slow query that stays within memory.
        output, error, seconds = writer.call(
            "dataset_query", {"revision": args.revision, "sql": slow_sql(3), "timeout_seconds": 1})
        report.facts["timeout_seconds"] = round(seconds, 3)
        with sqlite3.connect(read_only_database, uri=True) as db:
            status, recorded = db.execute(
                "SELECT status, output FROM attempts WHERE run_id=? ORDER BY id DESC LIMIT 1", (run,)).fetchone()
        report.check("a 1 s timeout interrupts the query and records code timeout",
                     error and "interrupted" in error and seconds < 5
                     and status == "failed" and json.loads(recorded)["code"] == "timeout",
                     {"error": error, "seconds": seconds})

        # A second caller inspects the session while a query runs.
        long_id = writer.send("tools/call", {"name": "dataset_query", "arguments": {
            "revision": args.revision, "sql": slow_sql(3), "timeout_seconds": 6}})
        deadline = time.monotonic() + 5
        running = None
        while time.monotonic() < deadline and running is None:
            with sqlite3.connect(read_only_database, uri=True) as db:
                running = db.execute(
                    "SELECT id FROM attempts WHERE run_id=? AND capability='dataset_query' AND status='running'",
                    (run,)).fetchone()
            time.sleep(0.05)
        report.check("the long query is recorded as running", running is not None)
        running = running[0] if running else None

        observer = Client([args.grundyoke, "--state", args.state, "mcp", "--read-only"])
        try:
            observed_tools = [tool["name"] for tool in observer.request("tools/list")["tools"]]
            listed, error, list_seconds = observer.call("run_list", {"status": "running"})
            inspected, error2, inspect_seconds = observer.call("run_inspect", {"run": run})
            refused_tool, refused_error, _ = observer.call("dataset_query", {"revision": args.revision, "sql": "SELECT 1"})
            observed_page, page_error, page_seconds = observer.call("result_page", {"result": result_id, "limit": 5})
            observed_catalog, catalog_error, _ = observer.call("dataset_catalog", {})
            observed_views, views_error, _ = observer.call("view_catalog", {})
            observed_view, view_error, _ = observer.call("view_catalog", {"view": graph_id})
        finally:
            observer.close()
        mine = next((r for r in (listed or {}).get("result", {}).get("runs", []) if r["run_id"] == run), None)
        state = (inspected or {}).get("result", {}).get("recorded_state", "")
        report.facts["observer"] = {"tools": observed_tools, "run_list_seconds": round(list_seconds, 3),
                                    "run_inspect_seconds": round(inspect_seconds, 3), "recorded_state": state}
        report.check("a read-only observer process serves only the read-only views",
                     observed_tools == ["run_list", "run_inspect", "dataset_catalog", "result_page", "view_catalog"]
                     and refused_error and "serves only" in refused_error, refused_error)
        report.check("the observer pages a saved result and lists results while the writer is busy",
                     page_error is None and catalog_error is None
                     and observed_page["result"]["rows"] == first["result"]["rows"] and page_seconds < 2
                     and result_id in [result["result_id"] for result in observed_catalog["result"]["results"]],
                     page_error or catalog_error or round(page_seconds, 3))
        report.check("the observer lists and reopens successful view receipts during a running query",
                     views_error is None and view_error is None
                     and [view["view_id"] for view in observed_views["result"]["views"]][:2]
                     == [bar["result"]["view_id"], graph_id]
                     and observed_view["result"] == graph["result"],
                     views_error or view_error)
        report.check("the observer lists the running session and its running query",
                     error is None and mine is not None
                     and mine["latest_attempt"] == {**mine["latest_attempt"], "attempt_id": running,
                                                    "tool": "dataset_query", "status": "running"}, mine)
        report.check("the observer's run_inspect says the query is still running with no outcome",
                     error2 is None and f"({'dataset_query'}), is recorded as running" in state
                     and "no recorded outcome yet" in state and list_seconds < 1 and inspect_seconds < 1, state)

        # The same session answers inspection while its own query runs.
        own, error, own_seconds = writer.call("run_inspect", {"run": run, "attempt_offset": 0, "attempt_limit": 100})
        own_attempts = {a["attempt_id"]: a["status"] for a in own["result"]["attempts"]} if own else {}
        report.facts["same_session_run_inspect_seconds"] = round(own_seconds, 3)
        report.check("the writer session answers run_inspect during its own query",
                     error is None and own_attempts.get(running) == "running" and own_seconds < 1, own_seconds)

        # The CLI reads the same record, and SQLite has no writer blocking cancel.
        started = time.monotonic()
        cli = subprocess.run([args.grundyoke, "--state", args.state, "inspect", str(run), "--summary"],
                             capture_output=True, text=True, timeout=30)
        cli_seconds = time.monotonic() - started
        cli_status = {a["id"]: a["status"] for a in json.loads(cli.stdout)["attempts"]}.get(running)
        writable = sqlite3.connect(database, timeout=0)
        try:
            writable.execute("BEGIN IMMEDIATE")
            writable.execute("ROLLBACK")
            immediate = True
        except sqlite3.OperationalError as error:
            immediate = str(error)
        finally:
            writable.close()
        report.facts["cli_inspect_seconds"] = round(cli_seconds, 3)
        report.check("grundyoke inspect shows the running query", cli_status == "running", cli_status)
        report.check("no SQLite write transaction is open while DuckDB works", immediate is True, immediate)

        response = writer.wait(long_id, timeout=60)
        long_error = response["result"].get("isError")
        with sqlite3.connect(read_only_database, uri=True) as db:
            final = db.execute("SELECT status, json_extract(output, '$.code') FROM attempts WHERE id=?",
                               (running,)).fetchone()
        report.check("the long query ends with its recorded timeout", long_error and final == ("failed", "timeout"), final)

        # Afterwards run_inspect explains the session from its receipts.
        after, error, _ = writer.call("run_inspect", {"run": run, "attempt_limit": 100})
        after = after["result"]
        query_refs = [a["references"] for a in after["attempts"] if a["tool"] == "dataset_query" and a["status"] == "completed"]
        report.check("run_inspect returns the query's revision and source references",
                     query_refs and {"kind": "revision_id", "value": args.revision} in query_refs[0]
                     and any(ref["kind"] == "archive_sha256" for ref in query_refs[0]), query_refs[:1])
        report.facts["run"] = run
        report.facts["attempts"] = after["attempts_total"]
    finally:
        code = writer.close()
    report.check("the writer exits cleanly", code == 0, code)
    passed = all(check["passed"] for check in report.checks)
    print(json.dumps({"passed": passed, "checks": report.checks, "facts": report.facts}, indent=2))
    sys.exit(0 if passed else 1)


if __name__ == "__main__":
    main()
