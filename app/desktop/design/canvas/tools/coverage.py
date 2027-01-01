#!/usr/bin/env python3
"""Merge coverage/*.tsv into design/COVERAGE.md and check it.
Checks: every inventory ID exactly once; status is one of four; board exists in project/canvas.json; removed rows cite a spec chapter.
usage: python3 tools/coverage.py [--write]"""
import sys, re, json, pathlib, collections
here = pathlib.Path(__file__).resolve().parent.parent
ids = [l.split("\t") for l in (here / "tools/ids.tsv").read_text().splitlines() if l.strip()]
names = {r[0]: r[1] for r in ids}
order = {r[0]: i for i, r in enumerate(ids)}
boards = {k[:-8] for k in json.loads((here / "project/canvas.json").read_text())["boards"]}
rows = {}; dup = collections.defaultdict(list); bad = []
for f in sorted((here / "coverage").glob("*.tsv")):
    for n, l in enumerate(f.read_text().splitlines(), 1):
        if not l.strip() or l.startswith("#"): continue
        p = l.split("\t")
        if len(p) < 4: bad.append(f"{f.name}:{n}: needs 4 columns"); continue
        i, st, b, spot = p[0].strip(), p[1].strip().lower(), p[2].strip(), "\t".join(p[3:]).strip()
        if i not in names: bad.append(f"{f.name}:{n}: unknown ID {i}"); continue
        if st not in ("drawn", "behaviour", "changed", "removed"): bad.append(f"{f.name}:{n}: bad status {st}"); continue
        if (st == "drawn" and b not in boards) or (st == "changed" and b not in boards and b not in ("-", "")): bad.append(f"{f.name}:{n}: {i} names board '{b}' which is not on the canvas")
        if st == "behaviour" and b not in boards and b not in ("-", ""): bad.append(f"{f.name}:{n}: {i} names board '{b}' which is not on the canvas")
        if st == "removed" and not re.search(r"(spec|ch\.?|chapter)\s*\.?\s*(\d|R\d)", spot, re.I): bad.append(f"{f.name}:{n}: {i} removed without a spec chapter")
        if i in rows: dup[i].append(f.name)
        else: rows[i] = (st, b, spot, f.name)
missing = [i for i in names if i not in rows]
cnt = collections.Counter(r[0] for r in rows.values())
print(f"{len(names)} IDs; placed {len(rows)}; missing {len(missing)}; duplicated {len(dup)}; other problems {len(bad)}")
print("by status:", dict(cnt))
if missing: print("missing:", " ".join(missing[:60]), "…" if len(missing) > 60 else "")
for i, fs in list(dup.items())[:40]: print("duplicate:", i, rows[i][3], fs)
for b in bad[:60]: print(b)
if "--write" in sys.argv:
    dec = (here / "coverage/decisions.md")
    out = ["# Playdown desktop v2: coverage", "",
           f"Every inventory ID ({len(names)}) appears once. Counts: " + ", ".join(f"{k} {cnt[k]}" for k in ("drawn", "behaviour", "changed", "removed")) + ".", "",
           "- **drawn**: visible on the named artboard, at the named spot.", "- **behaviour**: nothing to draw; the rule is stated.",
           "- **changed**: drawn, but different from the inventory; what and why is stated.", "- **removed**: the spec removes it; the chapter is cited.", ""]
    if dec.exists(): out += [dec.read_text().strip(), ""]
    out += ["## All IDs", "", "| ID | Feature | Where (artboard, spot) | Status |", "|---|---|---|---|"]
    esc = lambda s: s.replace("|", "\\|")
    for i in sorted(rows, key=lambda k: order[k]):
        st, b, spot, _ = rows[i]
        where = (b + ": " if b and b != "-" else "") + spot
        out.append(f"| {i} | {esc(names[i])} | {esc(where)} | {st} |")
    (here.parent / "COVERAGE.md").write_text("\n".join(out) + "\n")
    print("wrote", here.parent / "COVERAGE.md")
sys.exit(1 if (missing or dup or bad) else 0)
