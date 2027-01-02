// Notifications: an agent needs an answer or is done, a command in a terminal
// ended. What is in front of the person is not told again.

import 'dart:async';

import 'package:playdown_mobile/app/di/di.dart';

import '../data/models.dart';
import '../devices/device_state.dart' show showDevice;
import '../settings/general.dart' show GeneralSettings;
import '../state/panes.dart';
import '../state/settings.dart';
import '../state/terminals.dart';
import '../state/window.dart';
import '../state/windows.dart';
import '../state/work.dart';
import '../terminal/extras.dart';

class Notices {
  Notices(this._deps) {
    final sessions = _deps.listen((SessionsCubit c) => c.state, (_, all) => _sessions(all));
    final terms = _deps.listen((TerminalsCubit c) => c.state, (_, _) => _terminals());
    final extras = _extras..addListener(_terminals);
    _sessions(_deps.read<SessionsCubit>().state);
    _terminals();
    _started = true;
    _deps.onClose(() {
      sessions.close();
      terms.close();
      extras.removeListener(_terminals);
      unawaited(_waiting?.cancel());
    });
  }

  final Deps _deps;
  Map<SessionRef, SessionState> _was = {};
  Map<String, (bool, TermEnd)> _ran = {};
  bool _started = false;

  /// For what was asked to open and is not known yet.
  StreamSubscription<Object?>? _waiting;

  TermExtras get _extras => TermExtras.from(_deps);
  WindowsCubit get _windows => _deps.read<WindowsCubit>();

  void _sessions(List<Session> all) {
    final was = _was;
    _was = {for (final s in all) s.ref: s.state};
    if (!_started) return;
    for (final s in all) {
      final before = was[s.ref];
      if (before == s.state) continue;
      final title = switch (s.state) {
        SessionState.ask => 'Agent needs input',
        SessionState.done when before == SessionState.work => 'Agent finished',
        SessionState.err when before == SessionState.work => 'Agent stopped with an error',
        _ => null,
      };
      if (title == null) continue;
      _tell(
        s.state == SessionState.ask ? GeneralSettings.notifyAsk : GeneralSettings.notifyDone,
        'session:${s.ref}',
        title,
        s.name,
        front: _inFront((w) => w.panes.leaves.any((l) => l.active == ChatTab(s.ref))),
      );
    }
  }

  void _terminals() {
    final was = _ran, all = _deps.read<TerminalsCubit>().state;
    _ran = {for (final t in all) t.id: (t.running, _extras.endOf(t.id))};
    if (!_started) return;
    for (final t in all) {
      final before = was[t.id], now = _ran[t.id]!;
      if (before == null || before == now) continue;
      final title = switch (now.$2) {
        TermEnd.failed when before.$2 != TermEnd.failed =>
          _extras.canRunAgain ? 'Command failed (exit 1)' : 'Terminal ended (exit ${t.exit})',
        TermEnd.none when before.$1 && !now.$1 => 'Command finished',
        _ => null,
      };
      if (title == null) continue;
      _tell(
        GeneralSettings.notifyTerminal,
        'terminal:${t.id}',
        title,
        t.name,
        front: _inFront(
          (w) => w.dock && w.bench.dockShown.contains(t.id) || w.panes.leaves.any((l) => l.active == TerminalTab(t.id)),
        ),
      );
    }
  }

  void _tell(Setting<bool> on, String id, String title, String body, {required bool front}) {
    if (_deps.read<SettingsCubit>().get(on)) _deps.read<NativeWindows>().notify(id, title, body, front: front);
  }

  /// In the window that is used now.
  bool _inFront(bool Function(WindowState w) shown) {
    final id = _windows.state.active;
    if (id == null || _windows.state.work.every((w) => w.id != id)) return false;
    final w = _deps.read<WindowCubit>(id).state;
    return w.view == MainView.work && w.place != null && shown(w);
  }

  /// The same as [open], once the session or the device is known; not after a
  /// minute.
  void openSoon(String id) {
    final devices = _deps.read<DevicesCubit>(), sessions = _deps.read<SessionsCubit>();
    id.startsWith('device:')
        ? _soon(id, devices.state, devices.stream, (d) => 'device:${d.id}')
        : _soon(id, sessions.state, sessions.stream, (s) => 'session:${s.ref}');
  }

  void _soon<T>(String id, List<T> now, Stream<List<T>> later, String Function(T) idOf) {
    bool has(List<T> all) => all.any((one) => id == idOf(one));
    unawaited(_waiting?.cancel());
    _waiting = null;
    if (has(now)) return scheduleMicrotask(() => open(id));
    final from = DateTime.now();
    late final StreamSubscription<List<T>> sub;
    _waiting = sub = later.listen((all) {
      final there = has(all);
      if (!there && DateTime.now().difference(from) < const Duration(minutes: 1)) return;
      unawaited(sub.cancel());
      if (there) scheduleMicrotask(() => open(id));
    });
  }

  /// A notification was clicked, or a device in the menu of the icon in the menu
  /// bar: what it is about comes to the front.
  void open(String id) {
    final what = id.substring(id.indexOf(':') + 1);
    final session = _was.keys.where((r) => id.startsWith('session:') && '$r' == what).firstOrNull;
    final term = id.startsWith('terminal:') ? _deps.read<TerminalsCubit>().find(what) : null;
    final place = session == null ? term?.place : _deps.read<SessionsCubit>().find(session)?.place;
    final to = (place == null ? null : _windows.windowOf(place)) ?? _windows.frontWork;
    if (to == null) return;
    _windows.focus(to);
    final window = _deps.read<WindowCubit>(to);
    if (id.startsWith('device:')) return showDevice(window, _deps, what);
    if (place == null) return;
    if (session != null) return window.openSession(session);
    if (window.state.place != place) window.openPlace(place);
    window.showTerminal(what);
  }
}
