// What is declared in a file, and the column that lists it.

import 'package:flutter/widgets.dart';

import '../kit/kit.dart';

@immutable
class OutlineItem {
  const OutlineItem(this.kind, this.name, this.line, {this.depth = 0});

  /// 'fn', 'const', 'type'; 'H1' to 'H6' in Markdown.
  final String kind, name;

  /// From 1.
  final int line;
  final int depth;
}

final _code = [
  (RegExp(r'^\s*(?:export\s+)?(?:default\s+)?(?:async\s+)?function\s*\*?\s*(\w+)'), 'fn'), //
  (RegExp(r'^func\s+(?:\([^)]*\)\s*)?(\w+)'), 'fn'),
  (RegExp(r'^\s*(?:async\s+)?def\s+(\w+)'), 'fn'),
  (RegExp(r'^\s*(?:pub\s+)?(?:async\s+)?fn\s+(\w+)'), 'fn'),
  (RegExp(r'^\s*(?:export\s+)?(?:default\s+)?(?:abstract\s+)?(?:final\s+)?class\s+(\w+)'), 'class'),
  (RegExp(r'^\s*(?:export\s+)?(?:type|interface|enum|struct)\s+(\w+)'), 'type'),
  (RegExp(r'^(?:export\s+)?(?:const|let|var|final)\s+(\w+)'), 'const'),
];

List<OutlineItem> outlineOf(String path, String text) {
  final lines = text.split('\n'), out = <OutlineItem>[];
  final markdown = fileType(path) == FileType.md;
  var fenced = false;
  for (final (i, l) in lines.indexed) {
    if (markdown) {
      if (l.trimLeft().startsWith('```')) fenced = !fenced;
      final m = fenced ? null : RegExp(r'^(#{1,6})\s+(.+?)\s*#*$').firstMatch(l);
      if (m != null) out.add(OutlineItem('H${m[1]!.length}', m[2]!, i + 1, depth: m[1]!.length - 1));
      continue;
    }
    if (fileType(path) == FileType.json || fileType(path) == FileType.yaml) {
      final m = RegExp(r'^(?:  )?"?([\w.-]+)"?:').firstMatch(l);
      if (m != null && !l.startsWith('    ')) out.add(OutlineItem('key', m[1]!, i + 1, depth: 0));
      continue;
    }
    for (final (p, kind) in _code) {
      final m = p.firstMatch(l);
      if (m == null) continue;
      out.add(OutlineItem(kind, m[1]!, i + 1));
      break;
    }
  }
  return out;
}

class OutlineColumn extends StatelessWidget {
  const OutlineColumn({super.key, required this.path, required this.text, required this.line, required this.onPick});

  final String path, text;

  /// Where the caret is: its part is marked.
  final int line;
  final ValueChanged<OutlineItem> onPick;

  @override
  Widget build(BuildContext context) {
    final all = outlineOf(path, text), at = all.lastIndexWhere((o) => o.line <= line);
    return Container(
      width: 184,
      decoration: BoxDecoration(
        color: PdColors.low,
        border: Border(left: BorderSide(color: Ink.line)),
      ),
      child: ListView(
        padding: const EdgeInsets.only(top: 9, bottom: 12),
        children: [
          Padding(
            padding: const EdgeInsets.fromLTRB(12, 0, 12, 7),
            child: Text('OUTLINE', style: Tx.caps),
          ),
          if (all.isEmpty)
            Padding(
              padding: const EdgeInsets.symmetric(horizontal: 12),
              child: Text(fileType(path) == FileType.md ? 'No headings' : 'Nothing to list', style: Tx.rowMuted),
            ),
          for (final (i, o) in all.indexed)
            Tap(
              onTap: () => onPick(o),
              radius: 0,
              selected: i == at,
              builder: (context, s) => Container(
                height: 24,
                padding: EdgeInsets.only(left: 12 + 8.0 * (o.depth > 1 ? o.depth - 1 : 0), right: 8),
                color: i == at ? context.accent.soft : (s.hovered ? Ink.hover : null),
                child: Row(
                  children: [
                    SizedBox(
                      width: 38,
                      child: Text(o.kind, style: mono(11, color: Ink.muted), maxLines: 1),
                    ),
                    Expanded(
                      child: Text(o.name, style: mono(12), maxLines: 1, overflow: TextOverflow.ellipsis),
                    ),
                  ],
                ),
              ),
            ),
        ],
      ),
    );
  }
}
