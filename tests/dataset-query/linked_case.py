#!/usr/bin/env python3
"""The committee-label case for decision 0019 (pinned links as query sources).

Drives `grundyoke call` and `grundyoke observe`, the operator's interfaces,
with no model. It needs a **copy** of a state that holds the retained FEC
case from work item 0010:

- revision 1: an INDIV 2026 prefix; revision 2: Committee Master 2026;
- link 1: revision 1 CMTE_ID -> revision 2 CMTE_ID;
- saved result 1: (contributor_state, recipient_committee, transaction_count),
  read from revision 1; view 69 over it;
- the retained 2018 INDIV archive (SHA-256 9de143ee...), which this script
  publishes as a 20,000-row prefix for the incompatible-cycle check.

The script adds runs, a revision, saved results, and a view to that state.
It exits nonzero at the first failed check.

usage: linked_case.py GRUNDYOKE STATE
"""
import json
import subprocess
import sys

GY, STATE = sys.argv[1:3]
CHECKS = 0


def tool(mode, name, args, expect_error=False):
    proc = subprocess.run(
        [GY, "--state", STATE, mode, name, json.dumps(args)], capture_output=True, text=True
    )
    if expect_error:
        assert proc.returncode != 0, f"{name} {args} unexpectedly succeeded"
        return proc.stderr
    assert proc.returncode == 0, f"{name} {args}: {proc.stderr[-2000:]}"
    value = json.loads(proc.stdout)
    return value.get("output", value)


def call(name, args, **kw):
    return tool("call", name, args, **kw)


def observe(name, args):
    return tool("observe", name, args)


def check(label, condition, detail=""):
    global CHECKS
    CHECKS += 1
    print(("ok   " if condition else "FAIL ") + label + (f" -- {detail}" if detail else ""))
    if not condition:
        sys.exit(1)


def rows_of(result_id):
    page = observe("result_page", {"result": result_id, "limit": 1000})
    return [c["name"] for c in page["columns"]], page["rows"]


# 1. Discovery: the catalog's link entries carry fields, datasets, and cycle.
catalog = observe("dataset_catalog", {})
link1 = next(link for link in catalog["links"] if link["link_id"] == 1)
check(
    "catalog link 1 names its fields, datasets, and cycle",
    link1["left"] == {"revision": 1, "field": "CMTE_ID", "dataset": "fec_individual_contributions"}
    and link1["right"]["dataset"] == "fec_committee_master"
    and link1["right"]["field"] == "CMTE_ID"
    and link1["cycle"] == "2026",
    json.dumps(link1),
)
detail = observe("dataset_catalog", {"result": 1})
check(
    "result 1 detail lists link 1 as usable from revision 1",
    detail["read_from_revision"] == 1 and [l["link_id"] for l in detail["links"]] == [1],
    json.dumps(detail["links"]),
)
link_detail = observe("dataset_catalog", {"link": 1})
names = [c["name"] for c in link_detail["columns"]]
check("link 1 detail lists ref_ columns", "ref_CMTE_NM" in names and "ref_source_line" in names)

# 2. Label result 1 through link 1 and save it.
original_columns, original = rows_of(1)
labeled = call(
    "dataset_query",
    {
        "result": 1,
        "link": 1,
        "on": "recipient_committee",
        "save": True,
        "max_rows": 40,
        "label": "Top state-committee pairs with committee names",
        "sql": "SELECT contributor_state, recipient_committee, transaction_count, ref_CMTE_NM, "
        "ref_source_line, coalesce(ref_CMTE_NM || ' (' || recipient_committee || ')', "
        "recipient_committee || ' (not in revision 2)') AS committee_label "
        "FROM dataset ORDER BY result_row",
    },
)["result"]
saved = labeled["saved"]
print("     labeled result", saved["result_id"], "attempt", labeled.get("attempt_id"))
print("     coverage:", saved["coverage_note"])
columns, rows = rows_of(saved["result_id"])
check(
    "eight rows keep state, committee ID, count, and order",
    [row[:3] for row in rows] == original,
    json.dumps(rows),
)
check(
    "every committee is named",
    all(row[3] for row in rows),
    json.dumps(sorted({(row[1], row[3]) for row in rows})),
)
check(
    "match counts are recorded over the linked relation",
    labeled["matches"]["rows"] == 8
    and labeled["matches"]["matched"] == 8
    and labeled["matches"]["unmatched"] == 0,
    json.dumps(labeled["matches"]),
)
receipt = observe("dataset_catalog", {"result": saved["result_id"]})["saved_result"]
check(
    "the saved result records result 1 and link 1",
    receipt["source"] == {"revision": None, "result": 1, "link": 1},
    json.dumps(receipt["source"]),
)
check(
    "the query receipt pins the reference revision",
    labeled["source"]["reference"]["revision_id"] == 2
    and labeled["source"]["link"]["link_id"] == 1
    and labeled["source"]["on"] == "recipient_committee",
)
check("coverage names both sides", "first 100,000 rows" in saved["coverage_note"]
      and "joined by link 1" in saved["coverage_note"] and "cm.txt" in saved["coverage_note"])
check("source lines lead back to Committee Master", all(isinstance(row[4], int) for row in rows))

