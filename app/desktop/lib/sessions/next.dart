// From one session to the next with the keyboard, whatever its folder.

import '../chat/phone_chat.dart' show typeInChat;
import '../data/models.dart';
import '../state/commands.dart';
import '../state/panes.dart';
import '../state/window.dart';
import '../state/work.dart';
import '../terminal/commands.dart' show focusTerminal, typedTerminal;

/// Every chat and terminal this window can go to: folder by folder, and in a
/// folder as its tabs are and then its dock. What is not a tab yet comes last.
List<(Place, PaneTab)> sessionsInOrder(CommandContext c) {
  final there = <Place, Set<PaneTab>>{for (final p in c.deps.read<PlacesCubit>().state) p: {}};
  for (final s in c.sessions.state) {
    if (s.kind == SessionKind.chat) (there[s.place] ??= {}).add(ChatTab(s.ref));
  }
  for (final t in c.terminals.state) {
    (there[t.place] ??= {}).add(TerminalTab(t.id));
  }
  final devices = c.deps.read<DevicesCubit>();
  // A folder that another window shows stays there.
  bool here(Place p) => p == c.state.place || devices.mayOpen(p.node) && c.windows.windowOf(p) == null;
  return [
    for (final MapEntry(key: place, value: all) in there.entries)
      if (all.isNotEmpty && here(place))
        for (final t in {...?_tabs(c.state.benches[place])?.where(all.contains), ...all}) (place, t),
  ];
}

Iterable<PaneTab>? _tabs(Bench? b) => b?.panes.allTabs.followedBy(b.dock.map(TerminalTab.new));

/// The one with the keyboard, else the one that is seen.
PaneTab? _now(CommandContext c) {
  final s = c.state, typed = typedTerminal(c), chat = s.session, term = s.dock ? s.bench.dockActive : null;
  if (typed != null) return TerminalTab(typed);
  if (s.tab case final ChatTab t) return t;
  if (s.tab case final TerminalTab t) return t;
  return chat != null ? ChatTab(chat) : (term != null ? TerminalTab(term) : null);
}

/// The next session, or the one before: shown, and with the keyboard.
void stepSession(CommandContext c, int by) {
  final all = sessionsInOrder(c), now = _now(c), window = c.window;
  if (all.isEmpty) return;
  var at = all.indexWhere((s) => s.$1 == c.state.place && s.$2 == now);
  if (at >= 0) {
    at = (at + by) % all.length;
  } else {
    // Only files are seen: the first or the last one of this folder.
    bool inPlace((Place, PaneTab) s) => s.$1 == c.state.place;
    at = by > 0 ? all.indexWhere(inPlace) : all.lastIndexWhere(inPlace);
    if (at < 0) at = by > 0 ? 0 : all.length - 1;
  }
  final (place, tab) = all[at];
  if (place != c.state.place) window.openPlace(place);
  if (tab case TerminalTab(:final id)) return focusTerminal(c, id);
  window.openTab(tab);
  typeInChat(c.windowId, (tab as ChatTab).session);
}
