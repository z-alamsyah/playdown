// The connection to the engine of this computer, and its health: it is
// started, held, started again when it crashed, and said goodbye to.

import 'dart:async';

import 'package:playdown_mobile/data/link/link.dart';
import 'package:playdown_mobile/data/sync/models.dart' show Json;

import '../data/caps.dart';
import '../data/models.dart';
import '../data/sample/data.dart' show thisNode;
import '../state/sources.dart' show Refused;
import '../state/work.dart' show EngineCubit, EngineState;
import 'nodes.dart';
import 'program.dart';

/// The engine of one computer. Places and commands are the same on each.
class Engine {
  Engine(this.node, this.link) {
    link.on('hello', (e) {
      _home = '${e['home'] ?? _home}';
      if ((e['engine'] as Map?)?['caps'] case final List<Object?> caps) _caps = {for (final c in caps) '$c'};
    });
  }

  /// What a [Place] on it says: [thisNode], or its id in the group.
  final String node;
  final PdLink link;
  String _home = '';

  /// The home folder there, also while it is away; '' until it says hello.
  String get home => _home;

  bool get up => link.online && link.status.hello != null;

  /// The groups of commands it has, for us; null until it says so.
  Set<String>? _caps;

  /// Whether it has the group [cap] of commands, for us.
  bool has(String cap) => _caps?.contains(cap) ?? false;

  /// The same for a part of the app. True until it says what it has.
  bool can(Cap cap) =>
      _caps == null ||
      switch (cap) {
        // Who may only look has no commands of a chat or a file, and still sees
        // them: `row` is there with the chats, for everyone.
        Cap.chat => has('chat') || has('row'),
        Cap.files => has('files') || has('row'),
        Cap.load => has('usage'),
        Cap.group => has('group') && has('nodes'),
        Cap.limits => has('quota'),
        Cap.awake => has('awake'),
        Cap.setup => has('setup'),
        Cap.update => has('update'),
        Cap.voice => has('voice'),
      };

  /// Ids are unique on their own computer only. A terminal is known by its id
  /// alone in the app, so here one of another computer has that before it.
  String termId(String id) => node == thisNode ? id : '$node/$id';

  // ---- places: '~/code/web-app' here, '/Users/dina/code/web-app' there ----

  String pathOf(Place p, [String path = '']) {
    final root = p.path == '~' || p.path.startsWith('~/') ? '$home${p.path.substring(1)}' : p.path;
    // One of another folder is a whole path already.
    return path.isEmpty ? root : (path.startsWith('/') ? path : '$root/$path');
  }

  Place placeOf(String root) => Place(
    node,
    home.isNotEmpty && (root == home || root.startsWith('$home/')) ? '~${root.substring(home.length)}' : root,
  );

  Workspace? workspaceAt(Place p) {
    final root = pathOf(p);
    return link.status.workspaces.where((w) => w.root == root).firstOrNull;
  }

  /// The id of the workspace on [p]; opened when it is not.
  Future<String> workspace(Place p) async {
    final there = workspaceAt(p);
    if (there != null) return there.ws;
    final got = await call<Json>('workspace_open', {'path': pathOf(p)});
    return '${got['ws']}';
  }

  /// A command; [Refused] with the engine's own words when it says no.
  Future<T> call<T>(String cmd, [Json args = const {}, Duration timeout = const Duration(seconds: 30)]) async {
    try {
      return await link.rpc<T>(cmd, args, timeout);
    } on LinkError catch (e) {
      final m = e.message;
      throw Refused(m.isEmpty ? 'The engine refused' : m[0].toUpperCase() + m.substring(1));
    }
  }

  /// Like [call], for what nobody waits for.
  void tell(String cmd, [Json args = const {}]) => unawaited(call<Object?>(cmd, args).then((_) {}, onError: (_) {}));
}

/// Of this computer.
class LocalEngine extends Engine {
  LocalEngine(EngineProgram program) : this._(program, Nodes());
  LocalEngine._(this.program, this.nodes)
    : super(thisNode, PdLink(id: thisNode, opener: nodes.over(unixSocket(program.socket))));

  final EngineProgram program;
  final Nodes nodes;

  // ---- remote access: how it is now, then every change ----

  final _remote = <void Function(Json line)>[];
  bool _follows = false;

