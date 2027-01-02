// The sessions of the engine: its rows, with what `session_detail` adds.

import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:playdown_mobile/data/link/link.dart';
import 'package:playdown_mobile/data/sync/models.dart' show Json, PendingSend;

import '../data/models.dart';
import '../state/sources.dart';
import 'group.dart';
import 'lists.dart' show lineOf, titleOf;
import 'local.dart';
import 'names.dart';
import 'waiting.dart';

/// '2 m', '1 h', 'now'
String ageOf(int since, [DateTime? now]) {
  final d = (now ?? DateTime.now()).difference(DateTime.fromMillisecondsSinceEpoch(since));
  return switch (d) {
    _ when d.inMinutes < 1 => 'now',
    _ when d.inHours < 1 => '${d.inMinutes} m',
    _ when d.inDays < 1 => '${d.inHours} h',
    _ => '${d.inDays} d',
  };
}

/// '310 MB', '1.2 GB'
String bytesOf(num bytes) =>
    bytes >= 1 << 30 ? '${(bytes / (1 << 30)).toStringAsFixed(1)} GB' : '${(bytes / (1 << 20)).round()} MB';

/// The sessions of one computer.
class _Sessions {
  _Sessions(this._engine, this._names, this._changed);

  final Engine _engine;
  final SessionNames _names;
  final void Function() _changed;
  late final waiting = Waiting(_engine);
  final _details = <String, Json>{};

  /// Whole every time, and all of it again after each connection.
  final _info = <String, Json>{};
  final _detailOf = <String, String>{};
  final _trends = <String, List<double>>{};
  bool listed = false;

  /// Each with the time it is sorted by.
  List<(int, Session)> all = const [];

  List<void Function()> follow() => [
    _engine.link.on('sessions', (_) => update()),
    _engine.link.on('workspaces', (_) {
      listed = true;
      update();
    }),
    _engine.link.on('session_info', (e) {
      _info['${e['id']}'] = e;
      waiting.info('${e['id']}', e);
      update();
    }),
    _engine.link.on('ui_history', (e) {
      for (final s in e['sessions'] is List ? e['sessions'] as List : const []) {
        if (s is Map<String, dynamic> && s['rid'] is String) _titles['${s['rid']}'] = titleOf(s);
      }
      update();
    }),
    _engine.link.on('close', (_) {
      _info.clear();
      _titledAt.clear();
      waiting.forget();
    }),
  ];

  void update() {
    if (!listed) return;
    final status = _engine.link.status, roots = {for (final w in status.workspaces) w.ws: _engine.placeOf(w.root)};
    final rows = [
      for (final r in status.sessions)
        if (roots[r['ws']] case final place?)
          // A terminal is a session when an agent runs in it.
          if (r['kind'] == 'claude-ui' || r['agent'] == true) (r, place),
    ];
    for (final (r, _) in rows) {
      _look(r);
      _name(r);
    }
    _askTitles(rows);
    all = [for (final (r, place) in rows) (r['since'] as int? ?? 0, _session(r, place))];
    _changed();
  }

  /// The title of the conversation that each chat goes on with. The engine's
  /// row has only what was said since it was opened: 'c', or nothing yet.
  final _titles = <String, String>{}, _titledAt = <String, String>{};

  void _askTitles(List<(Json, Place)> rows) {
    final of = <Place>{};
    for (final (r, place) in rows) {
      final id = '${r['id']}', now = '${r['title']}\u0001${r['custom']}';
      if (r['kind'] != 'claude-ui' || _titledAt[id] == now) continue;
      _titledAt[id] = now;
      of.add(place);
    }
    for (final p in of) {
      _engine.link.send({'op': 'ui_history', 'cwd': _engine.pathOf(p), 'limit': 200});
    }
  }

