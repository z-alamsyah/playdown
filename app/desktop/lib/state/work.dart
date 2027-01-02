// Sessions, history, devices, meters and the engine: the same for all windows.

import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:playdown_mobile/app/di/di.dart';
import 'package:playdown_mobile/data/sync/models.dart' show Json, PendingSend;

import '../data/models.dart';
import '../data/sample/data.dart';
import '../data/sample/history.dart';
import 'sources.dart';
import 'touch.dart';

export 'sources.dart' show Refused, SessionSource, SessionUse, withSample;

/// Of this app, as a person reads it.
const appVersion = '2.0.4';

/// One more with every build (tool/build_app.sh); '' when it was started otherwise.
const appBuild = String.fromEnvironment('PLAYDOWN_BUILD');

/// '2.0.0 (12)'
const appVersionAndBuild = appBuild == '' ? appVersion : '$appVersion ($appBuild)';

/// Every session on every computer, the newest first. What a person does goes
/// through here, and comes back as a new state.
class SessionsCubit extends AppCubit<List<Session>> {
  SessionsCubit(this._engine) : super(_engine.sessions) {
    void follow() => isClosed ? null : emit(_engine.sessions);
    _engine.addListener(follow);
    onClose(() => _engine.removeListener(follow));
  }

  final SessionSource _engine;

  bool knows(String node) => _engine.knows(node);
  void forget(String node) => _engine.forget(node);
  SessionUse useOf(SessionRef ref) => _engine.useOf(ref);
  void Function() watchUse(SessionRef ref) => _engine.watchUse(ref);

  Session? find(SessionRef ref) => _engine.find(ref);

  /// Yes or no to what the agent asks.
  void answer(SessionRef ref, {required bool allow}) => _engine.answer(ref, allow: allow);

  /// False while the agent waits for an answer.
  bool send(SessionRef ref, String text) => _engine.send(ref, text);
  void waits(SessionRef ref, List<PendingSend>? sends) => _engine.waits(ref, sends);
  void stop(SessionRef ref) => _engine.stop(ref);
  void rename(SessionRef ref, String name) => _engine.rename(ref, name);
  void end(SessionRef ref) => _engine.end(ref);

  // These throw [Refused] when there is no session: see `orSay`.

  Future<SessionRef> start({
    required Place place,
    String prompt = '',
    String? name,
    SessionKind kind = SessionKind.chat,
    String? terminal,
  }) => _engine.start(place: place, prompt: prompt, name: name, kind: kind, terminal: terminal);

  Future<SessionRef> resume(HistoryEntry entry, {bool fork = false}) => _engine.resume(entry, fork: fork);
  Future<SessionRef> fork(SessionRef ref, {required int ix, required String key, required List<Json> before}) =>
      _engine.fork(ref, ix: ix, key: key, before: before);
  Future<TextPiece> whole(SessionRef ref, int ix, List<int> path, String part, {int from = 0}) =>
      _engine.whole(ref, ix, path, part, from: from);
  Future<int> rowsIn(SessionRef ref, int ix, List<int> path) => _engine.rowsIn(ref, ix, path);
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

  /// False until it is known which computers there are.
  bool get known => true;

  /// The computer this Mac has joined; '' while it is its own master.
  String get master => state.where((d) => d.isMaster).firstOrNull?.id ?? '';

  /// Whether [node] can be opened from here, as far as it is known.
  bool mayOpen(String node) => !known || (find(node)?.isOpen ?? false);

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

  /// Null when nothing is known of it.
  Machine? machineOf(String node) => sampleMachines[node];

  // What a person does with a device. They throw [Refused].

  Future<void> rename(String id, String name) async => change(id, (d) => d.copyWith(name: name));

  Future<void> allow(String id, {required bool viewOnly}) async => change(id, (d) => d.copyWith(viewOnly: viewOnly));

  /// It has to be paired again; a computer leaves the group.
  Future<void> revoke(String id) async => remove(id);

  /// What was paired with this Mac before it joined another one.
  var _before = const <Device>[];

  /// This Mac has joined Mac mini, which pairs the phones from here on.
  void joined() {
    _before = [
      for (final d in state)
        if (!d.isComputer) d,
    ];
    emit([...state.where((d) => d.isThis), sampleDevices.firstWhere((d) => d.id == 'mini').copyWith(isMaster: true)]);
  }

  /// Leaves the group of its master.
  Future<void> leave() async {
    emit([...state.where((d) => !d.isMaster), ..._before]);
    _before = const [];
  }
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
  int _tick = 0;

  /// Values of each computer since the last touch.
  final _alone = <String, int>{};

