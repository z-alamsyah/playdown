// What one can do with a session, the same from a row, a card, a menu or a
// command.

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../data/caps.dart';
import '../data/models.dart';
import '../data/sample/data.dart' show thisNode;
import '../kit/kit.dart';
import '../state/accounts.dart';
import '../state/panes.dart';
import '../state/settings.dart';
import '../state/terminals.dart';
import '../state/window.dart';
import '../state/windows.dart';
import '../state/work.dart';

/// Sessions ended in this run, over the sample history.
const endedSessions = Setting<List<HistoryEntry>>('sessions.ended', []);

/// Those on computers that are still paired.
List<Session> knownSessions(BuildContext context) {
  final nodes = {for (final d in context.watch<DevicesCubit>().state) d.id};
  return [
    for (final s in context.watch<SessionsCubit>().state)
      if (nodes.contains(s.ref.node)) s,
  ];
}

/// Conversations that have ended, the newest first.
List<HistoryEntry> pastSessions(BuildContext context) {
  if (!context.can(Cap.chat)) return const [];
  final nodes = {for (final d in context.watch<DevicesCubit>().state) d.id};
  final sessions = context.watch<SessionsCubit>();
  return [
    for (final h in [
      ...context.select((SettingsCubit s) => s.get(endedSessions)),
      ...context.watch<HistoryCubit>().state,
    ])
      if (nodes.contains(h.place.node) && (h.open == null || sessions.find(SessionRef(h.place.node, h.open!)) == null))
        h,
  ];
}

/// The conversation that each open session goes on with.
Map<SessionRef, HistoryEntry> openConversations(BuildContext context) => {
  for (final h in context.watch<HistoryCubit>().state)
    if (h.open case final id?) SessionRef(h.place.node, id): h,
};

enum PastWay { resume, fork, terminal }

/// Goes on with a past session, in a chat of its own or in a terminal.
Future<void> openPast(Deps deps, WindowCubit window, HistoryEntry entry, [PastWay way = PastWay.resume]) async {
  final sessions = deps.read<SessionsCubit>(), settings = deps.read<SettingsCubit>();
  final history = deps.read<HistoryCubit>(), fork = way == PastWay.fork;
  final ref = await window.orSay(
    way == PastWay.terminal
        ? resumeInTerminal(sessions, deps.read<TerminalsCubit>(), entry)
        : sessions.resume(entry, fork: fork),
  );
  if (ref == null) return;
  // It runs again, so it is no longer past; a fork leaves it where it was.
  if (!fork) {
    settings.set(endedSessions, [
      for (final h in settings.get(endedSessions))
        if (h.id != entry.id) h,
    ]);
    history.remove(entry.id);
  }
  window.openSession(ref);
}

List<MenuEntry> pastMenu(ValueChanged<PastWay> open) => [
  MenuItem('Resume', onTap: () => open(PastWay.resume)),
  MenuItem('Fork', onTap: () => open(PastWay.fork)),
  MenuItem('Open as terminal', onTap: () => open(PastWay.terminal)),
];

/// 'api · Mac mini'
String placeText(BuildContext context, Place p) => context.select((DevicesCubit d) => d.placeName(p));

/// Shows it in a window of its own folder: one that is open, else a new one.
void openInNewWindow(Deps deps, SessionRef ref) {
  final s = deps.read<SessionsCubit>().find(ref);
  if (s == null) return;
  final windows = deps.read<WindowsCubit>(), id = windows.openWork(s.place);
  deps.read<WindowCubit>(id).openSession(ref);
}

/// Whether a window has the session in front of a person: a tab, or its
/// terminal in the dock.
bool showsSession(WindowState w, Session s) =>
    w.panes.allTabs.any((t) => t is ChatTab && t.session == s.ref || t is TerminalTab && t.id == s.terminal) ||
    s.terminal != null && w.bench.dock.contains(s.terminal);

Future<void> renameSession(WindowCubit window, SessionsCubit sessions, SessionRef ref) async {
  final name = await askText(window, title: 'Rename session', text: sessions.find(ref)?.name ?? '');
  if (name != null) sessions.rename(ref, name);
}

/// Asks first, then [endNow].
Future<void> endSession(Deps deps, WindowCubit window, SessionRef ref) async {
  final sessions = deps.read<SessionsCubit>(), s = sessions.find(ref);
  if (s == null) return;
  final yes = await askFirst(
    window,
    title: 'End “${s.name}”?',
    yes: 'End session',
    danger: true,
    child: Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        SessionCard(s, ask: false, outlined: true),
        const SizedBox(height: 6),
        Text(
          s.kind == SessionKind.terminal
              ? 'What runs in the terminal stops.'
              : 'Claude stops working. The conversation stays under Past.',
        ),
      ],
    ),
  );
  if (yes) endNow(deps, ref);
}

