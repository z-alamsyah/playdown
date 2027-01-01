// Find in a chat: which turns hold the words, and the bar.

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/data/sync/models.dart' show ChatView;

import '../files/find_bar.dart' show FindField, hitWords;
import '../kit/kit.dart';

/// A hit: the [nth] one in turn [ix]; [ix] null: in what waits for an answer.
typedef ChatHit = ({int? ix, int nth});

Pattern? chatPattern(String words) =>
    words.trim().isEmpty ? null : RegExp(RegExp.escape(words.trim()), caseSensitive: false);

List<ChatHit> chatHits(ChatView chat, Pattern? pattern) {
  if (pattern == null) return const [];
  List<ChatHit> of(int? ix, Iterable<String> texts) {
    var n = 0;
    return [
      for (final t in texts)
        for (final _ in pattern.allMatches(t)) (ix: ix, nth: n++),
    ];
  }

  return [
    for (final t in chat.turns) ...of(t.ix, _turnTexts(t.json)),
    for (final p in chat.pending) ...of(null, _askTexts(p)),
  ];
}

/// The texts of a turn as they are drawn, folded parts left out.
Iterable<String> _turnTexts(Map<String, dynamic> t) sync* {
  if (t['u'] case final String u) yield u;
  for (final r in t['rows'] as List? ?? const []) {
    if (r is! Map) continue;
    switch (r['t']) {
      case 'text':
        yield plainText('${r['x'] ?? ''}');
      case 'note':
        yield '${r['x'] ?? ''}';
      case 'tool':
        yield '${r['v'] ?? r['n'] ?? ''}';
        yield '${r['d'] ?? ''}';
        for (final i in r['todos'] as List? ?? const []) {
          if (i is List && i.length > 1) yield '${i[1]}';
        }
    }
  }
}

Iterable<String> _askTexts(Map<String, dynamic> p) sync* {
  if (p['cmd'] ?? p['d'] case final String what) yield what;
  if (p['always'] case final String always) yield always;
  if (p['plan'] case final String plan) yield plainText(plan);
  for (final q in p['q'] as List? ?? const []) {
    if (q is! Map) continue;
    yield '${q['q'] ?? ''}';
    for (final o in q['o'] as List? ?? const []) {
      if (o is Map) yield* ['${o['l'] ?? ''}', '${o['d'] ?? ''}'];
    }
  }
}

/// Markdown without its marks.
String plainText(String md) => md
    .replaceAllMapped(RegExp(r'\[([^\]]*)\]\([^)]*\)'), (m) => m[1]!)
    .replaceAll(RegExp(r'[`*]|^#+ ', multiLine: true), '');

class ChatFindBar extends StatelessWidget {
  const ChatFindBar({
    super.key,
    required this.query,
    required this.focusNode,
    required this.at,
    required this.count,
    required this.onLook,
    required this.onStep,
    required this.onClose,
  });

  final TextEditingController query;
  final FocusNode focusNode;

  /// From 1.
  final int at;
  final int count;
  final ValueChanged<String> onLook;
  final ValueChanged<int> onStep;
  final VoidCallback onClose;

  @override
  Widget build(BuildContext context) => Container(
    height: 38,
    padding: const EdgeInsets.symmetric(horizontal: 8),
    decoration: BoxDecoration(
      color: PdColors.low,
      border: Border(bottom: BorderSide(color: Ink.line)),
    ),
    child: Row(
      children: [
        Expanded(
          child: FindField(
            controller: query,
            focusNode: focusNode,
            name: 'Find in chat',
            onChanged: onLook,
            onStep: onStep,
            onClose: onClose,
          ),
        ),
        const SizedBox(width: 10),
        Text(hitWords(at, count, typed: query.text.trim().isNotEmpty), style: Tx.rowMuted),
        const SizedBox(width: 6),
        IconBtn(Ic.up, 'Previous match', size: 14, onTap: () => onStep(-1)),
        IconBtn(Ic.down, 'Next match', size: 14, onTap: () => onStep(1)),
        IconBtn(Ic.close, 'Close find', size: 14, onTap: onClose),
      ],
    ),
  );
}
