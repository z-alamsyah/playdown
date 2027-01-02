// Stands in for the engine: it holds the sample sessions and their chats, and
// speaks the phone app's chat protocol (data/sync), so the phone's own chat
// widget works on it unchanged. The real engine will take its place behind the
// same SessionsCubit and the same ChatLink.
//
// It is the truth for sessions: an answer given on a session row and one given
// in the chat both end up here, and both views follow.
//
// Try it: a message with one of these words gets more than a plain answer:
//   choose       a question           permission   asks to run a command
//   plan         a plan to accept     workflow     agents in phases
//   agents       background agents    error        the request fails

import 'dart:async';
import 'dart:convert';
import 'dart:math';

import 'package:flutter/foundation.dart' show ChangeNotifier;
import 'package:playdown_mobile/data/sync/chat_sync.dart' show ChatLink, fnv1a36;
import 'package:playdown_mobile/data/sync/models.dart' show PendingSend;

import '../../state/sources.dart';
import '../models.dart';
import 'chats.dart';
import 'data.dart';

class SampleEngine extends ChangeNotifier implements SessionSource {
  SampleEngine({bool group = false}) : sessions = sampleOf(sampleSessions, (s) => s.ref.node, group: group) {
    for (final s in sessions) {
      if (s.kind == SessionKind.terminal) continue;
      _chats[s.ref] = _Chat(sampleTurns[s.ref] ?? const [], samplePending[s.ref]);
    }
  }

  /// How long the agent takes for an answer.
  static const thinking = Duration(milliseconds: 2400);

  @override
  List<Session> sessions;

  @override
  bool knows(String node) => true;

  @override
  void forget(String node) {
    for (final s in [...sessions]) {
      if (s.ref.node == node) end(s.ref);
    }
  }

  final Map<SessionRef, _Chat> _chats = {};
  final Map<String, SampleLink> _links = {};
  final Map<SessionRef, Timer> _timers = {};
  int _next = 1;

  @override
  SampleLink linkOf(String node) => _links[node] ??= SampleLink((op) => _receive(node, op));

  @override
  Session? find(SessionRef ref) => sessions.where((s) => s.ref == ref).firstOrNull;

  // ---- what a person does ----

  @override
  void answer(SessionRef ref, {required bool allow, String message = ''}) {
    final s = find(ref), chat = _chats[ref];
    if (s == null || chat == null || chat.pending == null) return;
    final cmd = '${chat.pending!['cmd'] ?? ''}';
    final question = chat.pending!['n'] != 'Bash' && chat.pending!['n'] != 'Edit';
    chat.pending = null;
    if (!allow) {
      _append(ref, [text('I did not run it. Tell me what to do instead.')]);
      return _change(ref, (s) => s.copyWith(state: SessionState.done, now: 'Waiting for you', age: 'now', ask: null));
    }
    _change(
      ref,
      (s) => s.copyWith(state: SessionState.work, now: question ? 'Working' : 'Running', age: 'now', ask: null),
    );
    if (question) return _after(ref, () => _finish(ref, [text('Then I will do it that way.')], 'Finished'));
    final done = sampleAllowed(ref, cmd);
    _after(ref, () => _finish(ref, [done.row, text(done.text)], done.now));
  }

  @override
  bool send(SessionRef ref, String message, {String? cid}) {
    final s = find(ref), chat = _chats[ref];
    if (s == null || chat == null || chat.pending != null) return false;
    chat.closeTurn();
    chat.turns.add({...user(message), 'k': 'u${_next++}', 'cid': ?cid, 'ts': DateTime.now().millisecondsSinceEpoch});
    chat.turns.add({...reply(<Json>[], done: false), 'k': 'r${_next++}'});
    _change(ref, (s) => s.copyWith(state: SessionState.work, now: 'Working', age: 'now'));
    chat.more = const {};
    _after(ref, () => _reply(ref, chat, message.toLowerCase()));
    return true;
  }