/// Ends it, and keeps its conversation as a past session.
void endNow(Deps deps, SessionRef ref) {
  final sessions = deps.read<SessionsCubit>(), s = sessions.find(ref);
  if (s == null) return;
  if (s.kind == SessionKind.chat && !deps.read<HistoryCubit>().remembers) {
    final settings = deps.read<SettingsCubit>();
    settings.set(endedSessions, [
      HistoryEntry('e$ref', s.name, 'Today', s.place, 2 + (s.tokens ?? 0) ~/ 2500),
      ...settings.get(endedSessions),
    ]);
  }
  sessions.end(ref);
  if (s.terminal case final t?) deps.read<TerminalsCubit>().end(t);
}

/// The right-click menu of a session (O2-Menus, "Session row").
List<MenuEntry> sessionMenu(BuildContext context, Session s) {
  final window = context.window, deps = context.deps, sessions = context.read<SessionsCubit>();
  return [
    MenuItem('Open', onTap: () => window.openSession(s.ref)),
    MenuItem(
      'Open to the side',
      onTap: () {
        if (s.place != window.state.place) window.openPlace(s.place);
        window.openBeside(s.terminal == null ? ChatTab(s.ref) : TerminalTab(s.terminal!));
      },
    ),
    MenuItem('Open in new window', onTap: () => openInNewWindow(deps, s.ref)),
    const MenuLine(),
    if (s.state == SessionState.work && s.kind == SessionKind.chat) MenuItem('Stop', onTap: () => sessions.stop(s.ref)),
    MenuItem('Rename…', onTap: () => renameSession(window, sessions, s.ref)),
    if (s.kind == SessionKind.chat)
      MenuItem(
        'Show as terminal',
        onTap: () {
          window.openSession(s.ref);
          window.changeChat(s.ref, (v) => v.copyWith(asTerminal: true));
        },
      ),
    ..._ofAny(deps, window, s),
  ];
}

/// The last ones of its menu, here and at its tab.
List<MenuEntry> _ofAny(Deps deps, WindowCubit window, Session s) => [
  MenuItem(
    'Copy session ID',
    onTap: () {
      Clipboard.setData(ClipboardData(text: s.conversation.isEmpty ? s.ref.id : s.conversation));
      window.toast('Session ID copied');
    },
  ),
  const MenuLine(),
  MenuItem('End session', danger: true, onTap: () => endSession(deps, window, s.ref)),
];

/// What the menu of [tab] has for the session in it.
List<MenuEntry> sessionTabMenu(BuildContext context, PaneTab? tab) {
  final sessions = context.read<SessionsCubit>(), window = context.window;
  final s = switch (tab) {
    ChatTab(:final session) => sessions.find(session),
    TerminalTab(:final id) => sessions.state.where((s) => s.terminal == id).firstOrNull,
    _ => null,
  };
  if (s == null) return const [];
  return [
    const MenuLine(),
    MenuItem('Rename…', onTap: () => renameSession(window, sessions, s.ref)),
    ..._ofAny(context.deps, window, s),
  ];
}

/// A past session goes on in a terminal of its own.
Future<SessionRef> resumeInTerminal(SessionsCubit sessions, TerminalsCubit terms, HistoryEntry e) async {
  if (!terms.pretend) {
    final ref = await sessions.resume(e), id = await sessions.asTerminal(ref);
    return id == null ? ref : SessionRef(ref.node, id);
  }
  final term = await terms.open(e.place, name: 'claude', agent: true);
  return sessions.start(place: e.place, name: e.name, kind: SessionKind.terminal, terminal: term);
}

/// Signs in to Claude Code, in a terminal of the front window; [a] is another
/// account than the default one.
Future<void> signIn(BuildContext context, [ExtraAccount? a]) async {
  final deps = context.deps, here = context.window, command = context.read<AccountsCubit>().signIn(a);
  if (command == null) return;
  final front = deps.read<WindowsCubit>().frontWork;
  final work = front == null ? null : deps.read<WindowCubit>(front), place = work?.state.place;
  if (work == null || place == null) {
    return here.toast('Open a folder first: the sign-in runs in a terminal', bad: true);
  }
  if (place.node != thisNode) return here.toast('Open a folder of this Mac first', bad: true);
  final terms = deps.read<TerminalsCubit>(), id = await here.orSay(terms.open(place, name: 'Log in'));
  if (id == null) return;
  work.showTerminal(id);
  terms.run(id, command);
  if (work != here) here.toast('Go on in the terminal of ${place.name}, then check again');
}
