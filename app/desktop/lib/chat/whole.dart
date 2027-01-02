// "Show more": a command, its output or a diff in a chat comes cut when it is
// long. The engine has all of it (`ui_row`, contract/CONTRACT.md, K6.6) and
// gives it 64 KB at a time.

import 'dart:math' show min;

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';
import 'package:playdown_mobile/ui/chat/chat_scope.dart';
import 'package:playdown_mobile/ui/chat/live_format.dart' show diffLine;
import 'package:playdown_mobile/ui/chat/tool_card.dart';

import '../data/models.dart';
import '../kit/kit.dart';
import '../state/sources.dart' show Refused, TextPiece;
import '../state/window.dart';
import '../state/work.dart';
import 'phone_chat.dart';

/// Whether the engine cut [text]: it then ends with '…'. The shortest it cuts
/// are commands, at 1,200.
bool isCut(String text, [int from = 1200]) => text.length >= from && text.endsWith('…');

/// As many lines as a diff has in a chat at most.
const _diffLines = {60, 2000};

/// All of a text, for the clipboard.
Future<String> wholeText(SessionsCubit sessions, SessionRef ref, int ix, List<int> path, String part) async {
  final all = StringBuffer();
  for (int? from = 0; from != null;) {
    final got = await sessions.whole(ref, ix, path, part, from: from);
    all.write(got.text);
    from = got.next;
  }
  return '$all';
}

/// What has come of one text so far.
class _Whole {
  /// Full lines, and the beginning of the next one.
  final _pieces = <String>[];
  String _open = '';

  /// From where on to ask. Null: that was all.
  int? next = 0;

  /// The tool still runs: there may be more later.
  bool grows = false;
  bool loading = false;
  int total = 0;

  bool get isEmpty => _pieces.isEmpty && _open.isEmpty;
  bool get hasMore => next != null || grows;
  List<String> get pieces => [..._pieces, if (_open.isNotEmpty) _open];

  List<(String, String)>? _runs;

  /// Of a diff: the lines with the same sign after each other, as they are shown.
  List<(String kind, String text)> get runs {
    if (_runs case final runs?) return runs;
    final all = <(String, List<String>)>[];
    for (final line in pieces.expand((p) => p.split('\n'))) {
      final (kind, shown) = line.isEmpty ? ('c', '') : diffLine(line[0], line.substring(1));
      if (all.lastOrNull?.$1 != kind) all.add((kind, []));
      all.last.$2.add(shown);
    }
    return _runs = [for (final (kind, lines) in all) (kind, lines.join('\n'))];
  }

  void add(TextPiece got) {
    _runs = null;
    final text = _open + got.text, end = text.lastIndexOf('\n');
    if (end >= 0) _pieces.add(text.substring(0, end));
    _open = text.substring(end + 1);
    total = got.total;
    next = got.next;
    grows = got.partial;
    if (next == null && grows) next = total;
  }
}

/// The texts that were asked for in one chat. They stay as long as what is
/// folded open there, so also when they are scrolled out of sight.
class WholeTexts extends ChangeNotifier {
  static final _all = Expando<WholeTexts>();
  static WholeTexts of(ChatUiState ui) => _all[ui] ??= WholeTexts();

  /// By what came cut: a row of a subagent changes its place as it goes on.
  final _texts = <Object, _Whole>{};

  Future<void> _more(Object key, SessionsCubit sessions, SessionRef ref, _Cut cut) async {
    final it = _texts[key] ??= _Whole(), from = it.next;
    if (it.loading || from == null) return;
    it.loading = true;
    notifyListeners();
    try {
      final got = await sessions.whole(ref, cut.ix, await cut.path(sessions, ref), cut.part, from: from);
      if (from == 0 && !cut.begins(got.text)) throw const Refused('That part of the chat has changed. Try again.');
      it.add(got);
    } finally {
      it.loading = false;
      if (it.isEmpty) _texts.remove(key);
      notifyListeners();
    }
  }
}

/// A text in a chat that came cut, and where it is.
class _Cut {
  _Cut(this.part, this.shown, this.ix, this._way);

  /// Null: what is shown around [context] is all there is, or is no such text.
  static _Cut? around(BuildContext context) {
    String? text;
    List<(String, String)>? lines;
    final rows = <LiveToolRow>[];
    context.visitAncestorElements((e) {
      switch (e.widget) {
        case final ChatCodeBlock w:
          text = w.text;
        case final ChatDiffBlock w:
          lines = w.lines;
        // Out of the block without one.
        case LiveToolRow() when text == null && lines == null:
          return false;
        case final LiveToolRow w:
          rows.add(w);
        case PhoneChat():
          return false;
      }
      return true;
    });
    if (rows.isEmpty) return null;
    final row = rows.first.row;
    final String part, shown;
    if (lines case final lines?) {
      if (!_diffLines.contains(lines.length)) return null;
      (part, shown) = ('diff', '${lines.first.$1}${lines.first.$2}');
    } else if (text case final text? when isCut(text)) {
      final command = text == '\$ ${row['cmd']}';
      (part, shown) = command ? ('cmd', text.substring(2)) : (text == row['res'] ? 'res' : 'out', text);
    } else {
      return null;
    }
    final at = RegExp(r'^(\d+):(\d+(?:\.\d+)*)$').firstMatch(rows.first.rowKey);
    if (at == null) return null;
    final way = [for (final n in at[2]!.split('.')) int.parse(n)];
    // Of a subagent only the last rows are in the chat.
    final kids = [for (final r in rows.skip(1).toList().reversed) (r.row['kids'] as List?)?.length ?? 0];
    if (kids.length != way.length - 1) return null;
    return _Cut(part, shown, int.parse(at[1]!), [(way.first, 0), for (final (i, n) in kids.indexed) (way[i + 1], n)]);
  }