  /// Calls [f] with the lines of `remote_state`, and with each that comes later.
  void Function() onRemote(void Function(Json line) f) {
    if (!_follows) {
      _follows = true;
      link
        ..on('remote', (e) => e['line'] is Map<String, dynamic> ? _tellRemote(e['line'] as Json) : null)
        ..on('hello', (_) => unawaited(_askRemote()));
    }
    _remote.add(f);
    return () => _remote.remove(f);
  }

  void _tellRemote(Json line) {
    for (final f in [..._remote]) {
      f(line);
    }
  }

  Future<void> _askRemote() async {
    try {
      final lines = (await call<Json>('remote_state'))['lines'];
      for (final l in lines is List ? lines : const []) {
        if (l is Map<String, dynamic>) _tellRemote(l);
      }
    } on Refused {
      // An engine without remote access.
    }
  }
}

class LiveEngineCubit extends EngineCubit {
  LiveEngineCubit(this._engine) : super(EngineState.starting) {
    // On `open`, before the chats attach: they hear of it after this one.
    onClose(_engine.link.on('open', (_) => _opened()));
    onClose(_engine.link.on('close', (_) => _closed()));
    onClose(_engine.link.on('offline', (_) => _missing()));
    onClose(_engine.link.on('trouble', _troubled));
    // Switched on in Settings, here or somewhere else.
    onClose(_engine.link.on('settings', (e) => e['key'] == 'keep' && e['value'] == true ? unawaited(menuBar()) : null));
    onClose(_engine.link.on('sessions', (_) => _old && !_replaced ? _free() : null));
    onClose(() => _freeSoon?.cancel());
    onClose(_engine.link.on('engine', (e) => e['stops'] == true ? _ended() : null));
  }

  /// Started again by itself this often within a minute, then it is a failure.
  static const _tries = 3;

  final LocalEngine _engine;
  String _trouble = '', _about = '', _version = '';
  int? _started;
  bool _wanted = false, _reviving = false;
  final _revived = <DateTime>[];

  /// Whether its sessions go on after the app: told each time it is held.
  bool Function() keep = () => false;

  /// Shows that they do: the icon in the menu bar, which ends by itself.
  Future<void> Function() menuBar = () async {};

  @override
  String get about => _about;
  @override
  String get version => _version;
  @override
  String get trouble => _trouble;

  // ---- what is wrong with it: told again after each connection ----

  final _wrong = <(EngineState, String)>{}, _read = <(EngineState, String)>{};

  void _troubled(Json e) {
    final kind = switch (e['kind']) {
      'disk_full' => EngineState.diskFull,
      'no_access' => EngineState.noAccess,
      'data_reset' => EngineState.dataDamaged,
      _ => null,
    };
    if (kind == null) return;
    final it = (kind, '${e['path'] ?? ''}');
    if (e['over'] == true) {
      _wrong.remove(it);
      _read.remove(it);
    } else {
      _wrong.add(it);
    }
    if (state == EngineState.ready || _isTrouble(state)) _calm();
  }

  static bool _isTrouble(EngineState s) =>
      s == EngineState.diskFull || s == EngineState.noAccess || s == EngineState.dataDamaged;

  /// The first thing that was not read yet.
  (EngineState, String)? get _first => _wrong.where((t) => !_read.contains(t)).firstOrNull;

  void _calm() =>
      isClosed ? null : show(_first?.$1 ?? (_old && !_oldRead ? EngineState.updateWaiting : EngineState.ready));

  // ---- an engine of before an update ----

  /// What the program of this app calls itself. Asked for before an update can
  /// put another one in its place.
  late final Future<String> _own = _engine.program.build().then((b) => b, onError: (_) => '');

  /// Another build runs. [_oldRead]: the person knows. [_replaced]: once is
  /// enough, whatever comes after it.
  bool _old = false, _oldRead = false, _replaced = false, _replacing = false;
  Timer? _freeSoon;

  @override
  bool get isOld => _old;

  /// Nothing is open in it any more, perhaps: then it can go without a question.
  void _free() {
    _freeSoon?.cancel();
    _freeSoon = Timer(const Duration(seconds: 1), () async {
      try {
        final s = await _engine.call<Json>('engine_status');
        if (s['sessions'] == 0 && !isClosed) await _replace();
      } on Refused {
        // The next time.
      }
    });
  }

