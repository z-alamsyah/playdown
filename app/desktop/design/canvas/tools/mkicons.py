#!/usr/bin/env python3
"""Build icons.json from the Material Icons font that ships with Flutter (the same glyphs the mobile app draws).
usage: mkicons.py   (needs fontTools: run with the venv python)"""
import re, json, pathlib, sys
from fontTools.ttLib import TTFont
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
FL = pathlib.Path('/opt/homebrew/share/flutter')
font = TTFont(FL/'bin/cache/artifacts/material_fonts/MaterialIcons-Regular.otf')
cmap = font.getBestCmap(); gs = font.getGlyphSet(); upm = font['head'].unitsPerEm
src = (FL/'packages/flutter/lib/src/material/icons.dart').read_text()
cp = {m.group(1): int(m.group(2), 16) for m in re.finditer(r"static const IconData (\w+) = IconData\(\s*0x([0-9a-f]+),\s*fontFamily: 'MaterialIcons'", src)}
WANT = json.loads((pathlib.Path(__file__).parent/'iconmap.json').read_text())
out = {}; bad = []
for short, name in WANT.items():
    if name not in cp or cp[name] not in cmap: bad.append(short+':'+name); continue
    pen = SVGPathPen(gs, ntos=lambda v: ('%.1f' % v).rstrip('0').rstrip('.'))
    s = 24.0/upm
    gs[cmap[cp[name]]].draw(TransformPen(pen, (s, 0, 0, -s, 0, 24)))
    out[short] = "<path d='%s'/>" % pen.getCommands()
(pathlib.Path(__file__).parent/'icons.json').write_text(json.dumps(out, indent=0))
print(len(out), 'icons;', 'missing:', bad, 'upm', upm, 'asc', font['hhea'].ascent, font['hhea'].descent)