  Session _session(Json r, Place place) {
    final id = '${r['id']}', chat = r['kind'] == 'claude-ui', claude = _details[id]?['claude'];
    final pv = r['pv'], c = claude is Map ? claude : const <String, Object?>{};
    final info = _info[id] ?? const <String, Object?>{}, step = info['now'], left = info['context_left'];
    final state = switch (r['status']) {
      _ when info['failed'] == true => SessionState.err,
      'working' => SessionState.work,
      'blocked' => SessionState.ask,
      'done' => SessionState.done,
      _ => SessionState.idle,
    };
    final size = c['context_size'] as num? ?? 0, used = c['context_used'] as num?, cost = c['cost_usd'] as num?;
    return Session(
      ref: SessionRef(_engine.node, id),
      // The engine's own word for one in a terminal is the shell it runs in.
      name: '${r['custom'] ?? _titles[id] ?? r['title'] ?? (chat ? r['label'] : 'claude')}',
      place: place,
      state: state,
      age: ageOf(r['since'] as int? ?? 0),
      kind: chat ? SessionKind.chat : SessionKind.terminal,
      terminal: chat ? null : _engine.termId(id),
      ask: state != SessionState.ask || pv is! Map ? null : _ask(pv),
      now: step is! Map ? '' : '${step['v'] ?? step['n'] ?? ''} ${step['d'] ?? ''}'.trim().split('\n').first,
      model: '${info['model'] ?? c['model'] ?? ''}',
      effort: '',
      mode: '${c['mode'] ?? 'default'}',
      contextLeft: left is num
          ? (left * 100).round().clamp(0, 100)
          : size == 0 || used == null
          ? (chat ? 100 : null)
          : (100 - used / size * 100).round().clamp(0, 100),
      tokens: used?.toInt() ?? (chat ? 0 : null),
      cost: cost?.toDouble() ?? (chat ? 0 : null),
      conversation: '${c['session_id'] ?? ''}',
    );
  }

  /// Gives a name that was kept here to the engine, unless it has a newer one.
  void _name(Json r) {
    final id = '${r['id']}', claude = _details[id]?['claude'];
    final conversation = claude is Map ? '${claude['session_id'] ?? ''}' : '', name = _names[conversation];
    // One that lets us only look takes no names.
    if (name == null || _engine.link.viewOnly) return;
    _names.forget(conversation);
    if (r['custom'] == null) _engine.link.send({'op': 'rename', 'id': id, 'name': name});
  }

  static Ask _ask(Map<dynamic, dynamic> pv) {
    final (what, detail) = switch (pv) {
      {'q': [{'q': final Object q}, ...]} => ('Asks', q),
      {'plan': Object()} => ('Plan', 'A plan to accept'),
      _ => ('${pv['v'] ?? pv['n'] ?? ''}', pv['cmd'] ?? pv['d'] ?? ''),
    };
    return Ask(req: '${pv['r']}', what: what, detail: '$detail'.split('\n').first);
  }

  /// Model and context are not in the row: asked for when it changed.
  void _look(Json r) {
    final id = '${r['id']}', now = '${r['status']} ${r['since']}';
    if (_detailOf[id] == now) return;
    _detailOf[id] = now;
    unawaited(_detail(id));
  }

  Future<void> _detail(String id) async {
    try {
      _details[id] = await _engine.call<Json>('session_detail', {'id': id});
      update();
    } on Refused {
      // It ended meanwhile, or the engine has no details.
    }
  }

  /// What an agent in a terminal used is told by its status line, at a moment of
  /// its own.
  void lookAgain() {
    for (final (_, s) in all) {
      if (s.kind == SessionKind.terminal && _engine.up) unawaited(_detail(s.ref.id));
    }
  }

  /// All that is known of what one uses, for whoever looks at it closely.
  Future<void> measure(String id) async {
    if (!_engine.up) return;
    await _detail(id);
    try {
      final got = await _engine.call<Json>('usage_history', {'id': id, 'range': '1h'});
      final cores = got['cores'] as num;
      _trends[id] = [for (final v in lineOf(got, 3600, 60).$1) v < 0 ? v : v * cores];
      _changed();
    } on Refused {
      // It ended meanwhile, or the engine has no meters.
    }
  }

