#!/usr/bin/env python3
"""Writes lib/kit/file_icon_shapes.dart from the SVGs of Material Icon Theme (MIT).

  npm pack material-icon-theme && tar xzf material-icon-theme-*.tgz
  python3 tool/file_icons.py package/icons > lib/kit/file_icon_shapes.dart

Only the icons in NAMES. To add one: its name here, and its files in file_icon.dart.
"""
import re, sys
import xml.etree.ElementTree as ET

NAMES = '''android astro audio bun c certificate claude cmake console cpp csharp css dart database diff docker
document elixir eslint exe file font git github-actions-workflow gitlab go gradle graphql h hpp html http image java
javascript jest json jupyter key kotlin less license lock log lua makefile markdown next nginx nodejs npm objective-c
pdf perl php playwright pnpm powerpoint powershell prettier prisma proto python r react react_ts readme ruby rust sass
scala settings solidity svelte svg swift table tailwindcss terraform test-js test-ts toml tsconfig typescript
typescript-def video vite vitest vue webpack word xml yaml yarn zig zip'''.split()

COUNT = dict(M=2, L=2, H=1, V=1, C=6, S=4, Q=4, T=2, A=7, Z=0)


def num(v):
    s = f'{v:.2f}'.rstrip('0').rstrip('.')
    return '0' if s in ('-0', '') else re.sub(r'^(-?)0\.', r'\1.', s)


def plain(d, k, dx, dy):
    """Absolute M L C Q A Z in a box of 24; the app reads no more than that."""
    out, i, cmd = [], 0, None
    x = y = sx = sy = 0.0
    last = None  # the handle that S and T mirror
    number = re.compile(r'[\s,]*([-+]?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?)')
    flag = re.compile(r'[\s,]*([01])')
    sep = re.compile(r'[\s,]*')
    P = lambda a, b: f'{num((a - dx) * k)} {num((b - dy) * k)}'
    while True:
        i = sep.match(d, i).end()
        if i >= len(d):
            break
        if d[i].isalpha():
            cmd = d[i]
            i += 1
        up, rel = cmd.upper(), cmd.islower()
        a = []
        for n in range(COUNT[up]):
            m = (flag if up == 'A' and n in (3, 4) else number).match(d, i)
            a.append(float(m[1]))
            i = m.end()
        ox, oy = (x, y) if rel else (0, 0)
        keep = None
        if up == 'Z':
            out.append('Z')
            x, y = sx, sy
        elif up in 'ML':
            x, y = ox + a[0], oy + a[1]
            out.append(up + P(x, y))
            if up == 'M':
                sx, sy, cmd = x, y, 'l' if rel else 'L'
        elif up in 'HV':
            x, y = (ox + a[0], y) if up == 'H' else (x, oy + a[0])
            out.append('L' + P(x, y))
        elif up in 'CS':
            if up == 'S':
                h = (2 * x - last[1], 2 * y - last[2]) if last and last[0] == 'C' else (x, y)
                a = [h[0] - ox, h[1] - oy] + a
            p = [(ox + a[j], oy + a[j + 1]) for j in (0, 2, 4)]
            out.append('C' + ' '.join(P(*q) for q in p))
            x, y = p[2]
            keep = ('C', *p[1])
        elif up in 'QT':
            if up == 'T':
                h = (2 * x - last[1], 2 * y - last[2]) if last and last[0] == 'Q' else (x, y)
                a = [h[0] - ox, h[1] - oy] + a
            p = [(ox + a[j], oy + a[j + 1]) for j in (0, 2)]
            out.append('Q' + ' '.join(P(*q) for q in p))
            x, y = p[1]
            keep = ('Q', *p[0])
        elif up == 'A':
            x, y = ox + a[5], oy + a[6]
            out.append(f'A{num(a[0] * k)} {num(a[1] * k)} {num(a[2])} {int(a[3])} {int(a[4])} {P(x, y)}')
        last = keep
    return ''.join(out).replace(' -', '-')


def shape(e):
    f = lambda n: float(e.get(n, 0))
    tag = e.tag.split('}')[1]
    if tag == 'path':
        return e.get('d')
    if tag == 'rect':
        return f'M{f("x")} {f("y")}h{f("width")}v{f("height")}h{-f("width")}z'
    if tag in ('circle', 'ellipse'):
        rx, ry = (f('r'), f('r')) if e.get('r') else (f('rx'), f('ry'))
        return f'M{f("cx") - rx} {f("cy")}a{rx} {ry} 0 1 1 {2 * rx} 0a{rx} {ry} 0 1 1 {-2 * rx} 0z'
    sys.exit(f'{tag} is not read')


def colour(e, grads, given):
    c = e.get('fill') or dict(re.findall(r'([\w-]+):([^;]+)', e.get('style', ''))).get('fill') or given
    if m := re.match(r'url\(#(.+)\)', c):
        c = grads[m[1]]
    if c == 'none':
        return None
    c = {'white': '#fff', 'black': '#000', 'red': '#f00'}.get(c, c).lstrip('#')
    c = ''.join(ch * 2 for ch in c) if len(c) == 3 else c
    a = round(255 * float(e.get('fill-opacity', 1)) * float(e.get('opacity', 1)))
    return f'0x{a:02X}{c.upper()}'


def main(folder):
    print('// Made by tool/file_icons.py; do not edit. Shapes from Material Icon Theme,')
    print('// Copyright (c) 2025 Material Extensions, MIT: lib/kit/assets/material-icon-theme.LICENSE.\n')
    print('/// Colours with their SVG paths, in a box of 24.')
    print('const fileIconShapes = <String, List<(int, String)>>{')
    for name in NAMES:
        root = ET.parse(f'{folder}/{name}.svg').getroot()
        bx, by, w, h = map(float, root.get('viewBox').split())
        k = 24 / max(w, h)
        grads = {}
        for g in root.iter():
            if g.tag.endswith('Gradient') and len(g):
                mid = g[len(g) // 2]
                grads[g.get('id')] = mid.get('stop-color')
        parts = []

        def walk(e, given):
            if e.get('transform') or e.get('stroke'):
                sys.exit(f'{name}: transform and stroke are not read')
            tag = e.tag.split('}')[1]
            if tag == 'defs':
                return
            c = colour(e, grads, given)
            if tag in ('svg', 'g'):
                for x in e:
                    walk(x, e.get('fill') or given)
            elif c:
                parts.append((c, plain(shape(e), k, bx, by)))

        walk(root, '#000')
        print(f"  '{name}': [" + ', '.join(f"({c}, '{d}')" for c, d in parts) + '],')
    print('};')


main(sys.argv[1])
