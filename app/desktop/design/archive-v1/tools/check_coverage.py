#!/usr/bin/env python3
"""Prove design/COVERAGE.md is complete. Exit 1 on any failure.
The spot-check of quoted phrases only warns."""
import collections, html, re, sys
from pathlib import Path
from build_coverage import AREAS, CANVAS, DESIGN, ID, STATUSES, cells, inventory

EXPECTED = {'S': 279, 'C': 152, 'E': 156, 'P': 169, 'N': 57}
SPOT = Path('/tmp/playdown/'
            'drawn-spotcheck.txt')
failed = False


def report(n, title, bad):
    global failed
    failed |= bool(bad)
    print(f"{'FAIL' if bad else 'PASS'} {n}. {title}" + (': ' + '; '.join(bad) if bad else ''))


def norm(text):
    return ' '.join(text.split()).lower()


def visible(name, seen=()):
    """Text of an artboard and the pieces it imports, in two joinings of inline tags."""
    path = CANVAS / 'project' / f'{name}.dc.html'
    if name in seen or not path.exists():
        return []
    src = path.read_text()
    src = re.sub(r'<!--.*?-->', ' ', src, flags=re.S)
    src = re.sub(r'<(style|script|svg)\b.*?</\1\s*>', ' ', src, flags=re.S | re.I)
    # placeholder and value text shows on screen although it is not between tags
    shown = ' '.join(m[1] for m in re.findall(r'\b(?:placeholder|value)=(["\'])(.*?)\1', src))
    out = [norm(html.unescape(re.sub(r'<[^>]*>', glue, src) + ' ' + shown)) for glue in (' ', '')]
    for piece in re.findall(r'<dc-import\b[^>]*?\bname="([^"]+)"', src):
        out += visible(piece, seen + (name,))
    return out


def phrases(text):
    found = re.findall(r'"([^"]+)"|“([^”]+)”|(?<![A-Za-z0-9])\'(.+?)\'(?![A-Za-z0-9])', text)
    return [p for group in found for p in group if len(p.strip()) >= 3]


def main():
    inv = inventory()
    per = collections.Counter(i[0] for i in inv)
    detail = ', '.join(f'{a} {per[a]}' for a, _ in AREAS)
    bad = [f'got {len(inv)} ({detail})'] if dict(per) != EXPECTED else []
    report(1, f'inventory IDs found = {len(inv)} ({detail})', bad)

    doc = (DESIGN / 'COVERAGE.md').read_text()
    table = [cells(l) for l in doc.splitlines() if ID.match(l)]
    # every data row of the five area tables, whatever its first cell holds
    in_area = False
    stray = []
    for line in doc.splitlines():
        if line.startswith('## '):
            in_area = bool(re.match(r'## [SCEPN]: ', line))
        elif in_area and line.startswith('|') and not ID.match(line) and not re.match(r'\|(---| ID )', line):
            stray.append(line[:40])
    seen = collections.Counter(r[0] for r in table)
    bad = [f'{i} missing' for i in inv if not seen[i]]
    bad += [f'{i} appears {n} times' for i, n in seen.items() if n > 1]
    bad += [f'{i} not in inventory' for i in seen if i not in inv]
    bad += [f'bad row {s}' for s in stray]
    report(2, f'every inventory ID is a table row exactly once ({len(table)} rows)', bad)

    bad = [f'{r[0]} "{r[-1]}"' for r in table if len(r) != 4 or r[3] not in STATUSES]
    report(3, 'every status is one of ' + ', '.join(STATUSES), bad)

    parsed = []
    for r in table:
        head, _, text = r[2].partition(': ')
        parsed.append((r[0], r[-1], [] if head == '-' else head.split(', '), text))
    used = {b for _, _, boards, _ in parsed for b in boards}
    bad = sorted(b for b in used if not (CANVAS / 'project' / f'{b}.dc.html').exists())
    report(4, f'every artboard named exists ({len(used)} names)', bad)

    bad = [f'{i} {s} names no artboard' for i, s, boards, _ in parsed if s in ('drawn', 'changed') and not boards]
    bad += [f'{i} removed cites no chapter' for i, s, _, t in parsed
            if s == 'removed' and not re.search(r'\b\d+\.\d+\b|\bspec\b', t, re.I)]
    report(5, 'drawn and changed rows name an artboard, removed rows cite the spec', bad)

    bad = [f'line {n}: {m}' for n, l in enumerate(doc.splitlines(), 1)
           for m in re.findall(r'\bTODO\b|\bTBD\b|\{\{|\[\[', l)]
    report(6, 'no unresolved text', bad)

    cache, found, lost, none = {}, 0, [], 0
    for i, status, boards, text in parsed:
        if status != 'drawn':
            continue
        quoted = phrases(text)
        if not quoted:
            none += 1
            continue
        hay = [h for b in boards for h in cache.setdefault(b, visible(b))]
        if any(norm(p) in h for p in quoted for h in hay):
            found += 1
        else:
            lost.append(f"{i}\t{', '.join(boards)}\t{' / '.join(quoted)}")
    summary = (f'WARN spot-check of drawn rows: checked and found {found}, '
               f'checked and not found {len(lost)}, no phrase to check {none}')
    SPOT.parent.mkdir(parents=True, exist_ok=True)
    SPOT.write_text('\n'.join([summary] + lost) + '\n')
    print(summary)
    print('RESULT: ' + ('FAIL' if failed else 'PASS'))
    sys.exit(1 if failed else 0)


if __name__ == '__main__':
    main()