  void _reply(SessionRef ref, _Chat chat, String message) {
    bool has(String word) => RegExp('\\b$word\\b').hasMatch(message);
    void ask(Json Function(String req) what, String verb, String detail) {
      final req = 'q${_next++}';
      chat.pending = what(req);
      _change(
        ref,
        (s) => s.copyWith(
          state: SessionState.ask,
          now: '',
          age: 'now',
          ask: Ask(req: req, what: verb, detail: detail),
        ),
      );
    }

    if (has('choose')) return ask(sampleQuestion, 'Asks', 'How should the table load more rows?');
    if (has('plan')) return ask(samplePlanCard, 'Plan', 'Loading and error rows');
    if (has('permission')) return ask(samplePermission, 'Run', 'pnpm build');
    if (has('workflow')) {
      chat.more = {
        'wfs': [sampleRunningWorkflow],
      };
      // Goes on until it is stopped.
      _append(ref, sampleWorkflow);
      return _change(ref, (s) => s.copyWith(now: 'Checking, 2 agents'));
    }
    if (has('agents')) {
      chat.more = {'bg': sampleBackground};
      return _finish(ref, sampleAgents, '2 agents in the background');
    }
    if (has('error')) {
      chat.more = {'err': 'The request timed out. Send your message again.'};
      _append(ref, [
        {'t': 'note', 'l': 'error', 'x': 'API error: the request timed out.'},
      ]);
      chat.closeTurn();
      return _change(ref, (s) => s.copyWith(state: SessionState.err, now: 'The request timed out', age: 'now'));
    }
    _finish(ref, [text('This is a sample answer. No agent runs in this version.')], 'Finished');
  }

  /// The app that holds them is all there is.
  @override
  void waits(SessionRef ref, List<PendingSend>? sends) {}

  @override
  void stop(SessionRef ref) {
    if (!const {SessionState.work, SessionState.ask}.contains(find(ref)?.state)) return;
    _timers.remove(ref)?.cancel();
    // What it asked goes with the turn.
    _chats[ref]
      ?..pending = null
      ..stopRows();
    _finish(ref, [text('Stopped.')], 'Stopped');
  }

  @override
  void rename(SessionRef ref, String name) => _change(ref, (s) => s.copyWith(name: name));

  /// The session stops; what was said stays in the history.
  @override
  void end(SessionRef ref) {
    _timers.remove(ref)?.cancel();
    _chats.remove(ref);
    sessions = [
      for (final s in sessions)
        if (s.ref != ref) s,
    ];
    notifyListeners();
  }

  /// A new agent; with a [prompt] it starts working on it.
  SessionRef begin({
    required Place place,
    String? name,
    String prompt = '',
    String model = 'Opus 5.5',
    String effort = 'High',
    String mode = 'default',
    SessionKind kind = SessionKind.chat,
    String? terminal,
    List<Json> turns = const [],
  }) {
    final ref = SessionRef(place.node, 'new${_next++}');
    final title = name ?? (prompt.isEmpty ? 'New agent' : prompt.split('\n').first);
    if (kind == SessionKind.chat) _chats[ref] = _Chat(turns, null);
    sessions = [
      Session(
        ref: ref,
        name: title.length > 40 ? '${title.substring(0, 39)}…' : title,
        place: place,
        state: SessionState.idle,
        age: 'now',
        now: 'Ready',
        kind: kind,
        model: model,
        effort: effort,
        mode: mode,
        contextLeft: 100,
        terminal: terminal,
      ),
      ...sessions,
    ];
    notifyListeners();
    if (prompt.isNotEmpty) send(ref, prompt);
    return ref;
  }

  @override
  Future<SessionRef> start({
    required Place place,
    String? name,
    String prompt = '',
    SessionKind kind = SessionKind.chat,
    String? terminal,
  }) async => begin(place: place, name: name, prompt: prompt, kind: kind, terminal: terminal);

  @override
  Future<SessionRef> resume(HistoryEntry h, {bool fork = false}) async => begin(
    place: h.place,
    name: fork ? '${h.name} (fork)' : h.name,
    turns: [
      user(h.name),
      reply([text('This is where we stopped. What is next?')]),
    ],
  );

  @override
  Future<SessionRef> fork(SessionRef ref, {required int ix, required String key, required List<Json> before}) async {
    final s = find(ref)!;
    return begin(
      place: s.place,
      name: '${s.name} (fork)',
      model: s.model,
      effort: s.effort,
      mode: s.mode,
      turns: before,
    );
  }

  /// Texts that came cut, in full: '0 1.4 out'.
  final wholes = <String, String>{};

  @override
  Future<TextPiece> whole(SessionRef ref, int ix, List<int> path, String part, {int from = 0}) async {
    final all = wholes['$ix ${path.join('.')} $part'];
    if (all == null) throw const Refused('No such row');
    final end = min(from + 65536, all.length);
    return (text: all.substring(from, end), next: end < all.length ? end : null, total: all.length, partial: false);
  }

