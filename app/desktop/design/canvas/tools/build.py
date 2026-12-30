#!/usr/bin/env python3
"""Build canvas artboards from src/.
  src/boards/<Name>.html   one artboard: first line  <!-- board w=1440 h=900 title="..." page=main row=1 [theme=dark] [interactive] -->
                           optional <style>...</style> (artboard-only rules) and <script type="logic">...</script> (body of class Component)
  src/parts/<name>.html    partials, used as <<name a="1">> or <<name a="1">>body<</name>>
                           inside a partial: {$a} {$a|default} {$body} and {?a=value}text{/} ({?a}text{/} = when set, {?!a}text{/} = when unset)
  [[icon]] [[icon:16]]     Material glyphs from tools/icons.json
Writes project/<Name>.dc.html and project/canvas.json (layout from src/layout.json).
usage: build.py [Name ...]   (no names = all)"""
import json, re, sys, pathlib, datetime
sys.path.insert(0, str(pathlib.Path(__file__).parent))
from expand import expand
ROOT = pathlib.Path(__file__).parent.parent
SRC, OUT = ROOT / "src", ROOT / "project"
PARTS = {p.stem: p.read_text() for p in (SRC / "parts").glob("*.html")}
TAG = re.compile(r'<<([a-z][\w-]*)((?:\s+[\w-]+="[^"]*")*)\s*>>')
ARG = re.compile(r'([\w-]+)="([^"]*)"')
errs = []

def render(src, depth=0):
    if depth > 12: errs.append("include depth"); return src
    out, i = [], 0
    while True:
        m = TAG.search(src, i)
        if not m: out.append(src[i:]); break
        out.append(src[i:m.start()])
        name, args = m.group(1), dict(ARG.findall(m.group(2)))
        if name == "code":
            c = src.find("<</code>>", m.end())
            out.append(codeblock(src[m.end():c].strip("\n"), args)); i = c + 9; continue
        if name not in PARTS:
            errs.append(f"unknown part <<{name}>>"); i = m.end(); continue
        body, end = "", m.end()
        if "{$body}" in PARTS[name]:
            close, depthn, j = f"<</{name}>>", 1, m.end()
            opn = re.compile(r'<<' + re.escape(name) + r'(?:\s+[\w-]+="[^"]*")*\s*>>')
            while depthn:
                c = src.find(close, j)
                if c < 0: errs.append(f"unclosed <<{name}>>"); c = len(src); break
                o = opn.search(src, j)
                if o and o.start() < c: depthn += 1; j = o.end()
                else: depthn -= 1; j = c + len(close)
            body, end = src[m.end():c], (c + len(close) if c < len(src) else c)
        out.append(render(apply(PARTS[name], args, render(body, depth + 1)), depth + 1))
        i = end
    return "".join(out)

import html as _html
KW = r"\b(?:import|from|export|type|function|const|let|return|if|else|for|of|new|async|await|true|false|null|number|string|boolean|interface)\b"
def hl(line, lang):
    if lang == "ts": pat = re.compile(r'(?P<cm>//.*$|/\*.*?\*/)|(?P<st>"[^"]*"|\'[^\']*\'|`[^`]*`)|(?P<kw>' + KW + r')|(?P<fn>\b[A-Za-z_]\w*(?=\())|(?P<nm>\b\d+(?:\.\d+)?\b)')
    elif lang == "json": pat = re.compile(r'(?P<fn>"[^"]*"(?=\s*:))|(?P<st>"[^"]*")|(?P<nm>\b\d+(?:\.\d+)?\b)|(?P<kw>\b(?:true|false|null)\b)')
    elif lang == "md": pat = re.compile(r'(?P<kw>^#{1,6} .*$)|(?P<st>`[^`]*`)|(?P<fn>\[[^\]]*\]\([^)]*\))|(?P<cm>^---$|^[a-z]+:(?= ))')
    else: return _html.escape(line, quote=False)
    o, i = [], 0
    for m in pat.finditer(line):
        o.append(_html.escape(line[i:m.start()], quote=False)); k = m.lastgroup
        o.append(f'<span class="{k}">{_html.escape(m.group(0), quote=False)}</span>'); i = m.end()
    o.append(_html.escape(line[i:], quote=False)); return "".join(o)
