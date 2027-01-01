#!/usr/bin/env python3
"""Build project/canvas.json from tools/manifest.json. Only boards whose file exists are listed.
Sizes come from each file's $preview when present. Prints the files listed."""
import json, re, pathlib, sys
here = pathlib.Path(__file__).parent; proj = here.parent / "project"
m = json.loads((here / "manifest.json").read_text())
boards, order, notes, pages = {}, [], {}, []
GAP, ROWGAP, TITLE = 80, 120, 300
for pg in m["pages"]:
    pages.append({"id": pg["id"], "name": pg["name"]})
    y = 0
    for ri, row in enumerate(pg["rows"]):
        x = 0; hmax = 0; any_ = False
        for b in row["boards"]:
            name, w, h, title = b[0], b[1], b[2], b[3]
            f = proj / f"{name}.dc.html"
            if f.exists():
                mm = re.search(r'"\$preview"\s*:\s*\{\s*"width"\s*:\s*(\d+)\s*,\s*"height"\s*:\s*(\d+)', f.read_text())
                if mm: w, h = int(mm.group(1)), int(mm.group(2))
                e = {"x": x, "y": y, "w": w, "h": h, "title": title, "page": pg["id"]}
                if len(b) > 4: e["is_interactive"] = True
                boards[f"{name}.dc.html"] = e; order.append(f"{name}.dc.html"); any_ = True
            x += w + GAP; hmax = max(hmax, h)
        if row["title"] and len(row["boards"]) > 1 and any_:
            notes[f"t-{pg['id']}-{ri}"] = {"x": 0, "y": y - TITLE, "text": row["title"], "kind": "title1", "maxW": min(x - GAP, 4000), "page": pg["id"]}
        y += hmax + ROWGAP + TITLE
if "Main.dc.html" in order:
    order.remove("Main.dc.html"); order.insert(0, "Main.dc.html")
idx = {"v": 3, "createdOnFiles": {"v": 1, "at": m["created"]}, "title": m["title"], "launch": {"view": "canvas", "page": "p2"},
       "pages": pages, "boards": boards, "order": order, "notes": notes, "designSystems": []}
(proj / "canvas.json").write_text(json.dumps(idx, indent=1))
print(len(order), "boards:", " ".join(o[:-8] for o in order))