  @override
  Future<int> rowsIn(SessionRef ref, int ix, List<int> path) async => 140;

  @override
  Future<SessionRef> asChat(String terminal, Place place) async {
    final was = sessions.where((s) => s.terminal == terminal).firstOrNull;
    final ref = begin(place: place, name: was?.name ?? 'Agent from terminal');
    if (was != null) end(was.ref);
    return ref;
  }

  @override
  Future<String?> asTerminal(SessionRef ref) async => null;

  @override
  SessionUse useOf(SessionRef ref) {
    final s = find(ref);
    return s?.state == SessionState.work || s?.state == SessionState.ask
        ? const SessionUse(
            parts: [('claude', '6% · 310 MB'), ('Its tools', '12% · 180 MB')],
            top: [('node vitest', 9), ('claude', 6), ('tsserver', 2), ('rg', 1)],
            trend: [.02, .03, .1, .14, .08, .05, .2, .24, .18, .09, .12, .18],
          )
        : const SessionUse(parts: [('claude', '0% · 210 MB')]);
  }

  @override
  void Function() watchUse(SessionRef ref) => () {};

  void configure(SessionRef ref, {String? mode, String? model, String? effort}) =>
      _change(ref, (s) => s.copyWith(mode: mode, model: model, effort: effort));

  /// The computer comes or goes, as when it sleeps.
  void setOnline(String node, bool online) {
    linkOf(node)._setOnline(online);
    notifyListeners();
  }

  @override
  void dispose() {
    for (final t in _timers.values) {
      t.cancel();
    }
    super.dispose();
  }

  // ---- inside ----

  void _after(SessionRef ref, void Function() what) {
    _timers[ref]?.cancel();
    _timers[ref] = Timer(thinking, () {
      _timers.remove(ref);
      if (find(ref) != null) what();
    });
  }

  void _finish(SessionRef ref, List<Json> rows, String now) {
    _append(ref, rows);
    _chats[ref]?.closeTurn();
    _change(ref, (s) => s.copyWith(state: SessionState.done, now: now, age: 'now', ask: null));
  }

  void _append(SessionRef ref, List<Json> rows) {
    final chat = _chats[ref];
    if (chat == null) return;
    final last = chat.turns.last;
    chat.turns.last = {
      ...last,
      'rows': [...last['rows'] as List, ...rows],
    };
  }

  void _change(SessionRef ref, Session Function(Session) how) {
    sessions = [for (final s in sessions) s.ref == ref ? how(s) : s];
    _tell(ref);
    notifyListeners();
  }

  void _tell(SessionRef ref, {List<Object?> have = const []}) {
    final s = find(ref), chat = _chats[ref];
    if (s != null && chat != null) linkOf(ref.node)._deliver(chat.event(s, have));
  }

  void _receive(String node, Json op) {
    final id = op['id'];
    if (id is! String) return;
    final ref = SessionRef(node, id), s = find(ref);
    if (s == null || !_chats.containsKey(ref)) return;
    switch (op['op']) {
      case 'ui_attach':
        _tell(ref, have: op['have'] as List? ?? const []);
      case 'ui_send':
        if (!send(ref, '${op['text'] ?? ''}', cid: op['cid'] as String?)) {
          linkOf(node)._deliver({'ev': 'ui_ack', 'id': id, 'cid': op['cid'], 'ok': false, 'why': 'busy'});
        }
      case 'ui_allow':
        // A plan can be accepted together with a mode.
        if (op['mode'] is String) configure(ref, mode: '${op['mode']}');
        answer(ref, allow: true);
      case 'ui_deny':
        answer(ref, allow: false, message: '${op['message'] ?? ''}');
      case 'ui_interrupt':
        stop(ref);
      case 'ui_mode':
        configure(ref, mode: '${op['mode']}');
      case 'ui_model':
        configure(
          ref,
          model: [
            for (final m in sampleModels)
              if (m.$1 == op['model']) m.$2,
          ].firstOrNull,
        );
      case 'ui_effort':
        configure(
          ref,
          effort: [
            for (final e in sampleEfforts)
              if (e.$1 == op['level']) e.$2,
          ].firstOrNull,
        );
    }
  }
}