  Future<void> _replace({bool force = false}) async {
    if (_replacing) return;
    _replacing = _replaced = true;
    show(EngineState.starting);
    try {
      final got = await _engine.call<Json>('engine_stop', {if (force) 'force': true});
      if (got['stops'] != true) return _calm();
      _ended();
      _old = false;
      await _engine.program.ended();
      if (!isClosed) await _launch();
    } on Refused {
      _calm();
    } finally {
      _replacing = false;
    }
  }

  @override
  String get troublePath => _engine.placeOf(_first?.$2 ?? '').path;

  @override
  bool denies(Place p) {
    if (p.node != thisNode) return false;
    final at = _engine.pathOf(p);
    return _wrong.any((t) => t.$1 == EngineState.noAccess && (at == t.$2 || at.startsWith('${t.$2}/')));
  }

  @override
  void dismiss() {
    if (_isTrouble(state)) _read.add(_first!);
    if (state == EngineState.updateWaiting) _oldRead = true;
    _calm();
  }

  @override
  Future<void> start() async {
    if (_reviving || _replacing) return;
    if (_old && _engine.link.online) return _replace(force: true);
    _revived.clear();
    show(EngineState.starting);
    await _launch();
  }

  Future<void> _launch() async {
    _wanted = _reviving = true;
    try {
      await _engine.program.start();
      if (isClosed) return;
      _engine.link.connect(const LinkTarget(host: 'localhost', port: 1, token: ''));
    } on Refused catch (e) {
      _trouble = e.words;
      _wanted = false;
      _engine.link.disconnect();
      if (!isClosed) show(EngineState.failed);
    } finally {
      _reviving = false;
    }
  }

  void _opened() {
    // The texts of a large screen, asked for before the first chat.
    _engine
      ..tell('client_limits', {'size': 'long'})
      ..tell('engine_hold')
      ..tell('engine_mode', {'keep': keep()});
    if (keep()) unawaited(menuBar());
    unawaited(_ask());
  }

  Future<void> _ask() async {
    var again = false;
    try {
      final s = await _engine.call<Json>('engine_status');
      final started = s['started'] as int?, was = _started;
      again = was != null && started != was;
      _started = started;
      _version = '${s['version']}';
      _about = '$_version · ${((s['memory'] as num) / 1048576).round()} MB';
      final own = await _own;
      _old = own.isNotEmpty && s['build'] != own;
      if (_old && s['sessions'] == 0 && !_replaced && !isClosed) return await _replace();
    } on Refused {
      // An engine without `engine_status`.
    }
    if (isClosed || !_engine.link.online) return;
    again ? show(EngineState.restarted) : _calm();
  }

  void _closed() {
    _wrong.clear();
    if (_wanted && !isClosed) show(EngineState.reconnecting);
  }

  /// Nobody answers on the socket: it crashed.
  Future<void> _missing() async {
    if (!_wanted || _reviving || isClosed) return;
    final now = DateTime.now();
    _revived
      ..removeWhere((t) => now.difference(t) > const Duration(minutes: 1))
      ..add(now);
    if (_revived.length <= _tries) return _launch();
    _wanted = false;
    _trouble = 'It stopped $_tries times within a minute.';
    _engine.link.disconnect();
    show(EngineState.failed);
  }

  /// It ends on purpose, here or from somewhere else.
  void _ended() {
    _wanted = false;
    _started = null;
    _engine.link.disconnect();
    if (!isClosed && !_replacing) show(EngineState.stopped);
  }

  @override
  Future<void> stop() async {
    await _engine.call<Object?>('engine_stop', {'force': true});
    _ended();
  }

  @override
  Future<String> log() => _engine.program.log();

  @override
  Future<void> goodbye({required bool keep}) async {
    if (!_engine.up) return;
    _wanted = false;
    const soon = Duration(seconds: 2);
    try {
      await _engine.call<Object?>('engine_mode', {'keep': keep}, soon);
      if (keep) await menuBar().timeout(soon, onTimeout: () {});
      await _engine.call<Object?>('engine_quit', {'force': true}, soon);
    } on Refused {
      // It ends by itself a minute after this app.
    }
  }
}
