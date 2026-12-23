#!/usr/bin/env python3
"""Fails if a workspace crate depends on another workspace crate that
ARCHITECTURE.md §4 does not permit.

An architectural fitness check for invariant 22 (clear ownership and
boundaries), decision 0021. It reads the "Permitted internal dependencies"
table from ARCHITECTURE.md and the real graph from `cargo metadata`, so the
table stays the single statement of the rule. A crate whose cell says "All"
may depend on any workspace crate. Dev-dependencies are checked too.

    python3 scripts/check-crate-edges.py
"""
import json
import os
import re
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
text = open(os.path.join(ROOT, "ARCHITECTURE.md"), encoding="utf-8").read()
table = text.split("| Crate | Permitted internal dependencies |", 1)[1].split("\n\n", 1)[0]
permitted = {}
for line in table.splitlines()[2:]:
    cells = [cell.strip() for cell in line.strip().strip("|").split("|")]
    if len(cells) != 2:
        continue
    crate = cells[0].strip("`")
    allowed = cells[1]
    permitted[crate] = None if allowed.startswith("All") else set(re.findall(r"`([a-z][a-z0-9-]*)`", allowed))

metadata = json.loads(subprocess.check_output(
    ["cargo", "metadata", "--format-version", "1", "--no-deps"], cwd=ROOT))
members = {package["name"] for package in metadata["packages"]}
violations, unlisted = [], []
for package in metadata["packages"]:
    name = package["name"]
    internal = sorted({dep["name"] for dep in package["dependencies"] if dep["name"] in members} - {name})
    if name not in permitted:
        if internal:
            unlisted.append(f"{name} (depends on {', '.join(internal)})")
        continue
    if permitted[name] is None:
        continue
    for dependency in internal:
        if dependency not in permitted[name]:
            violations.append(f"{name} -> {dependency}")

for violation in violations:
    print("not permitted by ARCHITECTURE.md §4:", violation)
for crate in unlisted:
    print("crate missing from ARCHITECTURE.md §4:", crate)
print(f"{len(members)} workspace crates checked, {len(violations)} edges not permitted, {len(unlisted)} unlisted crates with internal dependencies")
sys.exit(1 if violations or unlisted else 0)
