#!/usr/bin/env python3
"""Write design/COVERAGE.md from the four inventories, the nine coverage TSVs,
decisions-merged.md and manifest.json. Safe to run again."""
import collections, datetime, json, re
from pathlib import Path

CANVAS = Path(__file__).resolve().parent.parent
DESIGN = CANVAS.parent
KEYS = 'A B C1 C2 D E1 E2 S1 S2'.split()
AREAS = [('S', 'Shell'), ('C', 'Chat'), ('E', 'Editor'), ('P', 'Settings'), ('N', 'New in the Engine spec')]
STATUSES = ['drawn', 'behaviour', 'changed', 'removed']
ID = re.compile(r'^\|\s*([SCEPN]-\d{3})\s*\|')


def cells(line):
    return [c.strip().replace('\\|', '|') for c in re.split(r'(?<!\\)\|', line.strip())[1:-1]]


def esc(text):
    return re.sub(r'(?<!\\)\|', r'\\|', text)


def inventory():
    """ID -> (feature, third cell)."""
    out = {}
    for path in sorted((DESIGN / 'inventory').glob('[1-4]-*.md')):
        for line in path.read_text().splitlines():
            if ID.match(line):
                c = cells(line)
                if c[0] in out:
                    raise SystemExit(f'{c[0]} is listed twice in the inventories')
                out[c[0]] = (c[1], c[2] if len(c) > 2 else '')
    return out


def names(inv):
    seen = collections.Counter(f for f, _ in inv.values())
    out = {}
    for key, (feature, third) in inv.items():
        if seen[feature] > 1 and third:
            short = third if len(third) <= 60 else third[:60].rsplit(' ', 1)[0] + '...'
            feature = f'{feature} ({short})'
        out[key] = feature
    return out


def rows():
    out = {}
    for key in KEYS:
        for n, line in enumerate((CANVAS / 'coverage' / f'{key}.tsv').read_text().splitlines(), 1):
            if not line.strip():
                continue
            f = line.split('\t')
            if len(f) != 4:
                raise SystemExit(f'{key}.tsv line {n}: {len(f)} fields, not 4')
            rid, status, files, text = (x.strip() for x in f)
            if rid in out:
                raise SystemExit(f'{rid} has two coverage rows')
            boards = [b.strip().removesuffix('.dc.html') for b in files.split(',')
                      if b.strip() not in ('', '-')]
            out[rid] = (status, boards, text)
    return out


def artboards():
    manifest = json.loads((CANVAS / 'tools' / 'manifest.json').read_text())
    out = ['## Artboards', '']
    for page in manifest['pages']:
        out += [f"### {page['name']}", '', '| Artboard | Size | Title |', '|---|---|---|']
        for row in page['rows']:
            for name, w, h, title, *_ in row['boards']:
                path = CANVAS / 'project' / f'{name}.dc.html'
                if path.exists():
                    m = re.search(r'"\$preview"\s*:\s*\{\s*"width"\s*:\s*(\d+)\s*,\s*"height"\s*:\s*(\d+)',
                                  path.read_text())
                    size = f'{m[1]}x{m[2]}' if m else 'no $preview'
                else:
                    size = 'not written yet'
                out.append(f'| {name} | {size} | {esc(title)} |')
        out.append('')
    return out


def main():
    inv, cov = inventory(), rows()
    missing, extra = sorted(set(inv) - set(cov)), sorted(set(cov) - set(inv))
    if missing or extra:
        print('warning: no coverage row for', missing, '; rows without an inventory ID:', extra)
    feature = names(inv)
    out = ['# Playdown desktop design: coverage of the feature inventory', '',
           'One row for every feature in the four inventory files: where it lives in the design artboards, and its status.  ',
           f'Canvas folder: `{CANVAS}`. Built by `canvas/tools/build_coverage.py` on {datetime.date.today()}.',
           '', '## Counts', '']
    out += ['| Status | ' + ' | '.join(a for a, _ in AREAS) + ' | Total |', '|---' * (len(AREAS) + 2) + '|']
    count = collections.Counter((cov[i][0], i[0]) for i in inv if i in cov)
    for s in STATUSES:
        n = [count[s, a] for a, _ in AREAS]
        out.append(f'| {s} | ' + ' | '.join(map(str, n)) + f' | {sum(n)} |')
    totals = [sum(count[s, a] for s in STATUSES) for a, _ in AREAS]
    out.append('| Total | ' + ' | '.join(map(str, totals)) + f' | {sum(totals)} |')
    out += ['', f'Grand total: {sum(totals)} features.', '', "## Needs the user's decision", '',
            (CANVAS / 'coverage' / 'decisions-merged.md').read_text().rstrip(), '']
    out += artboards()
    for area, label in AREAS:
        ids = sorted(i for i in inv if i[0] == area and i in cov)
        out += [f'## {area}: {label} ({len(ids)})', '', '| ID | Feature | Where it lives | Status |', '|---|---|---|---|']
        for i in ids:
            status, boards, text = cov[i]
            where = f"{', '.join(boards) or '-'}: {text}"
            out.append(f'| {i} | {esc(feature[i])} | {esc(where)} | {status} |')
        out.append('')
    (DESIGN / 'COVERAGE.md').write_text('\n'.join(out))
    print(f'wrote {DESIGN / "COVERAGE.md"}: {sum(totals)} rows')


if __name__ == '__main__':
    main()
