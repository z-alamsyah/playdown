// The sessions of the engine: its rows, with what `session_detail` adds.

import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:playdown_mobile/data/link/link.dart';
import 'package:playdown_mobile/data/sync/models.dart' show Json;

import '../data/models.dart';
import '../data/sample/data.dart' show thisNode;
import '../state/sources.dart';
import 'local.dart';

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

class LiveSessions extends ChangeNotifier implements SessionSource {
  LiveSessions(this._engine) {
    _offs = [
      _engine.link.on('sessions', (_) => _follow()),
      _engine.link.on('workspaces', (_) {
        _listed = true;
        _follow();
      }),
    ];
    _minute = Timer.periodic(const Duration(minutes: 1), (_) => _follow());
  }

  final LocalEngine _engine;
  late final List<void Function()> _offs;
  late final Timer _minute;
  final _details = <String, Json>{};
  final _detailOf = <String, String>{};
  bool _listed = false;
  String _was = '';
  PdLink get _link => _engine.link;

  @override
  List<Session> sessions = const [];
  @override
  bool get known => _listed;
  @override
  PdLink linkOf(String node) => _link;
  @override
  Session? find(SessionRef ref) => sessions.where((s) => s.ref == ref).firstOrNull;

  void _follow() {
    if (!_listed) return;
    final roots = {for (final w in _link.status.workspaces) w.ws: _engine.placeOf(w.root)};
    final rows = [
      for (final r in _link.status.sessions)
        if (roots[r['ws']] case final place?)
          // A terminal is a session when an agent runs in it.
          if (r['kind'] == 'claude-ui' || r['agent'] == true) (r, place),
    ];
    for (final (r, _) in rows) {
      _look(r);
    }
    final all = [for (final (r, place) in rows) (r['since'] as int? ?? 0, _session(r, place))]
      ..sort((a, b) => b.$1.compareTo(a.$1));
    // The engine says it more often than there is something new to see.
    final now = [
      for (final (_, s) in all)
        [
          s.ref.id, s.name, s.place, s.state.name, s.age, s.now, //
          s.ask?.req, s.model, s.mode, s.contextLeft, s.tokens, s.cost,
        ].join('\u0001'),
    ].join('\u0002');
    if (now == _was && sessions.length == all.length) return;
    _was = now;
    sessions = [for (final (_, s) in all) s];
    notifyListeners();
  }

  Session _session(Json r, Place place) {
    final id = '${r['id']}', chat = r['kind'] == 'claude-ui', claude = _details[id]?['claude'];
    final pv = r['pv'], c = claude is Map ? claude : const <String, Object?>{};
    final state = switch (r['status']) {
      'working' => SessionState.work,
      'blocked' => SessionState.ask,
      'done' => SessionState.done,
      _ => SessionState.idle,
    };
    final size = c['context_size'] as num? ?? 0, used = c['context_used'] as num? ?? 0;
    return Session(
      ref: SessionRef(thisNode, id),
      name: '${r['custom'] ?? r['title'] ?? r['label']}',
      place: place,
      state: state,
      age: ageOf(r['since'] as int? ?? 0),
      kind: chat ? SessionKind.chat : SessionKind.terminal,
      terminal: chat ? null : id,
      ask: state != SessionState.ask || pv is! Map ? null : _ask(pv),
      model: '${c['model'] ?? ''}',
      effort: '',
      mode: '${c['mode'] ?? 'default'}',
      contextLeft: size == 0 ? 100 : (100 - used / size * 100).round().clamp(0, 100),
      tokens: used.toInt(),
      cost: (c['cost_usd'] as num? ?? 0).toDouble(),
    );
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
    if (_detailOf[id] == now || r['kind'] != 'claude-ui') return;
    _detailOf[id] = now;
    unawaited(_detail(id));
  }

  Future<void> _detail(String id) async {
    try {
      _details[id] = await _engine.call<Json>('session_detail', {'id': id});
      _follow();
    } on Refused {
      // It ended meanwhile, or the engine has no details.
    }
  }

  @override
  SessionUse useOf(SessionRef ref) {
    final now = _details[ref.id]?['now'], top = _details[ref.id]?['top'];
    if (now is! Map) return const SessionUse();
    String words(Object? cpu, Object? mem) => '${((cpu as num) * 100).round()}% · ${bytesOf(mem as num)}';
    final tools = now['tool_mem'] as num? ?? 0;
    return SessionUse(
      parts: [
        ('claude', words(now['cpu'], now['mem'])),
        if (tools > 0) ('Its tools', words(now['tool_cpu'] ?? 0, tools)),
      ],
      top: [
        for (final p in top is List ? top : const [])
          if (p is Map && p['cpu'] is num) ('${p['name']}', ((p['cpu'] as num) * 100).round()),
      ],
    );
  }