def codeblock(text, a):
    """<<code lang="ts" start="1" cur="9" g="8:ga,9:gm" row="12:add,13:del" find="percent">> ... <</code>>  -> numbered, coloured lines"""
    start = int(a.get("start", 1)); cur = int(a.get("cur", 0)); lang = a.get("lang", "")
    g = dict(x.split(":") for x in a.get("g", "").split(",") if x); rowc = dict(x.split(":") for x in a.get("row", "").split(",") if x)
    find = a.get("find", ""); nonum = a.get("nonum")
    o = []
    for k, line in enumerate(text.split("\n")):
        n = start + k; cls = ["ln"]
        if n == cur: cls.append("cur")
        if str(n) in g: cls.append(g[str(n)])
        if str(n) in rowc: cls.append(rowc[str(n)])
        h = hl(line, lang)
        if find: h = re.sub("(" + re.escape(find) + ")(?![^<]*>)", r'<span class="fm">\1</span>', h)
        num = "" if nonum else f"<u>{n}</u>"
        o.append(f'<div class="{" ".join(cls)}">{num}<span>{h or " "}</span></div>')
    return "".join(o)

def apply(t, a, body):
    def cond(m):
        neg, k, eq, v, txt = m.group(1), m.group(2), m.group(3), m.group(4), m.group(5)
        if eq: ok = a.get(k, "") in v.split("|")
        else: ok = bool(a.get(k))
        return txt if ok != bool(neg) else ""
    t = re.sub(r'\{\?(!?)([\w-]+)(=?)([^}]*)\}(.*?)\{/\}', cond, t, flags=re.S)
    t = t.replace("{$body}", body)
    return re.sub(r'\{\$([\w-]+)(?:\|([^}]*))?\}', lambda m: a.get(m.group(1), m.group(2) or ""), t)

HEAD = re.compile(r'<!--\s*board\s+(.*?)-->', re.S)
def build(path):
    s = path.read_text(); name = path.stem
    h = HEAD.match(s.lstrip())
    if not h: errs.append(f"{name}: no board header"); return None
    meta = {k: (v[0] or v[1]) for k, v in ((k, (a, b)) for k, a, b in re.findall(r'([\w-]+)=(?:"([^"]*)"|(\S+))', h.group(1)))}
    flags = set(re.findall(r'(?<![\w="-])(interactive)(?![\w=])', h.group(1)))
    s = s.lstrip()[h.end():]
    style = "".join(re.findall(r'<style>(.*?)</style>', s, flags=re.S)); s = re.sub(r'<style>.*?</style>', '', s, flags=re.S)
    lg = re.search(r'<script type="logic">(.*?)</script>', s, flags=re.S); s = re.sub(r'<script type="logic">.*?</script>', '', s, flags=re.S)
    logic = lg.group(1).strip() if lg else "renderVals() { return {}; }"
    body, bad = expand(render(s).strip(), name)
    if bad: errs.append(f"{name}: unknown icons {sorted(set(bad))}")
    for m in re.finditer(r'<<[^>]{0,40}|\{\$[\w-]+|\{\?', body): errs.append(f"{name}: leftover macro {m.group(0)!r}")
    w, hgt = int(meta.get("w", 1440)), int(meta.get("h", 900))
    props = meta.get("props", "")
    dp = '{' + (props + ',' if props else '') + f'"$preview":{{"width":{w},"height":{hgt}}}' + '}'
    html = f'''<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>{meta.get("title", name)}</title>
<script src="./support.js"></script>
<link rel="stylesheet" href="tokens.css">
<link rel="stylesheet" href="chat.css">
<link rel="stylesheet" href="desk.css">
{'<link rel="stylesheet" href="v3.css">' + chr(10) if name.startswith("V3-") else ''}</head>
<body>
<x-dc>
<helmet>
<style>
body{{margin:0}}
{style.strip()}
</style>
</helmet>
{body}
</x-dc>
<script type="text/x-dc" data-dc-script data-props='{dp}'>
class Component extends DCLogic {{
{logic}
}}
</script>
</body>
</html>
'''
    (OUT / f"{name}.dc.html").write_text(html)
    return {"name": name, "w": w, "h": hgt, "title": meta.get("title", name), "interactive": bool(flags)}