# 3. The graph: a new view over the labeled result; view 69 is untouched.
view = call(
    "view_save",
    {
        "title": "Top 8 contributor-state to recipient-committee pairs, with committee names",
        "result": saved["result_id"],
        "kind": "connections",
        "source": "contributor_state",
        "target": "committee_label",
        "detail": "transaction_count",
    },
)["result"]
reopened = observe("view_catalog", {"view": view["view_id"]})
check(
    "the new view reopens over the labeled result",
    reopened["result_id"] == saved["result_id"] and reopened["spec"]["target"] == "committee_label",
    f"view {view['view_id']}",
)
old = observe("view_catalog", {"view": 69})
check("view 69 still reopens over result 1", old["result_id"] == 1)

# 4. An unmatched ID and two committees sharing one name.
fixture = call(
    "dataset_query",
    {
        "revision": 1,
        "save": True,
        "label": "Test fixture: shared name and unmatched ID",
        "sql": "SELECT * FROM (VALUES ('AA', 'C00870998', 3), ('BB', 'C00917948', 2), "
        "('CC', 'C99999999', 1)) AS v(contributor_state, recipient_committee, transaction_count)",
    },
)["result"]["saved"]["result_id"]
edge = call(
    "dataset_query",
    {
        "result": fixture,
        "link": 1,
        "on": "recipient_committee",
        "sql": "SELECT recipient_committee, ref_CMTE_NM, coalesce(ref_CMTE_NM || ' (' || "
        "recipient_committee || ')', recipient_committee || ' (not in revision 2)') AS label "
        "FROM dataset ORDER BY result_row",
    },
)["result"]
check(
    "the unmatched ID stays visible and counted",
    edge["rows"][2] == ["C99999999", None, "C99999999 (not in revision 2)"]
    and edge["matches"]["unmatched"] == 1
    and edge["matches"]["unmatched_keys"] == ["C99999999"],
    json.dumps(edge["matches"]),
)
check(
    "two committees with one name stay distinct",
    edge["rows"][0][1] == edge["rows"][1][1] and edge["rows"][0][2] != edge["rows"][1][2],
    json.dumps(edge["rows"][:2]),
)

# 5. An incompatible cycle: a 2018 result cannot use the 2026 link.
revision = call(
    "fec_publish_table",
    {
        "cycle": 2018,
        "definition": 2,
        "max_rows": 20000,
        "sha256": "9de143ee9ef2ee0af9306e97b7b900de170cbfd4f1cef444b75ae1b26623ae6c",
    },
)["result"]["revision_id"]
result_2018 = call(
    "dataset_query",
    {
        "revision": revision,
        "save": True,
        "label": "Top state-committee pairs, 2018 prefix",
        "sql": "SELECT STATE AS contributor_state, CMTE_ID AS recipient_committee, "
        "count(*) AS transaction_count FROM dataset GROUP BY 1, 2 "
        "ORDER BY transaction_count DESC LIMIT 8",
    },
)["result"]["saved"]["result_id"]
error = call(
    "dataset_query",
    {"result": result_2018, "link": 1, "on": "recipient_committee", "sql": "SELECT * FROM dataset"},
    expect_error=True,
)
check(
    "the 2018 result is refused and the needed reference is named",
    "fec_committee_master revision for cycle 2018" in error and "is needed" in error,
    error.strip().splitlines()[-1][:400],
)
detail_2018 = observe("dataset_catalog", {"result": result_2018})
check(
    "the 2018 result's catalog detail says what is missing",
    detail_2018["links"] == [] and "cycle 2018" in detail_2018["links_note"],
    detail_2018["links_note"][:300],
)

# 6. A whole revision through its link.
whole = call(
    "dataset_query",
    {
        "revision": 1,
        "link": 1,
        "sql": "SELECT count(*) AS rows, count(ref_CMTE_NM) AS named, "
        "count(DISTINCT CMTE_ID) AS committees FROM dataset",
    },
)["result"]
check(
    "a linked revision reads every row",
    whole["rows"][0][0] == 100000 and whole["rows"][0][1] == 100000,
    json.dumps(whole["rows"]) + " matches " + json.dumps(whole["matches"]),
)

# 7. Guard and argument errors stay explicit.
refused = call(
    "dataset_query",
    {"result": 1, "link": 1, "on": "recipient_committee", "sql": "SELECT * FROM fec_committee_master"},
    expect_error=True,
)
check("the reference table is still not nameable", "denied" in refused or "refused" in refused)
no_on = call(
    "dataset_query", {"result": 1, "link": 1, "sql": "SELECT 1 FROM dataset"}, expect_error=True
)
check("a missing on column says what to give", "give on" in no_on and "result 1 has no column" in no_on, no_on.strip().splitlines()[-1][:200])

wrong_on = call(
    "dataset_query",
    {"result": 1, "link": 1, "on": "contributor_state", "sql": "SELECT * FROM dataset"},
)["result"]
check(
    "a join column that matches nothing is flagged",
    wrong_on["matches"]["matched"] == 0 and "contributor_state" in wrong_on["matches"].get("warning", ""),
    wrong_on["matches"].get("warning", ""),
)

print(f"\n{CHECKS} checks passed; labeled result {saved['result_id']}, view {view['view_id']}")
