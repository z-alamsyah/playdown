// Find and replace in one file. The editor paints what is in here; the package
// brings its own finder, but that one knows no whole words and works in an
// isolate, which a file of this size does not need.

import 'package:flutter/widgets.dart';
import 'package:re_editor/re_editor.dart';

import 'search_model.dart';

class FindHits extends ValueNotifier<CodeFindValue?> implements CodeFindController {
  FindHits(this._text) : super(null) {
    _text.addListener(_textChanged);
  }

  final CodeLineEditingController _text;
  FindOptions _options = const FindOptions();
  String _query = '';
  CodeLines? _of;

  FindOptions get options => _options;
  List<CodeLineSelection> get _hits => value?.result?.matches ?? const [];

  int get count => _hits.length;

  /// From 1; 0 when there is none.
  int get at => (value?.result?.index ?? -1) + 1;

  /// The pattern cannot be read (a regular expression half typed).
  bool get isBad => _query.isNotEmpty && _options.pattern(_query) == null;

  void look(String query, FindOptions options) {
    _query = query;
    _options = options;
    _run(first: true);
  }

  void _run({bool first = false}) {
    final p = _options.pattern(_query), hits = <CodeLineSelection>[];
    _of = _text.codeLines;
    if (p != null) {
      for (var i = 0; i < _text.codeLines.length; i++) {
        for (final m in p.allMatches(_text.codeLines[i].text)) {
          if (m.end == m.start) continue;
          hits.add(CodeLineSelection(baseIndex: i, baseOffset: m.start, extentIndex: i, extentOffset: m.end));
        }
      }
    }
    // The first one from the caret on.
    final caret = _text.selection.start;
    var index = hits.indexWhere(
      (h) => h.startIndex > caret.index || (h.startIndex == caret.index && h.startOffset >= caret.offset),
    );
    if (index < 0 && hits.isNotEmpty) index = 0;
    final option = CodeFindOption(pattern: _query, caseSensitive: _options.matchCase, regex: _options.regex);
    value = CodeFindValue(
      option: option,
      replaceMode: false,
      result: CodeFindResult(index: index, matches: hits, option: option, codeLines: _text.codeLines, dirty: false),
    );
    if (first && index >= 0) _show(hits[index]);
  }

  void _textChanged() {
    if (value != null && !identical(_of, _text.codeLines)) _run();
  }

  void step(int by) {
    final r = value?.result;
    if (r == null || r.matches.isEmpty) return;
    final to = (r.index + by) % r.matches.length;
    value = value!.copyWith(result: r.copyWith(index: to));
    _show(r.matches[to]);
  }

  /// Picks it, so that it stands out from the others.
  void _show(CodeLineSelection hit) => _text
    ..selection = hit
    ..makePositionVisible(hit.end)
    ..makePositionVisible(hit.start);

  void replaceOne(String by) {
    final hit = currentMatchSelection;
    if (hit == null) return;
    final line = _text.codeLines[hit.startIndex].text;
    final m = _options.pattern(_query)!.matchAsPrefix(line, hit.startOffset);
    _text.replaceSelection(m == null ? by : _options.fill(m, by), hit);
  }

  /// How many were replaced.
  int replaceEvery(String by) {
    final p = _options.pattern(_query), n = count;
    if (p == null || n == 0) return 0;
    final now = [for (final l in _text.text.split('\n')) l.replaceAllMapped(p, (m) => _options.fill(m, by))].join('\n');
    final at = _text.selection.extentIndex;
    _text.runRevocableOp(() => _text.text = now);
    _text.selection = CodeLineSelection.collapsed(index: at, offset: 0);
    return n;
  }

  @override
  List<CodeLineSelection>? get allMatchSelections => value == null ? null : _hits;
  @override
  CodeLineSelection? get currentMatchSelection => value?.result?.currentMatch;
  @override
  CodeLineSelection? convertMatchToSelection(CodeLineSelection match) => match;
  @override
  void close() => value = null;
  @override
  void nextMatch() => step(1);
  @override
  void previousMatch() => step(-1);

  // The rest of the package's finder belongs to its own bar, not used here.
  @override
  final findInputController = TextEditingController();
  @override
  final replaceInputController = TextEditingController();
  @override
  final findInputFocusNode = FocusNode();
  @override
  final replaceInputFocusNode = FocusNode();
  @override
  void findMode() {}
  @override
  void replaceMode() {}
  @override
  void focusOnFindInput() {}
  @override
  void focusOnReplaceInput() {}
  @override
  void toggleMode() {}
  @override
  void toggleRegex() {}
  @override
  void toggleCaseSensitive() {}
  @override
  void replaceMatch() {}
  @override
  void replaceAllMatches() {}
}
