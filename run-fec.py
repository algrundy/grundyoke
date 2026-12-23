#!/usr/bin/env python3
"""Run the historical FEC workflow through Wallace and Grundyoke's CLI."""

import argparse
import json
from pathlib import Path
import shlex
import subprocess
import sys


from scripts.local_runtime import ROOT, build_grundyoke, default_state_path, model_environment, run_json


def wallace_publication(invoke, model, dataset, key, full):
    coverage = (
        "Publish the full archive with full:true. This is an explicit full import."
        if full else "Publish exactly the first 25 rows with max_rows:25."
    )
    print(f"\nWallace · {dataset}, 1980", flush=True)
    run_id = invoke(
        "wallace", "--model", model,
        f"Find and retain the official FEC documentation and archive for {dataset} "
        "for the cycle ending in 1980. Profile up to 100 rows of the retained archive. "
        "If an FEC fetch fails with a connection error, retry it once. "
        f"Use the documentation and profile to propose and validate the table with {key} "
        "as its key. Use fec_publish_table to publish the validated table. "
        f"{coverage} Report the committed revision ID, row count, and DuckDB table name.",
        full_import=full,
    )["run_id"]
    attempts = invoke("inspect", str(run_id))["attempts"]
    for attempt in reversed(attempts):
        if attempt["capability"] != "fec_publish_table" or attempt["status"] != "completed":
            continue
        receipt = attempt["output"]["result"]
        if (
            receipt["table"] == f"fec_{dataset}"
            and receipt["cycle"] == "1980"
            and receipt["coverage"] == ("complete" if full else "prefix")
            and (full or receipt["rows"] == 25)
            and receipt["storage"]["engine"] == "duckdb"
        ):
            return run_id, receipt
    raise RuntimeError(f"Wallace run {run_id} has no matching publication receipt")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--state", type=Path, default=default_state_path(),
                        help="Grundyoke state directory (default: .grundyoke or existing .codiak in this checkout)")
    parser.add_argument("--model", default="qwen3:32b-8k", help="tool-capable model (default: qwen3:32b-8k)")
    parser.add_argument("--full-indiv", action="store_true",
                        help="publish all 1980 contributions instead of the first 25")
    args = parser.parse_args()
    state = args.state.resolve()
    env = model_environment()

    binary, library_variable = build_grundyoke(env)
    command = [str(binary), "--state", str(state)]
    audit = ["env", f"{library_variable}={env[library_variable]}", *command]
    print(f"State directory {state}", flush=True)

    def invoke(*arguments, full_import=False):
        flags = ["--allow-full-import"] if full_import else []
        return run_json([*command, "--max-download-mib", "32", *flags, *arguments], env)

    def call(tool, *, full_import=False, **arguments):
        record = invoke("call", tool, json.dumps(arguments), full_import=full_import)
        return record["run_id"], record["output"]["result"]

    committee_run, committee = wallace_publication(
        invoke, args.model, "committee_master", "CMTE_ID", full=True
    )
    indiv_run, contributions = wallace_publication(
        invoke, args.model, "individual_contributions", "SUB_ID", full=args.full_indiv
    )

    print("\nLinking 1980 and appending the 1982 Committee Master", flush=True)
    link_run, link = call(
        "table_link", left_revision=contributions["revision_id"], left_field="CMTE_ID",
        right_revision=committee["revision_id"], right_field="CMTE_ID",
    )
    try:
        _, archive = call("fec_download", dataset="committee_master", cycle=1982)
    except subprocess.CalledProcessError:
        print("Retrying the 1982 archive download", flush=True)
        _, archive = call("fec_download", dataset="committee_master", cycle=1982)
    append_run, later = call(
        "fec_publish_table", full_import=True, definition=committee["definition"],
        cycle=1982, sha256=archive["sha256"], full=True,
    )
    verify_run, checked = call(
        "table_join", link=link["link_id"], limit=1, verify=True,
        left_fields=["CMTE_ID"], right_fields=["CMTE_NM"],
    )
    if not checked["recheck"]["unchanged"] or checked["right"]["revision"] != committee["revision_id"]:
        raise RuntimeError(f"Run {verify_run} could not verify the pinned 1980 link")

    print("\nPublished DuckDB tables")
    for receipt in (committee, contributions, later):
        print(f"  {receipt['storage']['table']}  {receipt['rows']:,} rows")
    misses = link["unmatched"] + link["empty"]
    print(f"Link {link['link_id']} verified after append. {link['matched']:,} matched, {misses:,} unmatched.")
    example = checked["rows"][0]
    if example["right"] is not None:
        print(f"  {example['left']['CMTE_ID']} links contribution line {example['left_line']} "
              f"to committee line {example['right_line']} ({example['right']['CMTE_NM']}).")
    print("\nAudit commands")
    runs = {
        "1980 Committee Master": committee_run,
        "1980 contributions": indiv_run,
        "1980 link": link_run,
        "1982 append": append_run,
        "Link recheck": verify_run,
    }
    for label, run_id in runs.items():
        print(f"  {label}\n    {shlex.join([*audit, 'inspect', str(run_id), '--summary'])}")
    page = json.dumps({"link": link["link_id"], "limit": 5, "left_fields": ["CMTE_ID", "TRANSACTION_AMT"],
                       "right_fields": ["CMTE_NM"]}, separators=(",", ":"))
    print(f"  Joined rows\n    {shlex.join([*audit, 'call', 'table_join', page])}")
    print(f"  DuckDB CLI\n    {shlex.join(['duckdb', '-readonly', str(state / 'datasets.duckdb')])}")


if __name__ == "__main__":
    try:
        main()
    except (OSError, RuntimeError, subprocess.CalledProcessError) as error:
        sys.exit(f"FEC workflow stopped. {error}")
    except KeyboardInterrupt:
        sys.exit(130)