  // ---- what a person does ----

  @override
  void answer(SessionRef ref, {required bool allow}) {
    final req = find(ref)?.ask?.req;
    if (req != null) _link.send({'op': allow ? 'ui_allow' : 'ui_deny', 'id': ref.id, 'req': req});
  }

  int _cid = 0;

  @override
  bool send(SessionRef ref, String text) =>
      find(ref)?.state != SessionState.ask &&
      _link.send({
        'op': 'ui_send',
        'id': ref.id,
        'text': text,
        'cid': 'd${DateTime.now().millisecondsSinceEpoch}-${_cid++}',
      });

  @override
  void stop(SessionRef ref) =>
      _link.send({'op': find(ref)?.kind == SessionKind.terminal ? 'interrupt' : 'ui_interrupt', 'id': ref.id});

  @override
  void rename(SessionRef ref, String name) => _link.send({'op': 'rename', 'id': ref.id, 'name': name});

  /// One in a terminal ends with its terminal.
  @override
  void end(SessionRef ref) {
    if (find(ref)?.kind == SessionKind.chat) _link.send({'op': 'close', 'id': ref.id});
  }

  // ---- what makes a session ----

  Future<void> _turn = Future.value();

  @override
  Future<SessionRef> start({
    required Place place,
    String? name,
    String prompt = '',
    String mode = 'default',
    SessionKind kind = SessionKind.chat,
    String? terminal,
  }) async {
    if (terminal != null) return _there(terminal);
    final ref = await _open(place, {'title': ?name});
    if (mode != 'default') _link.send({'op': 'ui_mode', 'id': ref.id, 'mode': mode});
    if (prompt.isNotEmpty) send(ref, prompt);
    return ref;
  }

  @override
  Future<SessionRef> resume(HistoryEntry entry, {bool fork = false}) async {
    if (fork) return _made(_engine.call('session_fork', {'id': entry.id}));
    final open = entry.open;
    if (open != null && find(SessionRef(thisNode, open)) != null) return SessionRef(thisNode, open);
    return _open(entry.place, {'resume': entry.id});
  }

  @override
  Future<SessionRef> fork(SessionRef ref, {required int ix, required String key, required List<Json> before}) =>
      _made(_engine.call('session_fork', {'id': ref.id, 'k': key}));

  @override
  Future<SessionRef> asChat(String terminal, Place place) => _made(_engine.call('term_claude_take', {'id': terminal}));

  @override
  Future<String?> asTerminal(SessionRef ref) async =>
      (await _made(_engine.call('chat_as_terminal', {'id': ref.id}))).id;

  Future<SessionRef> _made(Future<Json> answer) async => _there('${(await answer)['id']}');

  /// [id], once it is in the list.
  Future<SessionRef> _there(String id) async {
    final ref = SessionRef(thisNode, id);
    await _until(() => find(ref) != null, 'The session did not appear');
    return ref;
  }

  /// `ui_open` does not say the id: it is the new chat of that workspace. So
  /// one after the other.
  Future<SessionRef> _open(Place place, Json how) {
    final mine = _turn.then((_) async {
      final ws = await _engine.workspace(place);
      Iterable<String> chats() => [
        for (final r in _link.status.sessions)
          if (r['ws'] == ws && r['kind'] == 'claude-ui') '${r['id']}',
      ];
      final before = chats().toSet();
      var why = 'The agent did not start';
      final off = _link.on('error', (e) => why = '${e['msg'] ?? why}');
      try {
        if (!_link.send({'op': 'ui_open', 'ws': ws, ...how})) throw const Refused('Not connected to the engine');
        await _until(() => chats().any((id) => !before.contains(id)), why, words: () => why);
      } finally {
        off();
      }
      return _there(chats().firstWhere((id) => !before.contains(id)));
    });
    _turn = mine.then((_) {}, onError: (_) {});
    return mine;
  }

  Future<void> _until(bool Function() so, String why, {String Function()? words}) async {
    if (so()) return;
    final done = Completer<void>();
    void look() => so() && !done.isCompleted ? done.complete() : null;
    final offs = [_link.on('sessions', (_) => look()), _link.on('workspaces', (_) => look())];
    try {
      await done.future.timeout(const Duration(seconds: 10));
    } on TimeoutException {
      throw Refused(words?.call() ?? why);
    } finally {
      for (final off in offs) {
        off();
      }
    }
  }

  @override
  void dispose() {
    _minute.cancel();
    for (final off in _offs) {
      off();
    }
    super.dispose();
  }
}
