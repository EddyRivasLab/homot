#!/usr/bin/env python3
"""Writes licenses.txt: every crate compiled into homot, with its licence.

Run from the workspace after changing dependencies:  python3 crates/homot-app/gen-licenses.py
For distribution, use cargo-about to include the full licence texts.
"""
import json, pathlib, subprocess

here = pathlib.Path(__file__).resolve().parent
meta = json.loads(subprocess.check_output(
    ["cargo", "metadata", "--format-version", "1", "--manifest-path", str(here / "Cargo.toml")]))
pkgs = {p["id"]: p for p in meta["packages"]}
nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
root = next(p["id"] for p in meta["packages"] if p["name"] == "homot")

# normal (non-dev, non-build) dependencies reachable from homot
seen, stack = set(), [root]
while stack:
    pid = stack.pop()
    if pid in seen:
        continue
    seen.add(pid)
    for d in nodes[pid]["deps"]:
        if any(k["kind"] is None for k in d["dep_kinds"]):
            stack.append(d["pkg"])

rows = sorted((pkgs[i]["name"], pkgs[i]["version"], pkgs[i].get("license") or "see crate")
              for i in seen if pkgs[i]["source"])
out = ["Homot uses the following open-source Rust crates:", ""]
out += [f"{n} {v}: {l}" for n, v, l in rows]
(here / "licenses.txt").write_text("\n".join(out) + "\n")
print(f"{len(rows)} crates -> licenses.txt")
