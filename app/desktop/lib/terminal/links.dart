// Web addresses and files of the folder in the text of a terminal.

import 'package:flutter/foundation.dart';
import 'package:xterm/xterm.dart';

@immutable
class TermLink {
  const TermLink(this.row, this.start, this.end, {this.url, this.path, this.line});

  final int row, start, end;
  final String? url, path;

  /// 'src/api/paging.ts:17'
  final int? line;

  @override
  bool operator ==(Object other) => other is TermLink && other.row == row && other.start == start && other.end == end;
  @override
  int get hashCode => Object.hash(row, start, end);
}

final _url = RegExp(r'https?://[^\s<>"]+');
final _path = RegExp(r'(?<![\w/:.-])((?:[\w.@-]+/)*[\w.@-]+\.[A-Za-z]\w{0,7})(?::(\d+)|\((\d+))?');

/// The text of a row, a space for every empty cell so that places stay right.
String rowText(Terminal t, int row) {
  final line = t.buffer.lines[row], out = StringBuffer();
  for (var i = 0; i < t.viewWidth; i++) {
    final c = line.getCodePoint(i);
    out.writeCharCode(c == 0 ? 32 : c);
  }
  return out.toString();
}

/// What is under a cell. [exists]: only files that are there are links.
TermLink? linkAt(Terminal t, CellOffset at, bool Function(String path) exists) {
  if (at.y >= t.buffer.lines.length) return null;
  final text = rowText(t, at.y);
  for (final m in _url.allMatches(text)) {
    if (at.x >= m.start && at.x < m.end) {
      final url = m[0]!.replaceFirst(RegExp(r'[.,;)]+$'), '');
      return TermLink(at.y, m.start, m.start + url.length, url: url);
    }
  }
  for (final m in _path.allMatches(text)) {
    if (at.x >= m.start && at.x < m.end && exists(m[1]!)) {
      final line = m[2] ?? m[3];
      // The bracket of 'paging.ts(17' is not a part of it.
      return TermLink(
        at.y,
        m.start,
        m[3] == null ? m.end : m.start + m[1]!.length,
        path: m[1],
        line: int.tryParse(line ?? ''),
      );
    }
  }
  return null;
}
