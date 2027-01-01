// The open windows. Only this list says which there are: the native windows
// (lib/shell/windows.dart) follow it.

import 'package:flutter/foundation.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../data/models.dart';
import 'keep.dart';
import 'settings.dart';
import 'window.dart';
import 'window_keep.dart';

enum WindowKind { work, settings }

@immutable
class WindowInfo {
  const WindowInfo(this.id, this.kind);

  final String id;
  final WindowKind kind;
}

@immutable
class WindowsState {
  const WindowsState({this.all = const [], this.active, this.settings = 'General'});

  final List<WindowInfo> all;

  /// The one with the keyboard, or that had it last.
  final String? active;

  /// The section the Settings window shows.
  final String settings;

  List<WindowInfo> get work => [
    for (final w in all)
      if (w.kind == WindowKind.work) w,
  ];

  /// 'Window 2': what a person calls it, by the order of opening.
  int numberOf(String id) => work.indexWhere((w) => w.id == id) + 1;
}

/// What was copied, when it is not text.
class Pasted {
  const Pasted({this.pictures = const [], this.paths = const []});

  /// Name and content, small enough to send.
  final List<(String, Uint8List)> pictures;
  final List<String> paths;
}

/// What the Mac does with a window, and for the app around it. The app puts in the real one; tests run
/// with this, which does nothing.
class NativeWindows {
  void drag(String id) {}
  void zoom(String id) {}
  void minimize(String id) {}
  void focus(String id) {}
  void quit() {}

  /// Opens [url] in the browser; false when the Mac cannot.
  Future<bool> openUrl(String url) async => true;

  /// Shows a file in Finder, or opens it in its app; false when it is not on
  /// this disk. '~/' is the home folder.
  Future<bool> reveal(String path) async => false;
  Future<bool> openFile(String path) async => false;

  /// Pictures and files on the clipboard; null when it is text.
  Future<Pasted?> pasted() async => null;

  /// The Mac's own window to pick files, at most [limit]; empty: cancelled.
  Future<Pasted?> pickFiles(int limit) async => null;

  /// The Mac's own window to pick a folder of this Mac; null: cancelled. Without
  /// [picksFolders] there is none, and the app shows its own list.
  Future<String?> pickFolder() async => null;
  bool get picksFolders => false;

  /// Tells the person something. [front]: it is in front already, so nothing
  /// is said while the app is used.
  void notify(String id, String title, String body, {bool front = false}) {}

  /// Shows the icon in the menu bar, unless it is there: a program of its own,
  /// that stays until the engine ends. [args]: its socket, and the file with the
  /// settings, for what is told while the app is closed.
  Future<void> menuBar(List<String> args) async {}

  /// A work window is closed: its size and place are not kept.
  void forgetFrame(String id) {}
}

class WindowsCubit extends AppCubit<WindowsState> {
  WindowsCubit(this._deps) : super(const WindowsState()) {
    onClose(_keep.close);
    _keep.ask(
      'windows',
      () => [
        for (final w in state.work)
          {'id': w.id, 'front': w.id == frontWork, ...windowJson(_deps.read<WindowCubit>(w.id).state)},
      ],
    );
  }

  final Deps _deps;
  int _next = 1;
  String? _front;

  /// The work window in front, or that was there before Settings.
  String? get frontWork => state.work.any((w) => w.id == _front) ? _front : state.work.lastOrNull?.id;

  @override
  void emit(WindowsState state) {
    super.emit(state);
    _keep.changed();
    final now = state.active;
    if (now != null && now != 'settings') _front = now;
  }

  NativeWindows get _native => _deps.read<NativeWindows>();
  Keep get _keep => _deps.read<Keep>();

  /// The colour of all windows (Settings, General).
  static const colour = Setting<int>('window.colour', 0, keep: true);

  /// Until 2.0.0 (3) each window had its own: the one in front decides.
  void _oneColour(List<WindowInfo> all, String? front) {
    final settings = _deps.read<SettingsCubit>();
    int? first;
    for (final id in [?front, for (final w in all) w.id]) {
      final old = Setting<int>('window.colour.$id', 0, keep: true), was = settings.get(old);
      if (was == 0) continue;
      first ??= was;
      settings.forget(old);
    }
    if (first != null && settings.get(colour) == 0) settings.set(colour, first);
  }

  /// The windows as they were when the app closed; false: there were none.
  bool openKept() {
    final all = <WindowInfo>[];
    String? front;
    final kept = _keep['windows'];
    for (final w in kept is List ? kept : const []) {
      if (w case {'id': final String id} when RegExp(r'^w\d{1,6}$').hasMatch(id) && all.every((x) => x.id != id)) {
        _deps.read<WindowCubit>(id).openKept(w.cast());
        all.add(WindowInfo(id, WindowKind.work));
        if (w['front'] == true) front = id;
        final n = int.parse(id.substring(1));
        if (n >= _next) _next = n + 1;
      }
    }
    if (all.isEmpty) return false;
    _oneColour(all, front);
    emit(WindowsState(all: all, active: front ?? all.last.id, settings: state.settings));
    return true;
  }

  /// A new window, on [place] or on the start screen; its id.
  String openWork([Place? place]) {
    final id = 'w${_next++}';
    if (place != null) _deps.read<WindowCubit>(id).openPlace(place);
    emit(WindowsState(all: [...state.all, WindowInfo(id, WindowKind.work)], active: id, settings: state.settings));
    return id;
  }

  /// The one Settings window, on [section] ('General', 'Shortcuts', …).
  void openSettings([String? section]) {
    const id = 'settings';
    final there = state.all.any((w) => w.id == id);
    emit(
      WindowsState(
        all: there ? state.all : [...state.all, const WindowInfo(id, WindowKind.settings)],
        active: id,
        settings: section ?? state.settings,
      ),
    );
    if (there) _native.focus(id);
  }

  void closeWindow(String id) {
    if (state.all.every((w) => w.id != id)) return;
    final rest = [
      for (final w in state.all)
        if (w.id != id) w,
    ];
    emit(
      WindowsState(
        all: rest,
        active: state.active == id ? rest.lastOrNull?.id : state.active,
        settings: state.settings,
      ),
    );
    _deps.forget<WindowCubit>(id);
    _native.forgetFrame(id);
  }

  /// The Mac says window [id] has the keyboard now.
  void activated(String id) {
    if (state.active != id) emit(WindowsState(all: state.all, active: id, settings: state.settings));
  }

  void focus(String id) {
    activated(id);
    _native.focus(id);
  }

  /// The window that shows [place], if one does.
  String? windowOf(Place place) =>
      state.work.where((w) => _deps.read<WindowCubit>(w.id).state.place == place).firstOrNull?.id;
}
