#!/usr/bin/env python3
"""Fails if a relative Markdown link in the repository points at a missing file.

A documentation fitness check (decision 0021): moved or renamed documents must
not leave dangling links. Anchors are not checked. Run from anywhere:

    python3 scripts/check-doc-links.py
"""
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SKIP = {"target", "node_modules", ".git", "dist", ".grundyoke"}
LINK = re.compile(r"\]\(([^)\s]+)\)")
FENCE = re.compile(r"^(```|~~~)")

broken = []
checked = 0
for directory, names, files in os.walk(ROOT):
    names[:] = [name for name in names if name not in SKIP]
    for name in files:
        if not name.endswith(".md"):
            continue
        path = os.path.join(directory, name)
        in_fence = False
        with open(path, encoding="utf-8") as handle:
            for number, line in enumerate(handle, 1):
                if FENCE.match(line.strip()):
                    in_fence = not in_fence
                if in_fence:
                    continue
                for target in LINK.findall(line):
                    if re.match(r"^[a-z][a-z0-9+.-]*:", target) or target.startswith(("#", "/")):
                        continue
                    target = target.split("#", 1)[0]
                    if not target:
                        continue
                    checked += 1
                    if not os.path.exists(os.path.normpath(os.path.join(directory, target))):
                        broken.append(f"{os.path.relpath(path, ROOT)}:{number}: {target}")

for entry in broken:
    print(entry)
print(f"{checked} relative links checked, {len(broken)} broken")
sys.exit(1 if broken else 0)
