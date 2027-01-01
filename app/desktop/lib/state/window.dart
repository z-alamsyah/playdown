// What one window shows. There is one WindowCubit per window, by its id;
// widgets take it from the context:
//
//   context.window                        the cubit, in callbacks
//   context.win((w) => w.view)            a part of its state, in build
//
// Nothing here knows a widget, except a [Popup], which carries its builder so
// that every area can open its own without adding it to a list here.

import 'dart:async';

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../data/models.dart';
import '../data/sample/data.dart';
import '../theme/metrics.dart';
import 'files.dart';
import 'keep.dart';
import 'panes.dart';
import 'settings.dart';
import 'terminals.dart';
import 'window_keep.dart';
import 'window_scope.dart';
import 'lost.dart';
import 'window_state.dart';
import 'work.dart';

export 'window_scope.dart';
export 'window_state.dart';

class WindowCubit extends AppCubit<WindowState> {
  WindowCubit(this._deps, this.id, {Place? place}) : super(const WindowState()) {
    final files = _deps.read<FilesCubit>();
    files.moves.addListener(_filesMoved);
    onClose(() => files.moves.removeListener(_filesMoved));
    onClose(() => _toast?.cancel());
    // Tabs of what is no longer there close by themselves.
    final sessions = _deps.listen((SessionsCubit c) => c.state, (_, _) => _sessionsChanged());
    onClose(sessions.close);
    // Tabs of last time that wait for an engine that ended meanwhile.
    final lost = _deps.listen((LostCubit c) => c.state, (_, now) {
      if (now.sessions.isEmpty) return;
      final all = _deps.read<TerminalsCubit>().state;
      _terminalsChanged(all, all);
    });
    onClose(lost.close);
    final terms = _deps.listen((TerminalsCubit c) => c.state, _terminalsChanged);
    onClose(terms.close);
    // And a folder of a computer that left the group.
    final devices = _deps.listen((DevicesCubit c) => c.state, (_, _) {
      final node = state.place?.node;
      if (node != null && !_deps.read<DevicesCubit>().mayOpen(node)) closePlace();
    });
    onClose(devices.close);
    follow(files.troubles.stream, (words) => toast(words, bad: true));
    follow(_deps.read<SettingsCubit>().troubles.stream, (words) => toast(words, bad: true));
    if (place != null) openPlace(place);
  }

  final Deps _deps;
  final String id;

  Timer? _toast;

  /// Filled by [Anchor]; ask with [anchorOf].
  final Map<String, BuildContext> anchors = {};

  /// Where the control called [name] is ([Anchor]), so that a popover opened
  /// by a shortcut points at the button that also opens it.
  Rect? anchorOf(String name) {
    final c = anchors[name];
    if (c == null || !c.mounted) return null;
    // Of the Work view while another one is shown.
    final hidden = c.findAncestorWidgetOfExactType<Offstage>()?.offstage ?? false;
    return hidden ? null : c.anchor;
  }

  @override
  void emit(WindowState state) {
    super.emit(state);
    _deps.read<Keep>().changed();
  }

  // ---- the folder and the view ----

  /// As it was when the app closed, without what is gone by now.
  void openKept(Map<String, Object?> json) => emit(
    windowOfJson(
      json,
      hasPlace: (p) => _deps.read<DevicesCubit>().mayOpen(p.node),
      has: (p, t) => switch (t) {
        // Its engine has not said yet what there is.
        ChatTab() || TerminalTab() when !_deps.read<SessionsCubit>().knows(p.node) => true,
        ChatTab(:final session) => _deps.read<SessionsCubit>().find(session) != null,
        FileTab(:final path) => _deps.read<FilesCubit>().mayHave(p, path),
        TerminalTab(:final id) => _deps.read<TerminalsCubit>().find(id)?.place == p,
      },
    ),
  );

  void openPlace(Place place) {
    _deps.read<PlacesCubit>().opened(place);
    emit(
      state.copyWith(
        place: place,
        view: MainView.work,
        details: null,
        benches: state.benches.containsKey(place) ? null : {...state.benches, place: _firstBench(place)},
      ),
    );
  }

  void closePlace() => emit(state.copyWith(place: null, details: null));

