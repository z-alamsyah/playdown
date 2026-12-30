#!/usr/bin/env python3
"""Expand [[icon]] / [[icon:18]] tokens into inline SVG (Material glyphs from tools/icons.json). In place, idempotent.
usage: expand.py file.html [...]   or import expand(text)"""
import json, re, sys, pathlib
ICONS = json.loads((pathlib.Path(__file__).parent / "icons.json").read_text())
PAT = re.compile(r"\[\[([a-z][a-z0-9-]*)(?::(\d+))?\]\]")
def expand(s, where=""):
    bad = []
    def rep(m):
        n, sz = m.group(1), m.group(2) or "20"
        if n not in ICONS:
            bad.append(n); return m.group(0)
        return f'<svg class="i" width="{sz}" height="{sz}" viewBox="0 0 24 24" aria-hidden="true">{ICONS[n].replace(chr(39), chr(34))}</svg>'
    out = PAT.sub(rep, s)
    for n in bad: print(f"{where}: unknown icon [[{n}]]", file=sys.stderr)
    return out, bad
if __name__ == "__main__":
    fail = False
    for f in sys.argv[1:]:
        p = pathlib.Path(f); s = p.read_text(); out, bad = expand(s, f)
        if out != s: p.write_text(out)
        fail = fail or bool(bad)
    sys.exit(1 if fail else 0)
