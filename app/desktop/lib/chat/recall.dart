// The arrows up and down in the message field: back through what one wrote in
// this chat, and to the draft again, as in Claude Code's terminal.

import 'package:playdown_mobile/data/sync/models.dart' show ChatView;

/// A message, and the turn it is in.
typedef Sent = (int ix, String text);

/// What one sent in the part of the chat that is loaded, the oldest first.
List<Sent> sentIn(ChatView chat) {
  final out = <Sent>[];
  void add(int ix, String? text) {
    final t = text?.trim() ?? '';
    if (t.isEmpty || t == out.lastOrNull?.$2 || _isCut(t)) return;
    out.add((ix, t));
  }

  for (final turn in chat.turns) {
    // Made by the menus.
    if (!const {'/model', '/effort'}.contains(turn.json['c'])) add(turn.ix, turn.userText);
  }
  // On its way, or waiting for the end of the turn.
  for (final (i, s) in chat.sends.indexed) {
    add(s.baseN + i, s.text);
  }
  return out;
}

/// The engine shortens what is longer than a message can be here. Sent again
/// it would lack its end.
bool _isCut(String t) => t.length > 6000 && t.endsWith('…');

class Recall {
  /// Written but not sent: cleared, or a draft whose place an edited message
  /// took. With the turn it came after.
  final _kept = <Sent>[];

  /// What the arrows go through, where they are, and what was in the field
  /// before. Null: they are not used.
  ({List<String> all, int at, String draft})? _now;

  /// Whether the field shows an earlier message as it was. Changed, it is a new
  /// draft.
  bool shows(String field) => _now != null && field == _now!.all[_now!.at];

  /// What the field shows after an arrow; null: the arrow is the caret's.
  /// [older] loads more of the chat, for later.
  String? step(String field, {required bool up, required List<Sent> sent, void Function()? older}) {
    var now = _now;
    if (now == null || !shows(field)) {
      if (!up) return null;
      if (now != null) _keep(now.draft, sent);
      final all = _all(sent);
      now = (all: all, at: all.length, draft: field);
    }
    if (up && now.at == 0) {
      // More may be loaded by now.
      final all = _all(sent), more = all.length - now.all.length;
      if (more > 0 && now.all.isNotEmpty && all[more] == now.all.first) now = (all: all, at: more, draft: now.draft);
    }
    final at = now.at + (up ? -1 : 1);
    if (up && at < 3) older?.call();
    if (at < 0) return null;
    if (at == now.all.length) {
      _now = null;
      return now.draft;
    }
    _now = (all: now.all, at: at, draft: now.draft);
    return now.all[at];
  }

  /// [field] is cleared and not sent: the arrow up finds it.
  void clear(String field, List<Sent> sent) {
    if (_now case final now?) _keep(now.draft, sent);
    _now = null;
    _keep(field, sent);
  }

  void _keep(String text, List<Sent> sent) {
    if (text.trim().isEmpty || sent.any((s) => s.$2 == text.trim())) return;
    _kept
      ..removeWhere((k) => k.$2 == text)
      ..add((sent.lastOrNull?.$1 ?? -1, text));
  }

  List<String> _all(List<Sent> sent) {
    final kept = [..._kept], out = <String>[];
    for (final s in sent) {
      while (kept.isNotEmpty && kept.first.$1 < s.$1) {
        out.add(kept.removeAt(0).$2);
      }
      out.add(s.$2);
    }
    return [...out, for (final k in kept) k.$2];
  }
}