  static const _firstFile = 'src/api/paging.ts';

  /// What a folder opens with. The sample opens as in the design.
  Bench _firstBench(Place place) {
    final dock = [for (final t in _deps.read<TerminalsCubit>().at(place)) t.id];
    final chats = [
      for (final s in _deps.read<SessionsCubit>().state)
        if (s.place == place && s.kind == SessionKind.chat) ChatTab(s.ref),
    ];
    if (!withSample || place != webApp || !_deps.read<FilesCubit>().mayHave(place, _firstFile)) {
      return Bench(panes: Panes.of(chats), dock: dock, dockActive: dock.firstOrNull);
    }
    Future.microtask(() => isClosed ? null : changeFile(_firstFile, (v) => v.copyWith(line: 17, column: 31)));
    return Bench(
      panes: Panes.beside([
        chats,
        const [FileTab(_firstFile), FileTab('docs/plan.md')],
      ]),
      dock: dock,
      dockActive: dock.firstOrNull,
    );
  }

  void show(MainView view) => emit(state.copyWith(view: view));

  /// Opens the left column on its Files or Search tab.
  void showLeft(LeftTab tab) => emit(state.copyWith(left: true, leftTab: tab, view: MainView.work));

  // ---- the columns and the dock ----

  void toggleLeft() => emit(state.copyWith(left: !state.left));
  void toggleRight() => emit(state.copyWith(right: !state.right));

  void toggleDock() {
    if (!state.dock && state.bench.dock.isEmpty) {
      newTerminal();
      return;
    }
    emit(state.copyWith(dock: !state.dock));
  }

  void dockAt(DockSide side) => emit(state.copyWith(dockSide: side, dock: true));

  void resizeLeft(double by) => emit(state.copyWith(leftWidth: (state.leftWidth + by).clamp(Sz.leftMin, Sz.leftMax)));
  void resizeRight(double by) =>
      emit(state.copyWith(rightWidth: (state.rightWidth - by).clamp(Sz.rightMin, Sz.rightMax)));

  /// [most] is what the window has room for.
  void resizeDock(double by, double most) {
    final to = most < Sz.dockMin ? Sz.dockMin : most;
    emit(
      state.dockSide == DockSide.bottom
          ? state.copyWith(dockHeight: (state.dockHeight - by).clamp(Sz.dockMin, to))
          : state.copyWith(
              dockWidth: (state.dockWidth - by).clamp(Sz.dockMin * 2, to < Sz.dockMin * 2 ? Sz.dockMin * 2 : to),
            ),
    );
  }

  // ---- panes and tabs ----

  void panes(Panes Function(Panes p) how) => _bench((b) => b.copyWith(panes: how(b.panes)));

  void openTab(PaneTab tab, {int? into}) {
    emit(state.copyWith(view: MainView.work));
    panes((p) => p.open(tab, into: into));
  }

  /// Beside the pane with the focus: in the next pane when there is one.
  void openBeside(PaneTab tab) {
    emit(state.copyWith(view: MainView.work));
    panes((p) {
      final all = p.leaves, i = all.indexWhere((l) => l.id == p.focusedLeaf.id);
      return i + 1 < all.length ? p.open(tab, into: all[i + 1].id) : p.split(all[i].id, tab, DropSide.right);
    });
  }

  void openFile(String path, {int? line}) {
    openTab(FileTab(path));
    if (line != null) changeFile(path, (v) => v.copyWith(line: line, column: 1, preview: false));
  }

  /// Shows a session wherever it is: its folder, then its tab (or terminal).
  void openSession(SessionRef ref) {
    final s = _deps.read<SessionsCubit>().find(ref);
    if (s == null) return;
    if (s.place != state.place) openPlace(s.place);
    if (s.kind == SessionKind.terminal && s.terminal != null) return showTerminal(s.terminal!);
    openTab(ChatTab(ref));
  }

  /// Closes it without a question; a file with unsaved text is asked about
  /// first by the caller (command 'tab.close').
  void closeTab(int pane, PaneTab tab) => panes((p) => p.close(pane, tab));

  bool _splitting = false;

