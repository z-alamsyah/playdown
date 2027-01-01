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
import 'group.dart';
import 'local.dart';

class LiveTerminals extends TerminalsCubit {
  LiveTerminals(this._engines) : super.of(const []) {
    final stop = _engines.each((e) {
      final of = _of[e.node] = _Terminals(e);
      return [
        e.link.on('sessions', (_) => _follow()),
        e.link.on('workspaces', (_) {
          of.listed = true;
          _follow();
        }),
        e.link.on('term_owner', (x) {
          final by = x['by'];
          by is String ? of.owner['${x['id']}'] = by : of.owner.remove('${x['id']}');
          _follow();
        }),
        e.link.on('term_end', (x) {
          of.ended['${x['id']}'] = x['code'] as int? ?? 0;
          _follow();
        }),
        // Whoever holds one now, and which have ended, is said again after a
        // new connection.
        e.link.on('close', (_) {
          of.owner.clear();
          of.ended.clear();
        }),
        () {
          _of.remove(e.node);
          _follow();
        },
      ];
    });
    onClose(stop);
    onClose(() {
      for (final s in _screens.values) {
        s.close();
      }
    });
  }

  /// How long one stays after it was last seen: going to another tab and back
  /// keeps the place one had scrolled to.
  static const linger = Duration(seconds: 60);

  final Engines _engines;
  final _of = <String, _Terminals>{};
  final _screens = <String, _Screen>{};

  void _follow() {
    if (isClosed || _of.values.every((of) => !of.listed)) return;
    final now = [for (final of in _of.values) ...of.all];
    for (final id in [..._screens.keys]) {
      if (now.every((t) => t.id != id)) _screens.remove(id)!.close();
    }
    if (!_same(now, state)) emit(now);
  }

  static bool _same(List<Term> a, List<Term> b) {
    if (a.length != b.length) return false;
    for (final (i, x) in a.indexed) {
      final y = b[i];
      if (x.id != y.id || x.name != y.name || x.place != y.place) return false;
      if (x.running != y.running || x.agent != y.agent || x.usedOn != y.usedOn || x.exit != y.exit) {
        return false;
      }
    }
    return true;
  }

  // As many lines as a screen can have: with fewer it fails when it gets smaller.
  static final _empty = Terminal(maxLines: 1000);

  Engine _on(String id) => _engines.term(id).$1;

  void _send(String id, Json what) {
    final (on, there) = _engines.term(id);
    on.link.send({...what, 'id': there});
  }

  /// It is gone from the list with its engine.
  @override
  void forget(String node) {}

  /// An empty one until it is shown.
  @override
  Terminal? screen(String id) => _screens[id]?.pd.terminal ?? (find(id) == null ? null : _empty);

  @override
  void Function() show(String id) {
    final s = _screens[id] ??= _Screen(
      PdTerminal(link: termLinkOf(_on(id).link), id: _engines.term(id).$2, maxLines: 10000),
      () {
        // A new screen after each connection: the panes take it.
        if (!isClosed) emit([...state]);
      },
    );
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
    final on = _engines.of(place.node), ws = await on.workspace(place);
    final got = await on.call<Json>('term_open', {'ws': ws, 'cwd': on.pathOf(place), 'agent': agent});
    final id = on.termId('${got['id']}');
    for (var i = 0; i < 100 && find(id) == null; i++) {
      await Future<void>.delayed(const Duration(milliseconds: 50));
    }
    if (find(id) == null) throw const Refused('The terminal did not open');
    return id;
  }

  @override
  void rename(String id, String name) => _send(id, {'op': 'rename', 'name': name});

  @override
  void interrupt(String id) => _send(id, const {'op': 'interrupt'});

  @override
  void run(String id, String command) => _send(id, {'op': 'input', 'data': base64Encode(utf8.encode('$command\r'))});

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
    if (find(id) != null) _send(id, const {'op': 'close'});
  }
}

/// The terminals of one computer.
class _Terminals {
  _Terminals(this._engine);

  final Engine _engine;
  final owner = <String, String>{};
  final ended = <String, int>{};
  bool listed = false;

  List<Term> get all {
    if (!listed) return const [];
    final status = _engine.link.status, roots = {for (final w in status.workspaces) w.ws: _engine.placeOf(w.root)};
    return [
      for (final r in status.sessions)
        if (r['kind'] != 'claude-ui' && roots[r['ws']] != null) _term(r, roots[r['ws']]!),
    ];
  }

  Term _term(Json r, Place place) {
    final id = '${r['id']}', agent = r['agent'] == true;
    return Term(
      id: _engine.termId(id),
      // The engine's own word for it is the shell it runs in.
      name: '${r['custom'] ?? r['title'] ?? (agent ? 'claude' : r['label'])}',
      place: place,
      running: r['status'] == 'working' || r['status'] == 'blocked',
      agent: agent,
      usedOn: owner[id],
      exit: ended[id],
    );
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
