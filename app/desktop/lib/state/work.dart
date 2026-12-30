// Sessions, history, devices, meters and the engine: the same for all windows.

import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:playdown_mobile/app/di/di.dart';
import 'package:playdown_mobile/data/sync/models.dart' show Json;

import '../data/models.dart';
import '../data/sample/data.dart';
import 'sources.dart';
import 'touch.dart';

export 'sources.dart' show Refused, SessionSource, SessionUse;

/// Every session on every computer, the newest first. What a person does goes
/// through here, and comes back as a new state.
class SessionsCubit extends AppCubit<List<Session>> {
  SessionsCubit(this._engine) : super(_engine.sessions) {
    void follow() => isClosed ? null : emit(_engine.sessions);
    _engine.addListener(follow);
    onClose(() => _engine.removeListener(follow));
  }

  final SessionSource _engine;

  bool get known => _engine.known;
  SessionUse useOf(SessionRef ref) => _engine.useOf(ref);

  Session? find(SessionRef ref) => _engine.find(ref);

  /// Yes or no to what the agent asks.
  void answer(SessionRef ref, {required bool allow}) => _engine.answer(ref, allow: allow);

  /// False while the agent waits for an answer.
  bool send(SessionRef ref, String text) => _engine.send(ref, text);
  void stop(SessionRef ref) => _engine.stop(ref);
  void rename(SessionRef ref, String name) => _engine.rename(ref, name);
  void end(SessionRef ref) => _engine.end(ref);

  // These throw [Refused] when there is no session: see `orSay`.

  Future<SessionRef> start({
    required Place place,
    String prompt = '',
    String mode = 'default',
    String? name,
    SessionKind kind = SessionKind.chat,
    String? terminal,
  }) => _engine.start(place: place, prompt: prompt, mode: mode, name: name, kind: kind, terminal: terminal);

  Future<SessionRef> resume(HistoryEntry entry, {bool fork = false}) => _engine.resume(entry, fork: fork);
  Future<SessionRef> fork(SessionRef ref, {required int ix, required String key, required List<Json> before}) =>
      _engine.fork(ref, ix: ix, key: key, before: before);
  Future<SessionRef> asChat(String terminal, Place place) => _engine.asChat(terminal, place);
  Future<String?> asTerminal(SessionRef ref) => _engine.asTerminal(ref);
}

extension SessionLists on List<Session> {
  List<Session> inState(SessionState s) => [
    for (final x in this)
      if (x.state == s) x,
  ];
  List<Session> at(Place? p) => [
    for (final x in this)
      if (x.place == p) x,
  ];
  List<Session> notAt(Place? p) => [
    for (final x in this)
      if (x.place != p) x,
  ];
  int count(SessionState s) => where((x) => x.state == s).length;
}

class HistoryCubit extends AppCubit<List<HistoryEntry>> {
  HistoryCubit({bool group = false}) : super(sampleOf(sampleHistory, (h) => h.place.node, group: group));
  HistoryCubit.of(super.all);

  /// Sessions that end come into it by themselves.
  bool get remembers => false;

  /// Someone looks at it: what is new comes in. [place] null: of all folders.
  void look([Place? place]) {}

  void remove(String id) => emit([
    for (final h in state)
      if (h.id != id) h,
  ]);
}

/// Computers, phones, tablets and browsers, this Mac first.
class DevicesCubit extends AppCubit<List<Device>> {
  DevicesCubit({bool group = false})
    : super(sampleOf(sampleDevices, (d) => d.isComputer ? d.id : thisNode, group: group));
  DevicesCubit.of(super.all);

  Device? find(String id) => state.where((d) => d.id == id).firstOrNull;

  /// The name a person reads for a node; the id when it was removed.
  String nameOf(String node) => find(node)?.name ?? node;

  /// 'api', and with more than one computer 'api · Mac mini'.
  String placeName(Place p) => state.where((d) => d.isOpen).length > 1 ? '${p.name} · ${nameOf(p.node)}' : p.name;

  void add(Device d) => emit([...state.where((x) => x.id != d.id), d]);
  void remove(String id) => emit([
    for (final d in state)
      if (d.id != id) d,
  ]);
  void change(String id, Device Function(Device d) how) => emit([for (final d in state) d.id == id ? how(d) : d]);
}

/// How busy the computers are. Still pictures in this round: nothing moves by
/// itself, so tests and screenshots are the same every time.
class LoadsCubit extends AppCubit<Map<String, ComputerLoad>> {
  LoadsCubit() : this.of(sampleLoads);
  LoadsCubit.of(super.all) {
    onClose(_stop);
  }