def canvas(built):
    global SKIP
    lay = json.loads((SRC / "layout.json").read_text())
    info = {}
    for p in sorted((SRC / "boards").glob("*.html")):
        h = HEAD.match(p.read_text().lstrip()); d = h.group(1) if h else ""
        g = lambda k, dflt=None: (re.search(k + r'=(?:"([^"]*)"|(\S+))', d) or [None, dflt, None])
        w = re.search(r'\bw=(\d+)', d); hh = re.search(r'\bh=(\d+)', d); t = re.search(r'title="([^"]*)"', d)
        rd = re.search(r'\bradius=(\d+)', d)
        info[p.stem] = {"radius": int(rd.group(1)) if rd else 0, "w": int(w.group(1)) if w else 1440, "h": int(hh.group(1)) if hh else 900, "title": t.group(1) if t else p.stem, "interactive": bool(re.search(r'(?<![\w="-])interactive(?![\w=])', d))}
    boards, order, notes, pages = {}, [], {}, []
    GAP, ROWGAP, TITLE = 80, 120, 300
    for pg in lay["pages"]:
        pages.append({"id": pg["id"], "name": pg["name"]}); y = 0
        for ri, row in enumerate(pg["rows"]):
            x = 0; hmax = 0; names = [n for n in row["boards"] if n in info and n not in SKIP and (OUT / f"{n}.dc.html").exists()]
            if not names: continue
            if row.get("title") and len(names) > 1:
                notes[f"t-{pg['id']}-{ri}"] = {"x": 0, "y": y, "text": row["title"], "kind": "title1", "maxW": 1400, "page": pg["id"]}
                y += TITLE
            for n in names:
                b = info[n]; e = {"x": x, "y": y, "w": b["w"], "h": b["h"], "title": b["title"], "page": pg["id"]}
                if b["interactive"]: e["is_interactive"] = True
                if b["radius"]: e["radius"] = b["radius"]
                boards[f"{n}.dc.html"] = e; order.append(f"{n}.dc.html"); x += b["w"] + GAP; hmax = max(hmax, b["h"])
            y += hmax + ROWGAP
    if "Main.dc.html" in order: order.remove("Main.dc.html"); order.insert(0, "Main.dc.html")
    idx = {"v": 3, "createdOnFiles": {"v": 1, "at": lay["created"]}, "title": lay["title"], "launch": {"view": "canvas", "page": lay["pages"][0]["id"]},
           "pages": pages, "boards": boards, "order": order, "notes": notes, "designSystems": []}
    (OUT / "canvas.json").write_text(json.dumps(idx, indent=1))
    missing = [n for pg in lay["pages"] for r in pg["rows"] for n in r["boards"] if f"{n}.dc.html" not in boards]
    unlisted = [n for n in info if f"{n}.dc.html" not in boards]
    print(len(order), "boards in canvas.json;", "not built yet:", missing or "-", "; not in layout:", unlisted or "-")

SKIP = set()
for a in list(sys.argv[1:]):
    if a.startswith("--skip="): SKIP = set(a[7:].split(",")); sys.argv.remove(a)
names = sys.argv[1:]
files = [SRC / "boards" / f"{n}.html" for n in names] if names else sorted((SRC / "boards").glob("*.html"))
built = [build(f) for f in files]
def scope_css(css):
    """Prefix every selector with .pd so the sheet wins over the base reset in tokens.css (.pd button{...})."""
    css = re.sub(r'/\*.*?\*/', '', css, flags=re.S)
    def one(sel):
        sel = sel.strip()
        if not sel or sel.startswith('.pd') or sel in ('from', 'to') or sel.endswith('%'): return sel
        if re.match(r"\.(win|board|ref|v-app)\b", sel): return '.pd' + sel + ',.pd ' + sel
        return '.pd ' + sel
    return re.sub(r'(^|[{}])\s*([^{}@]+)\{', lambda m: m.group(1) + ','.join(one(x) for x in m.group(2).split(',')) + '{', css, flags=re.M)
if (SRC / "desk.css").exists(): (OUT / "desk.css").write_text("/* Playdown desktop v2 chrome. Built from src/desk.css. */\n" + scope_css((SRC / "desk.css").read_text()))
if (SRC / "v3.css").exists(): (OUT / "v3.css").write_text("/* Playdown desktop v3 shell: the tablet app at desktop density. Built from src/v3.css. */\n" + scope_css((SRC / "v3.css").read_text()))
canvas(built)
for e in errs: print("ERROR", e)
sys.exit(1 if errs else 0)
