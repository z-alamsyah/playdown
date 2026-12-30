// A new line in a message: in a list it starts the next point.

import 'package:flutter/services.dart';

final _point = RegExp(r'^(\s*)(?:([-*•])|(\d{1,4})([.)]))(\s+)(.*)$');

/// [v] with a new line at the caret. After '- one' the next line starts with
/// '- ', after '2. two' with '3. '; on a point without words the list ends.
TextEditingValue withNewLine(TextEditingValue v) {
  final text = v.text, sel = v.selection.isValid ? v.selection : TextSelection.collapsed(offset: text.length);
  TextEditingValue put(int from, String words) => TextEditingValue(
    text: text.replaceRange(from, sel.end, words),
    selection: TextSelection.collapsed(offset: from + words.length),
  );
  final start = sel.start == 0 ? 0 : text.lastIndexOf('\n', sel.start - 1) + 1;
  final m = _point.firstMatch(text.substring(start, sel.start));
  if (m == null) return put(sel.start, '\n');
  final after = text.indexOf('\n', sel.end), rest = text.substring(sel.end, after < 0 ? text.length : after);
  if (m[6]!.isEmpty && rest.trim().isEmpty && sel.isCollapsed) return put(start, '');
  final mark = m[2] ?? '${int.parse(m[3]!) + 1}${m[4]}';
  return put(sel.start, '\n${m[1]}$mark${m[5]}');
}
