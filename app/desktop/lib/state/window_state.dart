// The values of one window: what is shown, open and switched on. Changed only
// by WindowCubit (window.dart).

import 'package:flutter/widgets.dart';

import '../data/models.dart';
import '../theme/metrics.dart';
import 'panes.dart';

enum MainView { work, sessions, devices }

enum LeftTab { files, search }

enum DockSide { bottom, right }

/// Something over the window: a popover, a dialog, the palette. One at a time.
@immutable
class Popup {
  const Popup(this.id, this.builder, {this.anchor, this.dim = false, this.stays = false});

  /// 'place', 'newAgent', 'palette', … Opening the same id again closes it.
  final String id;

  /// Built over the whole window; Popover and DialogFrame (kit) place
  /// themselves.
  final WidgetBuilder builder;

  /// The control it belongs to, in the window; Popover points at it.
  final Rect? anchor;

  /// Darkens the window (dialogs).
  final bool dim;

  /// A click outside does not close it.
  final bool stays;
}

@immutable
class Toast {
  const Toast(this.text, {this.bad = false});

  final String text;
  final bool bad;
}

/// The switches over one open file, so that commands can turn them.
@immutable
class FileView {
  const FileView({
    this.find = false,
    this.outline = false,
    this.annotate = false,
    this.preview = false,
    this.line = 1,
    this.column = 1,
  });

  final bool find, outline, annotate;

  /// Markdown as it reads, not its text.
  final bool preview;

  /// The caret, from 1. The status bar shows it; Go to line sets it.
  final int line, column;

  FileView copyWith({bool? find, bool? outline, bool? annotate, bool? preview, int? line, int? column}) => FileView(
    find: find ?? this.find,
    outline: outline ?? this.outline,
    annotate: annotate ?? this.annotate,
    preview: preview ?? this.preview,
    line: line ?? this.line,
    column: column ?? this.column,
  );
}

/// The switches over one chat.
@immutable
class ChatView {
  const ChatView({this.asTerminal = false, this.find = false, this.history = false});

  final bool asTerminal, find, history;

  ChatView copyWith({bool? asTerminal, bool? find, bool? history}) =>
      ChatView(asTerminal: asTerminal ?? this.asTerminal, find: find ?? this.find, history: history ?? this.history);
}

/// What is open for one folder. A window keeps one per folder it showed, so
/// going back finds everything as it was.
@immutable
class Bench {
  const Bench({required this.panes, this.dock = const [], this.dockActive, this.dockSplit = const []});

  final Panes panes;

  /// Terminals in the dock, by id.
  final List<String> dock;
  final String? dockActive;

  /// The terminals shown side by side, the active one among them; empty while
  /// only that one shows. Never just one.
  final List<String> dockSplit;

  /// Every terminal of the dock that can be seen.
  List<String> get dockShown => dockSplit.isEmpty ? [?dockActive] : dockSplit;

  /// [term] in front: in the split where it is, else in place of the active one.
  Bench front(String term) => copyWith(
    dock: dock.contains(term) ? null : [...dock, term],
    dockActive: term,
    dockSplit: dockSplit.contains(term) ? null : [for (final t in dockSplit) t == dockActive ? term : t],
  );

  /// The dock without some of its terminals.
  Bench without(bool Function(String term) gone) {
    final rest = [
      for (final t in dock)
        if (!gone(t)) t,
    ];
    final split = [
      for (final t in dockSplit)
        if (!gone(t)) t,
    ];
    var active = dockActive;
    if (active != null && gone(active)) {
      active = rest.isEmpty ? null : split.firstOrNull ?? rest[dock.indexOf(active).clamp(0, rest.length - 1)];
    }
    return copyWith(dock: rest, dockActive: active, dockSplit: split.length < 2 ? const [] : split);
  }

  static const _same = Object();

  Bench copyWith({Panes? panes, List<String>? dock, Object? dockActive = _same, List<String>? dockSplit}) => Bench(
    panes: panes ?? this.panes,
    dock: dock ?? this.dock,
    dockActive: identical(dockActive, _same) ? this.dockActive : dockActive as String?,
    dockSplit: dockSplit ?? this.dockSplit,
  );
}

@immutable
class WindowState {
  const WindowState({
    this.place,
    this.view = MainView.work,
    this.left = true,
    this.right = true,
    this.dock = true,
    this.dockSide = DockSide.bottom,
    this.leftWidth = Sz.left,
    this.rightWidth = Sz.right,
    this.dockHeight = Sz.dockHeight,
    this.dockWidth = Sz.dockWidth,
    this.leftTab = LeftTab.files,
    this.benches = const {},
    this.files = const {},
    this.chats = const {},
    this.details,
    this.popup,
    this.toast,
  });

  /// Null: no folder open, the start screen.
  final Place? place;
  final MainView view;

  /// Which columns are shown.
  final bool left, right, dock;
  final DockSide dockSide;
  final double leftWidth, rightWidth, dockHeight, dockWidth;
  final LeftTab leftTab;
  final Map<Place, Bench> benches;
  final Map<String, FileView> files;
  final Map<SessionRef, ChatView> chats;

  /// The right column shows the details of this session.
  final SessionRef? details;
  final Popup? popup;
  final Toast? toast;

  static final _empty = Bench(panes: Panes.of(const []));

  Bench get bench => benches[place] ?? _empty;
  Panes get panes => bench.panes;

  /// The tab in front in the pane with the focus.
  PaneTab? get tab => panes.focusedLeaf.active;

  /// The file the status bar and the file commands mean: the focused one, else
  /// the first pane that shows a file.
  String? get file {
    final f = tab;
    if (f is FileTab) return f.path;
    return panes.leaves.map((l) => l.active).whereType<FileTab>().firstOrNull?.path;
  }

  /// The same for sessions.
  SessionRef? get session {
    final c = tab;
    if (c is ChatTab) return c.session;
    return panes.leaves.map((l) => l.active).whereType<ChatTab>().firstOrNull?.session;
  }

  static String fileKey(Place? place, String path) => '$place:$path';

  FileView fileView(String path) => files[fileKey(place, path)] ?? const FileView();
  ChatView chatView(SessionRef ref) => chats[ref] ?? const ChatView();

  static const _same = Object();

  WindowState copyWith({
    Object? place = _same,
    MainView? view,
    bool? left,
    bool? right,
    bool? dock,
    DockSide? dockSide,
    double? leftWidth,
    double? rightWidth,
    double? dockHeight,
    double? dockWidth,
    LeftTab? leftTab,
    Map<Place, Bench>? benches,
    Map<String, FileView>? files,
    Map<SessionRef, ChatView>? chats,
    Object? details = _same,
    Object? popup = _same,
    Object? toast = _same,
  }) => WindowState(
    place: identical(place, _same) ? this.place : place as Place?,
    view: view ?? this.view,
    left: left ?? this.left,
    right: right ?? this.right,
    dock: dock ?? this.dock,
    dockSide: dockSide ?? this.dockSide,
    leftWidth: leftWidth ?? this.leftWidth,
    rightWidth: rightWidth ?? this.rightWidth,
    dockHeight: dockHeight ?? this.dockHeight,
    dockWidth: dockWidth ?? this.dockWidth,
    leftTab: leftTab ?? this.leftTab,
    benches: benches ?? this.benches,
    files: files ?? this.files,
    chats: chats ?? this.chats,
    details: identical(details, _same) ? this.details : details as SessionRef?,
    popup: identical(popup, _same) ? this.popup : popup as Popup?,
    toast: identical(toast, _same) ? this.toast : toast as Toast?,
  );
}