  /// Keeps the load of [node] fresh until what it returns is called. Nobody
  /// watches: nothing runs.
  void Function() watch(String node) {
    _untouch ??= onTouch(_alone.clear);
    if (!_watched.contains(node)) begin(node);
    _watched.add(node);
    return () {
      if (!_watched.remove(node) || _watched.contains(node)) return;
      rest(node);
      if (_watched.isEmpty) _quiet();
    };
  }

  @protected
  bool watched(String node) => _watched.contains(node);

  // ---- the page of a computer ----

  final _ended = <ProcessRow>{};
  bool _cleared = false;

  /// [range] 0: an hour, 1: a day, 2: a week.
  Future<LoadHistory> history(String node, int range) {
    const ticks = [
      ['09:42', '09:57', '10:12', '10:27', 'now'],
      ['Tue 10:42', '16:00', '22:00', '04:00', 'now'],
      ['Wed', 'Fri', 'Sun', 'Tue', 'now'],
    ];
    final load = state[node] ?? sampleLoads['mini']!, mac = node == thisNode;
    List<double> points(List<double> hour, List<int> day) => switch (range) {
      _ when _cleared => const [],
      0 => hour,
      1 => [for (final v in day) v < 0 ? -1.0 : v / 1000],
      // The sample has one day; the week repeats it, each day a bit off.
      _ => [
        for (var d = 6; d >= 0; d--)
          for (var i = 0; i < day.length; i += 4) day[i] < 0 && d > 0 ? .04 : (day[i] / 1000 - d * .02),
      ].map((v) => v < -.5 ? -1.0 : v.clamp(.02, 1.0)).toList(),
    };
    return SynchronousFuture(
      LoadHistory(
        points(load.cpuTrend, mac ? macCpu : miniCpu),
        points(load.memTrend, mac ? macMemory : miniMemory),
        ticks[range],
      ),
    );
  }

  /// Forgets the history of this computer.
  Future<void> clearHistory() async {
    _cleared = true;
    emit({...state});
  }

  /// Its busiest processes now.
  List<ProcessRow> rowsOf(String node) => [
    for (final p in sampleProcesses[node] ?? const <ProcessRow>[])
      if (!_ended.contains(p)) p,
  ];

  /// While somebody looks at [rowsOf]; what it returns ends that.
  void Function() watchRows() => () {};

  Future<void> endProcess(String node, ProcessRow p) async {
    _ended.add(p);
    emit({...state});
  }

  /// Whether a value that comes now is worth a frame.
  @protected
  bool due(String node) {
    final n = _alone[node] = (_alone[node] ?? 0) + 1;
    return n <= _still || n % _still == 0;
  }

  /// Somebody watches [node], and nobody any more.
  @protected
  void begin(String node) => _timer ??= Timer.periodic(every, (_) => due('') ? _next() : null);
  @protected
  void rest(String node) {}

  void _stop() {
    _watched.toSet().forEach(rest);
    _watched.clear();
    _quiet();
  }

  void _quiet() {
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

  /// Asks for them now.
  Future<void> look() async {}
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

  /// The folder as the engine names it: a link leads to another one. Refused
  /// when it is not there.
  Future<Place> real(Place p) async => p;

  void opened(Place p) {
    if (!state.contains(p)) emit([p, ...state]);
  }

  void forget(Place p) => emit([
    for (final x in state)
      if (x != p) x,
  ]);

  /// Those of a computer that left the group.
  void forgetNode(String node) => emit([
    for (final x in state)
      if (x.node != node) x,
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

  String get version => '0.9.2';

  /// Why it did not start.
  String get trouble => 'Port 7423 is in use by another program.';

  void show(EngineState s) => emit(s);

  /// The person has read it.
  void dismiss() => show(EngineState.ready);

  /// The folder that cannot be read, or where the damaged data is.
  String get troublePath => '';

  /// Whether nothing can be done in a window on [p]. Without access to one
  /// folder the others go on.
  bool coversAt(Place? p) => state.covers && (state != EngineState.noAccess || p != null && denies(p));
  @protected
  bool denies(Place p) => true;

  /// Shows the starting state, and the ready one a moment later.
  void start() {
    show(EngineState.starting);
    Timer(const Duration(milliseconds: 1500), () {
      if (!isClosed && state == EngineState.starting) show(EngineState.ready);
    });
  }

  /// A newer one is in place and waits until nothing is open.
  void newer() => show(EngineState.updateWaiting);

  /// It is of before an update: [start] puts the one of this app in its place.
  bool get isOld => state == EngineState.updateWaiting;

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
