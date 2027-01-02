// The engines of all computers that can be opened from here: this one, and on
// a Master its Members (contract, K6.5 and K6.6: "nodes" and "group").

import 'dart:async';

import 'package:playdown_mobile/data/link/link.dart';
import 'package:playdown_mobile/data/sync/models.dart' show Json;

import '../data/caps.dart';
import '../data/sample/data.dart' show thisNode;
import '../state/sources.dart' show Refused;
import 'local.dart';

/// What the engines can do, by their own words.
class LiveCaps extends Caps {
  LiveCaps(this._engines, String imports) : super(imports: imports) {
    onClose(_engines.each((e) => [e.link.on('hello', (_) => isClosed ? null : emit(state + 1))]));
  }

  final Engines _engines;

  @override
  bool has(Cap cap, [String? node]) => _engines.of(cap.ofThisMac ? thisNode : node ?? thisNode).can(cap);
}

class Engines {
  Engines(this.local) {
    _all[thisNode] = local;
    local.link
      ..on('hello', (_) => unawaited(_ask()))
      ..on('nodes', (e) => _listed(e['nodes'] is List ? e['nodes'] as List : const []))
      ..on('group', _tell);
  }

  final LocalEngine local;
  final _all = <String, Engine>{};
  final _follows = <List<void Function()> Function(Engine e)>[];
  final _offs = <(Object, String), List<void Function()>>{};

  /// Nobody: every command to it is refused.
  final _nobody = Engine('', PdLink());

  Iterable<Engine> get all => _all.values;

  /// The engine of [node]; one that refuses everything when it is not there.
  Engine of(String node) => _all[node] ?? _nobody;

  /// The engine that has the terminal [id], and its id there.
  (Engine, String) term(String id) {
    final cut = id.indexOf('/');
    return cut < 0 ? (local, id) : (of(id.substring(0, cut)), id.substring(cut + 1));
  }

  /// Calls [follow] for each computer, also those that come later. It returns
  /// what is to be done when one goes, or when what this returns is called.
  void Function() each(List<void Function()> Function(Engine e) follow) {
    _follows.add(follow);
    for (final e in all) {
      _offs[(follow, e.node)] = follow(e);
    }
    return () {
      _follows.remove(follow);
      for (final key in _offs.keys.where((k) => k.$1 == follow).toList()) {
        _end(key);
      }
    };
  }

  void _end((Object, String) key) {
    for (final off in _offs.remove(key) ?? const <void Function()>[]) {
      off();
    }
  }

  // ---- the group ----

  final _hears = <void Function(Json e)>[];

  /// Calls [f] with `{state}`, `{request}`, `{request_end}` and `{join}`: how
  /// it is after each connection, then every change.
  void Function() onGroup(void Function(Json e) f) {
    _hears.add(f);
    return () => _hears.remove(f);
  }

  void _tell(Json e) {
    for (final f in [..._hears]) {
      f(e);
    }
  }

  Future<void> _ask() async {
    if (local.has('nodes')) local.tell('nodes_watch', {'on': true});
    try {
      final state = await local.call<Json>('group_state');
      _tell({'state': state});
      if (state['request'] is Map) _tell({'request': state['request']});
    } on Refused {
      _tell({'state': const <String, Object?>{}});
    }
  }

  // ---- who can be opened ----

  void _listed(List<Object?> nodes) {
    final there = <String>{thisNode};
    for (final n in nodes) {
      if (n is! Map<String, dynamic> || n['self'] == true) continue;
      final id = '${n['node']}';
      there.add(id);
      if (n['status'] == 'online') {
        local.nodes.reached(id, {
          'ev': 'hello',
          'proto': local.link.proto,
          'home': n['home'],
          'view_only': n['view_only'] == true,
          'playdown': true,
          'engine': {'caps': n['caps']},
        });
      } else {
        local.nodes.lost(id);
      }
      final was = _all[id];
      if (was != null) {
        if (n['status'] == 'online') was.link.retryNow();
        continue;
      }
      final e = _all[id] = Engine(id, PdLink(id: id, opener: local.nodes.to(id)));
      // As for this computer: before its chats ask for anything.
      e.link.on('open', (_) => e.tell('client_limits', {'size': 'long'}));
      for (final f in [..._follows]) {
        _offs[(f, id)] = f(e);
      }
      e.link.connect(const LinkTarget(host: 'localhost', port: 1, token: ''));
    }
    for (final id in _all.keys.where((id) => !there.contains(id)).toList()) {
      final e = _all.remove(id)!;
      local.nodes.lost(id);
      for (final f in [..._follows]) {
        _end((f, id));
      }
      e.link.dispose();
    }
  }

  void dispose() {
    for (final e in all) {
      e.link.dispose();
    }
    _nobody.link.dispose();
  }
}