  SessionUse useOf(String id) {
    final now = _details[id]?['now'], top = _details[id]?['top'];
    if (now is! Map) return const SessionUse();
    String words(Object? cpu, Object? mem) => '${((cpu as num) * 100).round()}% · ${bytesOf(mem as num)}';
    final tools = now['tool_mem'] as num? ?? 0;
    return SessionUse(
      parts: [
        // The engine ends one with nothing to do; the next message starts it.
        ('claude', now['mem'] == 0 ? 'Resting' : words(now['cpu'], now['mem'])),
        if (tools > 0) ('Its tools', words(now['tool_cpu'] ?? 0, tools)),
      ],
      top: [
        for (final p in top is List ? top : const [])
          if (p is Map && p['cpu'] is num) ('${p['name']}', ((p['cpu'] as num) * 100).round()),
      ],
      trend: _trends[id] ?? const [],
    );
  }
}

class LiveSessions extends ChangeNotifier implements SessionSource {
  LiveSessions(this._engines, this._names) {
    _off = _engines.each((e) {
      final of = _of[e.node] = _Sessions(e, _names, _update);
      return [
        ...of.follow(),
        () {
          _of.remove(e.node);
          _update();
        },
      ];
    });
    _minute = Timer.periodic(const Duration(minutes: 1), (_) {
      for (final of in _of.values) {
        of.update();
        of.lookAgain();
      }
    });
  }

  final Engines _engines;
  final SessionNames _names;
  final _of = <String, _Sessions>{};
  late final void Function() _off;
  late final Timer _minute;
  String? _was;
  bool _closed = false;

  @override
  List<Session> sessions = const [];
  @override
  bool knows(String node) => _of[node]?.listed ?? false;
  @override
  PdLink linkOf(String node) => _engines.of(node).link;
  @override
  Session? find(SessionRef ref) => sessions.where((s) => s.ref == ref).firstOrNull;
  @override
  SessionUse useOf(SessionRef ref) => _of[ref.node]?.useOf(ref.id) ?? const SessionUse();

  final _watched = <SessionRef>[];

  @override
  void Function() watchUse(SessionRef ref) {
    void ask() => unawaited(_of[ref.node]?.measure(ref.id));
    _watched.add(ref);
    ask();
    final often = Timer.periodic(const Duration(seconds: 10), (_) => ask());
    return () {
      often.cancel();
      _watched.remove(ref);
    };
  }

  /// It is gone from the list with its engine.
  @override
  void forget(String node) {}

  void _update() {
    if (_closed) return;
    final all = [for (final of in _of.values) ...of.all]..sort((a, b) => b.$1.compareTo(a.$1));
    // The engine says it more often than there is something new to see.
    final now = [
      // The first list is news too when it is empty.
      for (final MapEntry(:key, :value) in _of.entries)
        if (value.listed) key,
      for (final (_, s) in all)
        [
          s.ref, s.name, s.place, s.state.name, s.age, s.now, //
          s.conversation, s.ask?.req, s.model, s.mode, s.contextLeft, s.tokens, s.cost,
        ].join('\u0001'),
      for (final ref in _watched)
        if (useOf(ref) case final use) [use.parts, use.top, use.trend].join('\u0001'),
    ].join('\u0002');
    if (now == _was && sessions.length == all.length) return;
    _was = now;
    sessions = [for (final (_, s) in all) s];
    notifyListeners();
  }

  // ---- what a person does ----

  @override
  void answer(SessionRef ref, {required bool allow}) {
    final req = find(ref)?.ask?.req;
    if (req != null) linkOf(ref.node).send({'op': allow ? 'ui_allow' : 'ui_deny', 'id': ref.id, 'req': req});
  }

  int _cid = 0;

  @override
  bool send(SessionRef ref, String text) =>
      find(ref)?.state != SessionState.ask &&
      linkOf(ref.node).send({
        'op': 'ui_send',
        'id': ref.id,
        'text': text,
        'cid': 'd${DateTime.now().millisecondsSinceEpoch}-${_cid++}',
      });

  @override
  void waits(SessionRef ref, List<PendingSend>? sends) => _of[ref.node]?.waiting.sends(ref.id, sends);