  /// As often as the engine says it (`usage_watch`).
  static const every = Duration(seconds: 5);

  /// Every sixth only, after half a minute without the mouse or a key: each new
  /// value draws the window, and between them the graphics driver lets go of its
  /// 50 MB.
  static const _still = 6;

  final _watched = <String>[];
  Timer? _timer;
  void Function()? _untouch;
  int _tick = 0, _alone = 0;

  /// Keeps the load of [node] fresh until what it returns is called. Nobody
  /// watches: nothing runs.
  void Function() watch(String node) {
    _watched.add(node);
    _untouch ??= onTouch(() => _alone = 0);
    if (_watched.length == 1) begin();
    return () {
      _watched.remove(node);
      if (_watched.isEmpty) _stop();
    };
  }

  /// Whether a value that comes now is worth a frame.
  @protected
  bool get due => _alone++ < _still || _alone % _still == 0;

  /// Somebody watches, and nobody any more.
  @protected
  void begin() => _timer = Timer.periodic(every, (_) => due ? _next() : null);
  @protected
  void rest() {}

  void _stop() {
    if (_untouch != null) rest();
    _timer?.cancel();
    _timer = null;
    _untouch?.call();
    _untouch = null;
  }

  /// The sample goes up and down around where it began.
  void _next() {
    const steps = [7, -5, 12, 3, -9, 0];
    final by = steps[_tick++ % steps.length];
    emit({
      for (final MapEntry(key: node, value: load) in state.entries)
        node: !_watched.contains(node)
            ? load
            : load.now(cpu: sampleLoads[node]!.cpu + by, memUsed: sampleLoads[node]!.memUsed + by / 20),
    });
  }
}

class LimitsCubit extends AppCubit<List<Limit>> {
  LimitsCubit() : super(sampleLimits);
  LimitsCubit.of(super.all);

  String get plan => samplePlan;
}

/// Folders opened before, the newest first.
class PlacesCubit extends AppCubit<List<Place>> {
  PlacesCubit({bool group = false}) : super(sampleOf(samplePlaces, (p) => p.node, group: group));
  PlacesCubit.of(super.all);

  /// The folders in a folder of a computer, by their whole path, for 'Open
  /// folder'. Empty when it cannot be looked at.
  Future<List<String>> inside(String node, String folder) async => [
    for (final p in sampleFolders[node] ?? const <String>[])
      if (folder == '~' || p.startsWith('$folder/')) p,
  ];

  void opened(Place p) {
    if (!state.contains(p)) emit([p, ...state]);
  }

  void forget(Place p) => emit([
    for (final x in state)
      if (x != p) x,
  ]);
}

/// How the engine is (board O2-Engine). [covers]: nothing can be done until it
/// is solved, so it takes the place of the work; the others are a band under
/// the title bar.
enum EngineState {
  ready(false),
  reconnecting(false),
  starting(true),
  failed(true),
  stopped(true),
  restarted(false),
  tooOld(true),
  older(false),
  updateWaiting(false),
  noAccess(true),
  diskFull(false),
  dataDamaged(true),
  dataTooNew(true);

  const EngineState(this.covers);

  final bool covers;
}

class EngineCubit extends AppCubit<EngineState> {
  EngineCubit([super.first = EngineState.ready]);

  /// What it is, for a person: '0.9.2 · 212 MB'.
  String get about => '0.9.2 · 212 MB';

  /// Why it did not start.
  String get trouble => 'Port 7423 is in use by another program.';

  void show(EngineState s) => emit(s);

  /// Shows the starting state, and the ready one a moment later.
  void start() {
    show(EngineState.starting);
    Timer(const Duration(milliseconds: 1500), () {
      if (!isClosed && state == EngineState.starting) show(EngineState.ready);
    });
  }

  /// With everything that works in it.
  Future<void> stop() async => show(EngineState.stopped);

  /// Its last lines.
  Future<String> log() async => state == EngineState.failed ? _failedLog : _log;

  /// The app quits; [keep]: the engine and its sessions go on.
  Future<void> goodbye({required bool keep}) async {}
}

const _log = '''
10:41:58  playdown-engine 0.9.2
10:41:58  data folder ~/.playdown
10:41:58  6 sessions, 5 terminals
10:41:59  listening on 127.0.0.1:7423
10:42:01  window 1 connected
10:42:03  mini connected, direct, 18 ms''';

const _failedLog = '''
10:42:01  playdown-engine 0.9.2
10:42:01  data folder ~/.playdown
10:42:01  port 7423 is in use by “node” (4121)
10:42:01  stopped''';
