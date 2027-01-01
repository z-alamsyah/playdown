#!/usr/bin/env python3
"""Expand [[icon]] / [[icon:14]] tokens in .dc.html files into inline stroke SVG. In place, idempotent.
usage: expand.py file.dc.html [...]"""
import json, re, sys, pathlib
ICONS = json.loads((pathlib.Path(__file__).parent / "icons.json").read_text())
PAT = re.compile(r"\[\[([a-z][a-z0-9-]*)(?::(\d+))?\]\]")
bad = False
for f in sys.argv[1:]:
    p = pathlib.Path(f); s = p.read_text()
    def rep(m):
        global bad
        n, sz = m.group(1), m.group(2)
        if n not in ICONS:
            print(f"{f}: unknown icon [[{n}]]", file=sys.stderr); bad = True; return m.group(0)
        cls = "i" + (f" s{sz}" if sz else "")
        return f'<svg class="{cls}" viewBox="0 0 24 24" aria-hidden="true">{ICONS[n].replace(chr(39), chr(34))}</svg>'
    out = PAT.sub(rep, s)
    if out != s: p.write_text(out)
sys.exit(1 if bad else 0)