/// The connection to one computer, as the phone's chat sees it.
class SampleLink implements ChatLink {
  SampleLink(this._receive);

  final void Function(Json op) _receive;
  final Map<String, Set<void Function(Json)>> _on = {};

  @override
  bool online = true;
  @override
  bool offline = false;
  @override
  int get proto => 3;
  @override
  bool get viewOnly => false;

  @override
  bool send(Json obj) {
    if (!online) return false;
    // As on the wire: a copy, and the answer comes later, never inside the call.
    final op = jsonDecode(jsonEncode(obj)) as Json;
    scheduleMicrotask(() => _receive(op));
    return true;
  }

  @override
  void Function() on(String ev, void Function(Json ev) fn) {
    final all = _on[ev] ??= {};
    all.add(fn);
    return () => all.remove(fn);
  }

  void _setOnline(bool now) {
    if (online == now) return;
    online = now;
    offline = !now;
    _deliver({'ev': now ? 'open' : 'close'});
  }

  void _deliver(Json ev) {
    final fns = _on[ev['ev']];
    if (fns == null || fns.isEmpty) return;
    final e = jsonDecode(jsonEncode(ev)) as Json;
    for (final fn in List.of(fns)) {
      fn(e);
    }
  }
}

class _Chat {
  _Chat(List<Json> turns, this.pending)
    : turns = [
        for (final (i, t) in turns.indexed) {...t, 'k': 's$i'},
      ];

  final List<Json> turns;
  Json? pending;

  /// What else the phone is told about it: 'err', 'bg', 'wfs'.
  Json more = const {};

  /// Nothing runs any more: the rows say so too.
  void stopRows() {
    more = const {};
    if (turns.isEmpty) return;
    turns.last = {
      ...turns.last,
      'rows': [
        for (final Json r in (turns.last['rows'] as List).cast())
          if (r['s'] != 'run')
            r
          else
            {
              ...r,
              's': '',
              if (r['wf'] case final Json w)
                'wf': {
                  ...w,
                  'st': 'stopped',
                  'ms': w['el'],
                  'ag': [
                    for (final Json a in (w['ag'] as List).cast()) a['s'] == 'run' ? {...a, 's': '', 'ms': a['el']} : a,
                  ],
                },
            },
      ],
    };
  }

  void closeTurn() {
    if (turns.isNotEmpty) turns.last = {...turns.last, 'd': true};
  }

  /// Everything from the first turn the phone lacks (bridge.rs
  /// `ui_attach_reply`), at most the 50 newest.
  Json event(Session s, List<Object?> have) {
    final known = {
      for (final p in have)
        if (p is List && p.length == 2) p[0]: p[1],
    };
    final offset = max(0, turns.length - 50);
    final hashes = [for (final t in turns) fnv1a36(jsonEncode(t))];
    var from = offset;
    while (from < turns.length && known[from] == hashes[from]) {
      from++;
    }
    return {
      'ev': 'ui',
      'id': s.ref.id,
      'meta': _meta(s),
      'pending': [?pending],
      'cmds': sampleSlashCommands,
      'offset': offset,
      'from': from - offset,
      'n': turns.length,
      'win': [
        for (var i = offset; i < turns.length; i++) [i, hashes[i]],
      ],
      'turns': [
        for (var i = from; i < turns.length; i++) {...turns[i], 'ix': i, 'h': hashes[i]},
      ],
    };
  }

  Json _meta(Session s) {
    final busy = s.state == SessionState.work || s.state == SessionState.ask;
    final effort = [
      for (final e in sampleEfforts)
        if (e.$2 == s.effort) e.$1,
    ].firstOrNull;
    return {
      'st': busy ? 'busy' : 'idle',
      'busy': busy,
      'mode': s.mode,
      'modes': [
        for (final (id, label, hint) in sampleModes) [id, label, hint, id == 'bypassPermissions'],
      ],
      'model':
          [
            for (final m in sampleModels)
              if (m.$2 == s.model) m.$1,
          ].firstOrNull ??
          'opus',
      'modelName': s.model,
      'models': [
        for (final (v, t, e) in sampleModels) {'v': v, 't': t, 's': '', 'e': e},
      ],
      'effort': effort,
      'levels': [
        for (final (id, label) in sampleEfforts) [id, label],
      ],
      'cwd': s.place.path,
      'tok': s.tokens,
      'cost': s.cost,
      ...more,
    };
  }
}
