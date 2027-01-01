// Cuts Markdown into the parts one can point at, each with its line in the
// source: a heading, a paragraph, one item of a list, a block of code.

import 'package:flutter/foundation.dart';

enum PartKind { front, heading, text, item, code, mermaid }

@immutable
class MdPart {
  const MdPart(this.kind, this.line, this.source, {this.depth = 0});

  final PartKind kind;

  /// The first line, from 1.
  final int line;
  final String source;

  /// How deep a list item is.
  final int depth;

  /// The words without the marks, as one reads them.
  String get plain => switch (kind) {
    PartKind.code || PartKind.mermaid => source.split('\n').skip(1).firstOrNull ?? '',
    _ =>
      source
          .replaceFirst(RegExp(r'^\s*(#{1,6}\s+|>\s?|(?:[-*+]|\d+[.)])\s+(?:\[[ xX]\]\s+)?)'), '')
          .replaceAllMapped(RegExp(r'!?\[([^\]]*)\]\([^)]*\)'), (m) => m[1]!)
          .replaceAll(RegExp(r'[`*~]|\b__|__\b'), '')
          .replaceAll(RegExp(r'\s+'), ' ')
          .trim(),
  };
}

final _item = RegExp(r'^(\s*)(?:[-*+]|\d+[.)])\s+');
final _heading = RegExp(r'^#{1,6}\s');

List<MdPart> markdownParts(String source) {
  final lines = source.split('\n'), out = <MdPart>[];
  var i = 0;
  if (lines.first.trim() == '---') {
    final end = lines.indexWhere((l) => l.trim() == '---', 1);
    if (end > 0) {
      out.add(MdPart(PartKind.front, 1, lines.sublist(1, end).join('\n')));
      i = end + 1;
    }
  }
  while (i < lines.length) {
    final l = lines[i], start = i;
    if (l.trim().isEmpty) {
      i++;
      continue;
    }
    if (l.trimLeft().startsWith('```')) {
      i++;
      while (i < lines.length && !lines[i].trimLeft().startsWith('```')) {
        i++;
      }
      if (i < lines.length) i++;
      final mermaid = l.trim() == '```mermaid';
      out.add(MdPart(mermaid ? PartKind.mermaid : PartKind.code, start + 1, lines.sublist(start, i).join('\n')));
      continue;
    }
    if (_heading.hasMatch(l)) {
      out.add(MdPart(PartKind.heading, start + 1, l));
      i++;
      continue;
    }
    final item = _item.firstMatch(l);
    i++;
    // Until an empty line or the next thing.
    while (i < lines.length &&
        lines[i].trim().isNotEmpty &&
        !_item.hasMatch(lines[i]) &&
        !_heading.hasMatch(lines[i]) &&
        !lines[i].trimLeft().startsWith('```')) {
      i++;
    }
    final text = [for (final x in lines.sublist(start, i)) x.trim()].join('\n');
    out.add(
      item == null
          ? MdPart(PartKind.text, start + 1, text)
          : MdPart(PartKind.item, start + 1, text, depth: item[1]!.replaceAll('\t', '  ').length ~/ 2),
    );
  }
  return out;
}
