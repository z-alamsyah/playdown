// The right-click menu in a chat, and where its links lead on the desktop.

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';
import 'package:playdown_mobile/data/cubits.dart' show ChatViewCubit;
import 'package:playdown_mobile/features/composer/drafts.dart' show DraftStore, draftKey;
import 'package:playdown_mobile/ui/chat/link_target.dart';

import '../data/models.dart';
import '../files/files.dart' show FilesDesk;
import '../files/tree_actions.dart' show copyText;
import '../kit/kit.dart';
import '../state/files.dart';
import '../state/links.dart';
import '../state/panes.dart';
import '../state/window.dart';
import '../state/work.dart';

typedef ChatLinkHit = ({String text, LinkTarget? target});

/// '[the plan](docs/plan.md)' shows only 'the plan': the address is looked up
/// in the messages.
LinkTarget? _targetOf(BuildContext context, SessionRef session, ChatLinkHit link) {
  final md = RegExp('\\[${RegExp.escape(link.text)}\\]\\(([^)]+)\\)');
  for (final t in context.read<ChatViewCubit>(session.chat).state.turns.reversed) {
    for (final r in t.json['rows'] as List? ?? const []) {
      final m = r is Map && r['x'] is String ? md.firstMatch(r['x'] as String) : null;
      if (m != null) return linkTarget(m[1]!);
    }
  }
  return link.target;
}

/// The path in the folder of [session]; null when there is no such file.
String? _inFolder(BuildContext context, Session s, String path) {
  final files = context.read<FilesCubit>().of(s.place), root = '${s.place.path}/';
  var rel = path.startsWith(root) ? path.substring(root.length) : path;
  if (rel.startsWith('./')) rel = rel.substring(2);
  if (files.exists(rel)) return rel;
  // Only its name was said.
  if (rel.contains('/')) return null;
  final named = files.saved.keys.where((p) => p.endsWith('/$rel')).toList();
  return named.length == 1 ? named.single : null;
}

int? _lineOf(String text) => int.tryParse(RegExp(r'(?::|#L)(\d+)').firstMatch(text)?[1] ?? '');

/// [reveal]: shows it in the tree (⌘-click).
void openLink(BuildContext context, SessionRef session, ChatLinkHit link, {bool reveal = false}) {
  final window = context.window, s = context.read<SessionsCubit>().find(session);
  switch (_targetOf(context, session, link)) {
    case WebTarget(:final url):
      openInBrowser(context.deps, window, '$url');
    case FileTarget(:final path) when s != null:
      final rel = _inFolder(context, s, path);
      if (rel == null) return window.toast('Not found on this computer: $path', bad: true);
      if (reveal) {
        window.showLeft(LeftTab.files);
        FilesDesk.of(context).reveal(s.place, rel);
      } else {
        window.openFile(rel, line: _lineOf(link.text));
      }
    case _:
      window.toast("Couldn't open the link: ${link.text}", bad: true);
  }
}

void showMessageMenuAt(
  BuildContext context,
  SessionRef session,
  Offset at, {
  ChatLinkHit? link,
  String selected = '',

  /// Your message under the mouse, by its turn.
  int? mine,
}) {
  final window = context.window;
  void copy(String text) => copyText(window, text);
  final turn = mine == null
      ? null
      : context.read<ChatViewCubit>(session.chat).state.turns.where((t) => t.ix == mine).firstOrNull;
  final items = <MenuEntry>[
    if (link != null)
      ...switch (_targetOf(context, session, link)) {
        WebTarget(:final url) => [
          MenuItem('Open in browser', onTap: () => openLink(context, session, link)),
          MenuItem('Copy link', onTap: () => copy('$url')),
        ],
        FileTarget(:final path) => [
          MenuItem('Open file', onTap: () => openLink(context, session, link)),
          MenuItem('Show in tree', onTap: () => openLink(context, session, link, reveal: true)),
          MenuItem('Copy path', onTap: () => copy(path)),
        ],
        null => [MenuItem('Copy link', onTap: () => copy(link.text))],
      },
    if (link == null && selected.isNotEmpty) MenuItem('Copy', keys: '⌘C', onTap: () => copy(selected)),
    if (turn != null) ...[
      if (link != null || selected.isNotEmpty) const MenuLine(),
      MenuItem('Copy message', onTap: () => copy(turn.userText ?? '')),
      MenuItem('Fork session from here', onTap: () => _fork(context, session, turn.ix, turn.userText ?? '')),
    ],
  ];
  if (items.isEmpty) {
    items.add(
      MenuItem('Find in chat', keys: '⌘F', onTap: () => window.changeChat(session, (v) => v.copyWith(find: true))),
    );
  }
  showMenuAt(context, at, items);
}

/// A new session with what came before the message; the message itself waits in
/// its field, to be changed and sent.
Future<void> _fork(BuildContext context, SessionRef session, int ix, String message) async {
  final window = context.window, sessions = context.read<SessionsCubit>(), drafts = context.read<DraftStore>();
  final turns = context.read<ChatViewCubit>(session.chat).state.turns;
  final ref = await window.orSay(
    sessions.fork(
      session,
      ix: ix,
      key: '${turns.where((t) => t.ix == ix).firstOrNull?.json['k']}',
      before: [
        for (final t in turns)
          if (t.ix < ix) t.json,
      ],
    ),
  );
  if (ref == null) return;
  await drafts.write(draftKey(ref.chat), message);
  window.openTab(ChatTab(ref));
}