  /// A new pane beside or below. A file is then shown in both. A session never
  /// is: there comes the next one of this pane that cannot be seen, or a new one
  /// like the one in front, a chat or a terminal.
  Future<void> split(DropSide side, {int? pane}) async {
    final place = state.place, p = state.panes, l = p.leaf(pane ?? p.focused) ?? p.focusedLeaf, tab = l.active;
    if (place == null || tab == null) return;
    if (tab is FileTab) return panes((p) => p.split(l.id, tab, side));
    final i = l.tabs.indexOf(tab);
    final next = [
      ...l.tabs.skip(i + 1),
      ...l.tabs.take(i),
    ].where((t) => t is! FileTab && p.leaves.every((l) => l.active != t)).firstOrNull;
    if (next != null) return panes((p) => p.moveTab(next, l.id, l.id, side));
    // Once for a double click.
    if (_splitting) return;
    _splitting = true;
    try {
      final PaneTab? fresh;
      if (tab is ChatTab) {
        final ref = await orSay(_deps.read<SessionsCubit>().start(place: place));
        fresh = ref == null ? null : ChatTab(ref);
      } else {
        // It is in the dock until we have its id; an empty dock does not open for that.
        if (state.bench.dock.isEmpty) emit(state.copyWith(dock: false));
        final id = await orSay(_deps.read<TerminalsCubit>().open(place));
        fresh = id == null ? null : TerminalTab(id);
      }
      if (fresh == null || isClosed) return;
      _bench(at: place, (b) {
        final to = b.panes.leaf(l.id) ?? b.panes.focusedLeaf;
        return b.without((t) => TerminalTab(t) == fresh).copyWith(panes: b.panes.split(to.id, fresh!, side));
      });
    } finally {
      _splitting = false;
    }
  }

  void nextTab(int step) => panes((p) {
    final l = p.focusedLeaf;
    if (l.tabs.length < 2) return p;
    return p.activate(l.id, l.tabs[(l.tabs.indexOf(l.active!) + step) % l.tabs.length]);
  });

  void nextPane(int step) => panes((p) {
    final all = p.leaves, i = all.indexWhere((l) => l.id == p.focusedLeaf.id);
    return p.focus(all[(i + step) % all.length].id);
  });

  // ---- terminals in the dock ----

  Future<void> newTerminal() async {
    final place = state.place;
    if (place == null) return;
    final id = await orSay(_deps.read<TerminalsCubit>().open(place));
    if (id != null && !isClosed) showTerminal(id);
  }

  /// In the pane that has it as a tab, else in the dock.
  void showTerminal(String term) {
    if (state.panes.leafWith(TerminalTab(term)) != null) return openTab(TerminalTab(term));
    emit(state.copyWith(view: MainView.work, dock: true));
    _bench((b) => b.front(term));
  }

  /// One more beside those shown: [term], or a new terminal.
  Future<void> splitDock({String? term}) async {
    final place = state.place, active = state.bench.dockActive;
    if (place == null || active == null) return newTerminal();
    final other = term ?? await orSay(_deps.read<TerminalsCubit>().open(place));
    if (other == null || isClosed || state.bench.dockShown.contains(other)) return;
    _bench(
      (b) => b.copyWith(dock: b.dock.contains(other) ? null : [...b.dock, other], dockSplit: [...b.dockShown, other]),
    );
  }

  /// Back to one.
  void unsplitDock() => _bench((b) => b.copyWith(dockSplit: const []));

  /// Not shown any more; it stays as a tab of the dock.
  void hideFromSplit(String term) => _bench((b) {
    final shown = b.without((t) => t == term);
    return shown.copyWith(dock: b.dock);
  });

  /// Ends the terminal; the dock closes with its last one.
  void closeTerminal(String term) => _deps.read<TerminalsCubit>().end(term);

  /// Orders the dock: [term] at [index].
  void moveTerminal(String term, int index) => _bench((b) {
    final all = [...b.dock]..remove(term);
    all.insert(index.clamp(0, all.length), term);
    return b.copyWith(dock: all);
  });

  // ---- dragging a tab ----

