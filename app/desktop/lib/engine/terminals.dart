// The terminals of the engine. Each screen is the phone's own mirror of one
// (PdTerminal): it exists only while the terminal is shown, and a little
// longer, so a terminal nobody sees costs nothing here.

import 'dart:async';
import 'dart:convert';

import 'package:playdown_mobile/data/sync/models.dart' show Json;
import 'package:playdown_mobile/features/terminal/pd_terminal.dart';
import 'package:playdown_mobile/features/terminal/term_link.dart';
import 'package:xterm/xterm.dart';

import '../data/models.dart';
import '../state/sources.dart';
import '../state/terminals.dart';
import 'local.dart';

class LiveTerminals extends TerminalsCubit {
  LiveTerminals(this._engine) : super.of(const []) {
    final link = _engine.link;
    onClose(link.on('sessions', (_) => _follow()));
    onClose(
      link.on('workspaces', (_) {
        _listed = true;
        _follow();
      }),
    );
    onClose(
      link.on('term_owner', (e) {
        final by = e['by'];
        by is String ? _owner['${e['id']}'] = by : _owner.remove('${e['id']}');
        _follow();
      }),
    );
    // Whoever holds one now is said again after a new connection.
    onClose(link.on('close', (_) => _owner.clear()));
    onClose(() {
      for (final s in _screens.values) {
        s.close();
      }
    });
  }

  /// How long one stays after it was last seen: going to another tab and back
  /// keeps the place one had scrolled to.
  static const linger = Duration(seconds: 60);

  final LocalEngine _engine;
  final _screens = <String, _Screen>{};
  final _owner = <String, String>{};
  bool _listed = false;

  void _follow() {
    if (!_listed || isClosed) return;
    final status = _engine.link.status;
    final roots = {for (final w in status.workspaces) w.ws: _engine.placeOf(w.root)};
    final now = [
      for (final r in status.sessions)
        if (r['kind'] != 'claude-ui' && roots[r['ws']] != null) _term(r, roots[r['ws']]!),
    ];
    for (final id in [..._screens.keys]) {
      if (now.every((t) => t.id != id)) _screens.remove(id)!.close();
    }
    if (!_same(now, state)) emit(now);
  }

  Term _term(Json r, Place place) {
    final id = '${r['id']}';
    return Term(
      id: id,
      name: '${r['custom'] ?? r['title'] ?? r['label']}',
      place: place,
      running: r['status'] == 'working' || r['status'] == 'blocked',
      agent: r['agent'] == true,
      usedOn: _owner[id],
    );
  }

  static bool _same(List<Term> a, List<Term> b) {
    if (a.length != b.length) return false;
    for (final (i, x) in a.indexed) {
      final y = b[i];
      if (x.id != y.id || x.name != y.name || x.place != y.place) return false;
      if (x.running != y.running || x.agent != y.agent || x.usedOn != y.usedOn) return false;
    }
    return true;
  }

  static final _empty = Terminal(maxLines: 1);

  /// An empty one until it is shown.
  @override
  Terminal? screen(String id) => _screens[id]?.pd.terminal ?? (find(id) == null ? null : _empty);

  @override
  void Function() show(String id) {
    final s = _screens[id] ??= _Screen(PdTerminal(link: termLinkOf(_engine.link), id: id, maxLines: 10000), () {
      // A new screen after each connection: the panes take it.
      if (!isClosed) emit([...state]);
    });
    s.hold();
    // Not while the pane that asks is being built.
    scheduleMicrotask(s.changed);
    var held = true;
    return () {
      if (!held) return;
      held = false;
      s.release(() {
        if (_screens[id] == s) _screens.remove(id);
        s.close();
      });
    };
  }

  /// The size of who attaches last counts.
  @override
  void takeOver(String id) => _screens[id]?.pd.resumed();

  @override
  Future<String> open(Place place, {String name = 'zsh', bool agent = false}) async {
    final ws = await _engine.workspace(place);
    final got = await _engine.call<Json>('term_open', {'ws': ws, 'cwd': _engine.pathOf(place), 'agent': agent});
    final id = '${got['id']}';
    for (var i = 0; i < 100 && find(id) == null; i++) {
      await Future<void>.delayed(const Duration(milliseconds: 50));
    }
    if (find(id) == null) throw const Refused('The terminal did not open');
    return id;
  }

  @override
  void rename(String id, String name) => _engine.link.send({'op': 'rename', 'id': id, 'name': name});

  @override
  void interrupt(String id) => _engine.link.send({'op': 'interrupt', 'id': id});

  @override
  void run(String id, String command) =>
      _engine.link.send({'op': 'input', 'id': id, 'data': base64Encode(utf8.encode('$command\r'))});

  /// The screen here, and ⌃L so that the program draws its line again.
  @override
  void clear(String id) {
    final t = _screens[id]?.pd.terminal;
    if (t == null) return;
    t.write('\x1b[2J\x1b[3J\x1b[H');
    t.textInput('\x0c');
  }

  @override
  void end(String id) {
    if (find(id) != null) _engine.link.send({'op': 'close', 'id': id});
  }
}

class _Screen {
  _Screen(this.pd, this._tell) {
    pd.addListener(changed);
  }

  final PdTerminal pd;
  final void Function() _tell;
  Terminal? _last;
  int _views = 0;
  Timer? _later;

  void changed() {
    if (identical(_last, pd.terminal)) return;
    _last = pd.terminal;
    _tell();
  }

  void hold() {
    _views++;
    _later?.cancel();
  }

  void release(void Function() gone) {
    if (--_views == 0) _later = Timer(LiveTerminals.linger, gone);
  }

  void close() {
    _later?.cancel();
    pd
      ..removeListener(changed)
      ..dispose();
  }
}
