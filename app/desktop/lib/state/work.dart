// Sessions, history, devices, meters and the engine: the same for all windows.

import 'dart:async';

import 'package:playdown_mobile/app/di/di.dart';

import '../data/models.dart';
import '../data/sample/data.dart';
import '../data/sample/engine.dart';
import 'touch.dart';

/// Every session on every computer, the newest first. What a person does goes
/// through here, and comes back as a new state.
class SessionsCubit extends AppCubit<List<Session>> {
  SessionsCubit(this._engine) : super(_engine.sessions) {
    void follow() => emit(_engine.sessions);
    _engine.addListener(follow);
    onClose(() => _engine.removeListener(follow));
  }

  final SampleEngine _engine;

  Session? find(SessionRef ref) => _engine.find(ref);

  /// Yes or no to what the agent asks.
  void answer(SessionRef ref, {required bool allow}) => _engine.answer(ref, allow: allow);

  /// False while the agent waits for an answer.
  bool send(SessionRef ref, String text) => _engine.send(ref, text);
  void stop(SessionRef ref) => _engine.stop(ref);
  void rename(SessionRef ref, String name) => _engine.rename(ref, name);
  void end(SessionRef ref) => _engine.end(ref);

  SessionRef start({
    required Place place,
    String prompt = '',
    String model = 'Opus 5.5',
    String effort = 'High',
    String mode = 'default',
    String? name,
    SessionKind kind = SessionKind.chat,
    String? terminal,
  }) => _engine.start(
    place: place,
    prompt: prompt,
    model: model,
    effort: effort,
    mode: mode,
    name: name,
    kind: kind,
    terminal: terminal,
  );

  SessionRef resume(HistoryEntry entry) => _engine.resume(entry);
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

  void remove(String id) => emit([
    for (final h in state)
      if (h.id != id) h,
  ]);
}

/// Computers, phones, tablets and browsers, this Mac first.
class DevicesCubit extends AppCubit<List<Device>> {
  DevicesCubit({bool group = false})
    : super(sampleOf(sampleDevices, (d) => d.isComputer ? d.id : thisNode, group: group));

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
  LoadsCubit() : super(sampleLoads) {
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
    _timer ??= Timer.periodic(every, (_) {
      if (_alone++ < _still || _alone % _still == 0) _next();
    });
    return () {
      _watched.remove(node);
      if (_watched.isEmpty) _stop();
    };
  }

  void _stop() {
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

  String get plan => samplePlan;
}

/// Folders opened before, the newest first.
class PlacesCubit extends AppCubit<List<Place>> {
  PlacesCubit({bool group = false}) : super(sampleOf(samplePlaces, (p) => p.node, group: group));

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
  EngineCubit() : super(EngineState.ready);

  void show(EngineState s) => emit(s);
}