  /// A tab let go over pane [to]; [from] null: it comes from the dock.
  void dropOnPane(PaneTab tab, int? from, int to, DropSide side, {int? index}) {
    if (from != null) return panes((p) => p.moveTab(tab, from, to, side, index: index));
    _bench((b) {
      final panes = side == DropSide.centre ? b.panes.insert(to, tab, index ?? 1 << 20) : b.panes.split(to, tab, side);
      return tab is TerminalTab ? b.without((t) => t == tab.id).copyWith(panes: panes) : b.copyWith(panes: panes);
    });
    if (state.bench.dock.isEmpty) emit(state.copyWith(dock: false));
  }

  /// A terminal let go over the dock, at [index].
  void dropOnDock(TerminalTab tab, int? from, int index) {
    if (from == null) return moveTerminal(tab.id, index);
    _bench((b) {
      final dock = [...b.dock]..insert(index.clamp(0, b.dock.length), tab.id);
      return b.copyWith(panes: b.panes.close(from, tab), dock: dock).front(tab.id);
    });
  }

  void _terminalsChanged(List<Term>? before, List<Term> all) {
    bool gone(String id) => all.every((t) => t.id != id) && !_becomes.contains(TerminalTab(id));
    // Opened elsewhere, by a phone or another window: a tab in the dock.
    for (final t in all) {
      final b = state.benches[t.place];
      if (b == null || b.dock.contains(t.id) || b.panes.leafWith(TerminalTab(t.id)) != null) continue;
      if (before?.any((x) => x.id == t.id) ?? false) continue;
      final now = b.copyWith(dock: [...b.dock, t.id], dockActive: b.dockActive ?? t.id);
      emit(state.copyWith(benches: {...state.benches, t.place: now}));
    }
    final now = state;
    if (!now.benches.values.any(
      (b) => b.dock.any(gone) || b.panes.allTabs.any((t) => t is TerminalTab && gone(t.id)),
    )) {
      return;
    }
    _remember();
    final benches = {
      for (final MapEntry(key: place, value: b) in now.benches.entries)
        place: b.without(gone).copyWith(panes: b.panes.map((t) => t is TerminalTab && gone(t.id) ? null : t)),
    };
    final next = now.copyWith(benches: benches);
    emit(next.copyWith(dock: next.dock && next.bench.dock.isNotEmpty));
  }

  // ---- the switches over a file and a chat ----

  void changeFile(String path, FileView Function(FileView v) how) =>
      emit(state.copyWith(files: {...state.files, WindowState.fileKey(state.place, path): how(state.fileView(path))}));

  void changeChat(SessionRef ref, ChatView Function(ChatView v) how) =>
      emit(state.copyWith(chats: {...state.chats, ref: how(state.chatView(ref))}));

  /// Shows the details of a session in the right column; again, or null: back
  /// to the activity.
  void showDetails(SessionRef? ref) =>
      emit(state.copyWith(details: ref == state.details ? null : ref, right: ref == null ? null : true));

  // ---- over the window ----

  void open(Popup p) => emit(state.copyWith(popup: state.popup?.id == p.id ? null : p));

  /// Closes what is open; with [id] only that one.
  void closePopup([String? id]) {
    if (state.popup != null && (id == null || state.popup!.id == id)) emit(state.copyWith(popup: null));
  }

  /// What [what] gives; null when the engine said no, which is said here.
  Future<T?> orSay<T>(Future<T> what) async {
    try {
      return await what;
    } on Refused catch (e) {
      if (!isClosed) toast(e.words, bad: true);
      return null;
    }
  }

  /// Waits for [act], and says [done] or why not.
  Future<bool> did(Future<void> act, [String done = '']) async {
    try {
      await act;
    } on Refused catch (e) {
      if (!isClosed) toast(e.words, bad: true);
      return false;
    }
    if (done.isNotEmpty && !isClosed) toast(done);
    return true;
  }

  /// A few words at the bottom, gone by themselves.
  void toast(String text, {bool bad = false}) {
    _toast?.cancel();
    emit(state.copyWith(toast: Toast(text, bad: bad)));
    _toast = Timer(const Duration(milliseconds: 2600), () => isClosed ? null : emit(state.copyWith(toast: null)));
  }

  // ---- inside ----

  /// [at]: of that folder, also when another one is open by now.
  void _bench(Bench Function(Bench b) how, {Place? at}) {
    final place = at ?? state.place;
    if (place == null) return;
    final b = place == state.place ? state.bench : state.benches[place];
    if (b != null) emit(state.copyWith(benches: {...state.benches, place: how(b)}));
  }