  @override
  void stop(SessionRef ref) =>
      linkOf(ref.node)
          .send({'op': find(ref)?.kind == SessionKind.terminal ? 'interrupt' : 'ui_interrupt', 'id': ref.id});

  @override
  void rename(SessionRef ref, String name) => linkOf(ref.node).send({'op': 'rename', 'id': ref.id, 'name': name});

  /// One in a terminal ends with its terminal.
  @override
  void end(SessionRef ref) {
    if (find(ref)?.kind == SessionKind.chat) linkOf(ref.node).send({'op': 'close', 'id': ref.id});
  }

  // ---- what makes a session ----

  @override
  Future<SessionRef> start({
    required Place place,
    String? name,
    String prompt = '',
    SessionKind kind = SessionKind.chat,
    String? terminal,
  }) async {
    if (terminal != null) {
      final (engine, id) = _engines.term(terminal);
      return _there(engine, id);
    }
    final ref = await _open(place, {'title': ?name});
    if (prompt.isNotEmpty) send(ref, prompt);
    return ref;
  }

  @override
  Future<SessionRef> resume(HistoryEntry entry, {bool fork = false}) async {
    final engine = _engines.of(entry.place.node), open = entry.open;
    if (fork) return _made(engine, engine.call('session_fork', {'id': entry.id}));
    if (open != null && find(SessionRef(engine.node, open)) != null) return SessionRef(engine.node, open);
    return _open(entry.place, {'resume': entry.id});
  }

  @override
  Future<SessionRef> fork(SessionRef ref, {required int ix, required String key, required List<Json> before}) =>
      _made(_engines.of(ref.node), _engines.of(ref.node).call('session_fork', {'id': ref.id, 'k': key}));

  @override
  Future<TextPiece> whole(SessionRef ref, int ix, List<int> path, String part, {int from = 0}) async {
    final args = {'id': ref.id, 'ix': ix, 'path': path, 'part': part, 'from': from};
    final got = await _engines.of(ref.node).call<Json>('ui_row', args);
    return (
      text: '${got['text']}',
      next: got['next'] as int?,
      total: got['total'] as int,
      partial: got['partial'] == true,
    );
  }

  @override
  Future<int> rowsIn(SessionRef ref, int ix, List<int> path) async {
    // From behind the last one on: only the number is wanted.
    final args = {'id': ref.id, 'ix': ix, 'path': path, 'from': 1 << 30};
    return (await _engines.of(ref.node).call<Json>('ui_kids', args))['total'] as int;
  }

  @override
  Future<SessionRef> asChat(String terminal, Place place) {
    final (engine, id) = _engines.term(terminal);
    return _made(engine, engine.call('term_claude_take', {'id': id}));
  }

  @override
  Future<String?> asTerminal(SessionRef ref) async {
    final engine = _engines.of(ref.node);
    return engine.termId((await _made(engine, engine.call('chat_as_terminal', {'id': ref.id}))).id);
  }

  Future<SessionRef> _made(Engine on, Future<Json> answer) async => _there(on, '${(await answer)['id']}');

  /// [id], once it is in the list.
  Future<SessionRef> _there(Engine on, String id) async {
    final ref = SessionRef(on.node, id);
    await _until(on.link, () => find(ref) != null, 'The session did not appear');
    return ref;
  }

  Future<SessionRef> _open(Place place, Json how) async {
    final on = _engines.of(place.node);
    return _made(on, on.call('chat_open', {'ws': await on.workspace(place), 'cwd': on.pathOf(place), ...how}));
  }

  Future<void> _until(PdLink link, bool Function() so, String why) async {
    if (so()) return;
    final done = Completer<void>();
    void look() => so() && !done.isCompleted ? done.complete() : null;
    final offs = [link.on('sessions', (_) => look()), link.on('workspaces', (_) => look())];
    try {
      await done.future.timeout(const Duration(seconds: 10));
    } on TimeoutException {
      throw Refused(why);
    } finally {
      for (final off in offs) {
        off();
      }
    }
  }

  @override
  void dispose() {
    _minute.cancel();
    _closed = true;
    _off();
    super.dispose();
  }
}
