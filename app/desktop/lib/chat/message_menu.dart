// The right-click menu in a chat, and where its links lead on the desktop.

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';
import 'package:playdown_mobile/data/cubits.dart' show ChatViewCubit;
import 'package:playdown_mobile/data/sync/models.dart' show SyncTurn;
import 'package:playdown_mobile/features/composer/drafts.dart' show DraftStore, draftKey;
import 'package:playdown_mobile/ui/chat/link_target.dart';

import '../data/models.dart';
import '../data/sample/data.dart' show thisNode;
import '../files/link_menu.dart';
import '../files/tree_actions.dart' show copyText;
import '../kit/kit.dart';
import '../state/files.dart';
import '../state/links.dart';
import '../state/panes.dart';
import '../state/window.dart';
import 'chat_probe.dart' show targetInWords;
import '../state/work.dart';
import 'whole.dart';

typedef ChatLinkHit = ({String text, LinkTarget? target});

/// '[the plan](docs/plan.md)' shows only 'the plan': the address is looked up
/// in the messages.
String _addressOf(BuildContext context, SessionRef session, ChatLinkHit link) {
  final md = RegExp('\\[${RegExp.escape(link.text)}\\]\\(([^)]+)\\)');
  for (final t in context.read<ChatViewCubit>(session.chat).state.turns.reversed) {
    for (final r in t.json['rows'] as List? ?? const []) {
      final m = r is Map && r['x'] is String ? md.firstMatch(r['x'] as String) : null;
      if (m != null) return m[1]!;
    }
  }
  return link.text;
}

LinkTarget? _targetOf(BuildContext context, SessionRef session, ChatLinkHit link) =>
    linkTarget(_addressOf(context, session, link)) ?? link.target;

typedef _Found = ({String path, bool isFolder});

Future<_Found?> _find(FilesCubit files, Place place, String path) async {
  final there = await files.lookUp(place, path);
  if (there != null || path.contains('/')) return there;
  // Only its name was said.
  final named = files.of(place).paths.where((p) => p.endsWith('/$path')).toList();
  return named.length == 1 ? (path: named.single, isFolder: false) : null;
}

int? _lineOf(String text) => int.tryParse(RegExp(r'(?::|#L)(\d+)').firstMatch(text)?[1] ?? '');

/// A click on a link. [show]: with ⌘, a file is shown in Finder.
Future<void> openLink(BuildContext context, SessionRef session, ChatLinkHit link, {bool show = false}) async {
  final deps = context.deps, window = context.window, s = context.read<SessionsCubit>().find(session);
  final files = context.read<FilesCubit>(), target = _targetOf(context, session, link);
  switch (target) {
    case WebTarget(:final url):
      await openInBrowser(deps, window, '$url');
    case FileTarget(:final path) when s != null:
      final to = await _find(files, s.place, path);
      if (to == null) return window.toast('Not found on this computer: $path', bad: true);
      if (show && s.place.node == thisNode) return revealInFinder(deps, window, s.place, to.path);
      final sees = !to.isFolder && await files.canShow(s.place, to.path);
      openPath(deps, window, s.place, to.path, shows: sees, line: _lineOf(link.text));
    case _:
      window.toast("Couldn't open the link: ${link.text}", bad: true);
  }
}

/// [selected]: what is selected; the word under the mouse at least, as a right
/// click picks it. [word]: that word with all that belongs to a path.
Future<void> showMessageMenuAt(
  BuildContext context,
  SessionRef session,
  Offset at, {
  ChatLinkHit? link,
  String selected = '',
  String word = '',

  /// Your message under the mouse, by its turn.
  int? mine,
}) async {
  final deps = context.deps, window = context.window, s = context.read<SessionsCubit>().find(session);
  final turn = mine == null
      ? null
      : context.read<ChatViewCubit>(session.chat).state.turns.where((t) => t.ix == mine).firstOrNull;
  final picked = selected.trim();
  // More than a word is selected: that is meant, like a path with spaces.
  final more = link == null && picked.length > word.length;
  final target = link != null
      ? _targetOf(context, session, link)
      : (more ? linkTarget(picked) : null) ?? targetInWords(word);
  final links = <MenuEntry>[];
  switch (target) {
    case WebTarget(:final url):
      links.addAll(webMenu(deps, window, '$url'));
    case FileTarget(:final path) when s != null:
      final files = context.read<FilesCubit>(), to = await _find(files, s.place, path);
      if (to != null) {
        final sees = !to.isFolder && await files.canShow(s.place, to.path);
        links.addAll(
          fileMenu(deps, window, s.place, to.path, shows: sees, line: _lineOf(link?.text ?? (more ? picked : word))),
        );
      } else if (link != null) {
        links.add(MenuItem('Copy', onTap: () => copyText(window, link.text)));
      }
    case _ when link != null:
      final to = _addressOf(context, session, link);
      links.add(MenuItem('Copy link', onTap: () => copyText(window, to)));
    case _:
  }
  if (!context.mounted) return;
  final items = <MenuEntry>[
    if (picked.isNotEmpty && (links.isEmpty || more))
      MenuItem('Copy', keys: '⌘C', onTap: () => copyText(window, selected)),
    ...links,
    if (turn != null) ...[
      if (links.isNotEmpty || picked.isNotEmpty) const MenuLine(),
      MenuItem(
        'Copy message',
        onTap: () async {
          final text = await _message(context, session, turn);
          if (text != null && !window.isClosed) copyText(window, text);
        },
      ),
      MenuItem(
        'Fork session from here',
        onTap: () async {
          final text = await _message(context, session, turn);
          if (text != null && context.mounted) await _fork(context, session, turn.ix, text);
        },
      ),
    ],
  ];
  if (items.isEmpty) {
    items.add(
      MenuItem('Find in chat', keys: '⌘F', onTap: () => window.changeChat(session, (v) => v.copyWith(find: true))),
    );
  }
  showMenuAt(context, at, items);
}

/// What was written there, all of it. Null: that could not be had, and was said.
Future<String?> _message(BuildContext context, SessionRef session, SyncTurn turn) async {
  final text = turn.userText ?? '';
  if (!isCut(text, 6000)) return text;
  return context.window.orSay(wholeText(context.read<SessionsCubit>(), session, turn.ix, const [], 'u'));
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
