#!/usr/bin/env python3
"""Licence texts of everything built into the iOS app -> ios/App/Licence.txt
(run again when Cargo.lock changes). Needs cargo and the crates downloaded (cargo fetch)."""
import json, pathlib, re, subprocess

root = pathlib.Path(__file__).resolve().parent.parent
meta = json.loads(subprocess.check_output(
    ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", "aarch64-apple-ios"], cwd=root))
pkgs = {p["id"]: p for p in meta["packages"]}
# What really gets linked: normal dependencies, not those of build scripts and tests
nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
seen, todo = set(), [meta["resolve"]["root"]]
while todo:
    i = todo.pop()
    if i in seen:
        continue
    seen.add(i)
    todo += [d["pkg"] for d in nodes[i]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
seen.discard(meta["resolve"]["root"])

texts, missing = {}, []
for p in sorted((pkgs[i] for i in seen), key=lambda p: p["name"]):
    folder = pathlib.Path(p["manifest_path"]).parent
    files = sorted(f for f in folder.iterdir() if re.match(r"(?i)(licen[sc]e|copying|notice|unlicense)", f.name) and f.is_file())
    # One of the licences offered is enough: MIT when there is a choice
    mit = [f for f in files if "MIT" in f.name.upper()]
    label = f'{p["name"]} {p["version"]} ({p["license"]})'
    if not files:
        missing.append(label)
    for f in (mit or files):
        texts.setdefault(re.sub(r"\s+\n", "\n", f.read_text(errors="replace")).strip(), []).append(label)

out = ["BOXBOXBOX\n\nOdvozeno z projektu Apexline (https://github.com/Pflegusch/apexline).\n"
       "Gran Turismo je ochranná známka Sony Interactive Entertainment. Aplikace s ní není nijak spojená.\n",
       (root / "LICENSE-MIT").read_text().strip()]
for t, who in texts.items():
    out.append("\n".join(who) + "\n\n" + t)
if missing:
    out.append("Bez přiloženého textu licence:\n" + "\n".join(missing))
(root / "ios/App/Licence.txt").write_text(("\n\n" + "-" * 60 + "\n\n").join(out) + "\n")
print(len(seen), "knihoven,", len(texts), "textů, bez textu:", missing)
