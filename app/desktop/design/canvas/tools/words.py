#!/usr/bin/env python3
"""Count chrome words at rest on full-window boards (root .win).
Not counted: session content (.chatpane), file content (.code .prev .term .webpage .sres), names of sessions, files, folders (.ell, .jump),
note and history text (.nt .hrow), things not at rest (.tip .menu .pop .dlg .toast .scrim .cover), field values."""
import sys, re, pathlib
from html.parser import HTMLParser
EX = {"chatpane","code","prev","term","webpage","sres","ell","jump","nt","hrow","tip","menu","pop","dlg","toast","scrim","cover","pal","gone"}
VOID = {"br","img","input","hr","meta","link","path","circle","rect","line"}
class P(HTMLParser):
    def __init__(s): super().__init__(); s.st=[]; s.words=[]; s.root=None
    def handle_starttag(s, tag, attrs):
        a=dict(attrs); cls=set((a.get("class") or "").split())
        if s.root is None and "pd" in cls: s.root=cls
        skip = bool(cls & EX) or tag in ("svg","style","script","helmet","textarea","title")
        if tag not in VOID: s.st.append((tag, skip))
    def handle_endtag(s, tag):
        for i in range(len(s.st)-1,-1,-1):
            if s.st[i][0]==tag: del s.st[i:]; break
    def handle_data(s, d):
        if any(k for _,k in s.st): return
        if not any(t=="x-dc" for t,_ in s.st): return
        s.words += [w for w in re.findall(r"[^\s·]+", d) if re.search(r"[A-Za-z]", w) and "{{" not in w]
here=pathlib.Path(__file__).resolve().parent.parent
for f in sorted((here/"project").glob("*.dc.html")):
    p=P(); p.feed(f.read_text())
    if p.root and "win" in p.root: print(f"{f.stem:18} {len(p.words):3}  {' '.join(p.words)[:150]}")