  final String part;

  /// As it came; of a diff its first line.
  final String shown;
  final int ix;

  /// The place of each row, and how many there were to count it in.
  final List<(int, int)> _way;

  Object get key => (ix, part, shown.length, shown.hashCode, _way.length);

  bool begins(String whole) {
    final n = min(part == 'diff' ? shown.length : shown.length - 1, whole.length);
    return shown.substring(0, n) == whole.substring(0, n);
  }

  Future<List<int>> path(SessionsCubit sessions, SessionRef ref) async {
    final path = [_way.first.$1];
    for (final (at, of) in _way.skip(1)) {
      path.add(await sessions.rowsIn(ref, ix, path) - of + at);
    }
    return path;
  }
}

/// What scrolls in the chat, with all that the chat on the Mac adds: one can
/// select in it, and has the rest of it.
Widget scrollsInChat(Widget scrollable) =>
    scrollable is SingleChildScrollView && scrollable.scrollDirection == Axis.vertical
    ? _Block(scrollable)
    : SelectsZoomed(scrollable);

class _Block extends StatelessWidget {
  const _Block(this.it);

  /// With the text as it came.
  final SingleChildScrollView it;

  @override
  Widget build(BuildContext context) {
    final cut = _Cut.around(context), ui = cut == null ? null : ChatScope.maybeOf(context);
    final ref = ui == null ? null : context.findAncestorWidgetOfExactType<PhoneChat>()?.session;
    if (ref == null) return SelectsZoomed(it);
    final texts = WholeTexts.of(ui!), key = cut!.key;
    return ListenableBuilder(
      listenable: texts,
      builder: (context, _) {
        final whole = texts._texts[key], came = whole != null && !whole.isEmpty;
        return Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Flexible(
              child: SelectsZoomed(
                came
                    ? SingleChildScrollView(
                        padding: it.padding,
                        child: cut.part == 'diff' ? _Diff(whole.runs) : _Lines(whole.pieces, cut.part == 'cmd'),
                      )
                    : it,
              ),
            ),
            if (whole?.hasMore ?? true)
              _More(
                loading: whole?.loading ?? false,
                size: came ? '${_size(whole.next!)} of ${_size(whole.total)}' : '',
                onTap: () => context.window.did(texts._more(key, context.read<SessionsCubit>(), ref, cut)),
              ),
          ],
        );
      },
    );
  }

  static String _size(int bytes) =>
      bytes < 1000000 ? '${(bytes / 1000).ceil()} KB' : '${(bytes / 1000000).toStringAsFixed(1)} MB';
}

class _More extends StatelessWidget {
  const _More({required this.loading, required this.size, required this.onTap});

  final bool loading;
  final String size;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) => SelectionContainer.disabled(
    child: Container(
      padding: const EdgeInsets.fromLTRB(4, 2, 10, 2),
      decoration: BoxDecoration(
        border: Border(top: BorderSide(color: Ink.line)),
      ),
      child: Row(
        children: [
          Btn(loading ? 'Loading…' : 'Show more', small: true, kind: BtnKind.flat, onTap: loading ? null : onTap),
          const Spacer(),
          Text(size, style: Tx.tiny),
        ],
      ),
    ),
  );
}

/// Each piece is a paragraph of its own: one that was there stays as it is.
class _Lines extends StatelessWidget {
  const _Lines(this.pieces, this.isCommand);

  final List<String> pieces;
  final bool isCommand;

  @override
  Widget build(BuildContext context) => Column(
    crossAxisAlignment: CrossAxisAlignment.stretch,
    children: [for (final (i, p) in pieces.indexed) Text(i == 0 && isCommand ? '\$ $p' : p, style: chatCodeStyle())],
  );
}

/// As `ChatDiffBlock` of the phone draws it, with one box for lines of a kind.
class _Diff extends StatelessWidget {
  const _Diff(this.runs);

  final List<(String, String)> runs;

  @override
  Widget build(BuildContext context) => SelectsZoomed(
    SingleChildScrollView(
      scrollDirection: Axis.horizontal,
      child: IntrinsicWidth(
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            for (final (kind, text) in runs)
              Container(
                color: switch (kind) {
                  'a' => ChatLiveColors.addBg,
                  'd' => ChatLiveColors.delBg,
                  _ => null,
                },
                padding: const EdgeInsets.symmetric(horizontal: 10),
                child: Text(
                  text,
                  softWrap: false,
                  style: chatCodeStyle(switch (kind) {
                    'a' => ChatLiveColors.add,
                    'd' => ChatLiveColors.del,
                    'h' => ChatLiveColors.hunk,
                    _ => ChatLiveColors.codeText,
                  }),
                ),
              ),
          ],
        ),
      ),
    ),
  );
}
