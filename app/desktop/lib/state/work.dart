// Sessions, history, devices, meters and the engine: the same for all windows.

import 'package:playdown_mobile/app/di/di.dart';

import '../data/models.dart';
import '../data/sample/data.dart';
import '../data/sample/engine.dart';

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
  LoadsCubit() : super(sampleLoads);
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