  void _sessionsChanged() {
    final sessions = _deps.read<SessionsCubit>();
    bool gone(SessionRef r) => sessions.knows(r.node) && sessions.find(r) == null;
    bool closes(PaneTab t) => t is ChatTab && gone(t.session) && !_becomes.contains(t);
    if (state.benches.values.any((b) => b.panes.allTabs.any(closes))) {
      _remember();
      _everyBench((p) => p.map((t) => closes(t) ? null : t));
    }
    if (state.details case final d? when gone(d)) emit(state.copyWith(details: null));
  }

  /// Folders as they were before what was open in them ended with its engine.
  WindowState? _before;
  DateTime? _beforeAt;

  void _remember() {
    final now = DateTime.now(), at = _beforeAt;
    // Chats and terminals do not go at the same moment.
    if (at != null && now.difference(at) < const Duration(seconds: 5)) return;
    if (_before != null && _deps.read<LostCubit>().state.sessions.isNotEmpty) return;
    _before = state;
    _beforeAt = now;
  }

  /// Puts what is open again where it was before the engine ended.
  void backAgain() {
    final was = _before;
    _before = _beforeAt = null;
    if (was == null) return;
    final sessions = _deps.read<SessionsCubit>(), terms = _deps.read<TerminalsCubit>();
    final benches = {...state.benches};
    for (final MapEntry(key: place, value: b) in was.benches.entries) {
      final now = benches[place];
      if (now == null) continue;
      var panes = b.panes.map(
        (t) => switch (t) {
          ChatTab(:final session) => sessions.find(session) == null ? null : t,
          TerminalTab(:final id) => terms.find(id) == null ? null : t,
          FileTab() => t,
        },
      );
      // Opened since.
      for (final t in now.panes.allTabs) {
        if (panes.leafWith(t) == null) panes = panes.open(t);
      }
      bool inPane(String id) => panes.leafWith(TerminalTab(id)) != null;
      final old = b.without((id) => terms.find(id) == null || inPane(id));
      final dock = [
        ...old.dock,
        for (final id in now.dock)
          if (!old.dock.contains(id) && !inPane(id)) id,
      ];
      benches[place] = old.copyWith(panes: panes, dock: dock, dockActive: old.dockActive ?? dock.firstOrNull);
    }
    final next = state.copyWith(benches: benches);
    emit(next.copyWith(dock: next.bench.dock.isNotEmpty && (state.dock || was.dock)));
  }

  /// Tabs that become another one: they stay until then.
  final _becomes = <PaneTab>{};

  /// [old] becomes what [next] gives, at its place; else it stays.
  Future<void> swapTab(PaneTab old, Future<PaneTab> next) async {
    _becomes.add(old);
    final now = await orSay(next);
    _becomes.remove(old);
    if (isClosed) return;
    if (now != null) {
      _everyBench((p) => p.map((t) => t == old ? now : t));
      // A new terminal goes to the dock by itself.
      if (now is TerminalTab) {
        emit(
          state.copyWith(
            benches: {for (final e in state.benches.entries) e.key: e.value.without((id) => id == now.id)},
          ),
        );
        if (state.dock && state.bench.dock.isEmpty) emit(state.copyWith(dock: false));
      }
      openTab(now);
    }
    _sessionsChanged();
    final all = _deps.read<TerminalsCubit>().state;
    _terminalsChanged(all, all);
  }

  void _everyBench(Panes Function(Panes p) how) => emit(
    state.copyWith(
      benches: {for (final e in state.benches.entries) e.key: e.value.copyWith(panes: how(e.value.panes))},
    ),
  );

  void _filesMoved() {
    final (place, at) = _deps.read<FilesCubit>().moves.value!;
    final b = state.benches[place];
    if (b == null) return;
    final panes = b.panes.map((t) {
      if (t is! FileTab) return t;
      final to = at(t.path);
      return to == t.path ? t : (to == null ? null : FileTab(to));
    });
    emit(
      state.copyWith(
        benches: {
          ...state.benches,
          place: b.copyWith(panes: panes),
        },
      ),
    );
  }
}
