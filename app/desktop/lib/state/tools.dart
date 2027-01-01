// What Playdown installs: speech to text, and a newer Playdown. These are the
// samples; the engine's are in lib/engine/tools.dart.

import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:playdown_mobile/app/di/di.dart';

import 'sources.dart';
import 'work.dart' show appVersion;

/// whisper.cpp and its model.
@immutable
class Voice {
  const Voice({
    this.engine = false,
    this.installing = false,
    this.removing = false,
    this.model = '',
    this.loading = false,
    this.done = 0,
    this.total = 574,
  });

  /// The model that can be downloaded, of [total] MB. Others may be there from
  /// before.
  static const offered = 'large-v3-turbo';

  final bool engine, installing, removing;

  /// 'large-v3-turbo', '' when there is none.
  final String model;
  final bool loading;

  /// MB.
  final int done, total;

  Voice copyWith({
    bool? engine,
    bool? installing,
    bool? removing,
    String? model,
    bool? loading,
    int? done,
    int? total,
  }) => Voice(
    engine: engine ?? this.engine,
    installing: installing ?? this.installing,
    removing: removing ?? this.removing,
    model: model ?? this.model,
    loading: loading ?? this.loading,
    done: done ?? this.done,
    total: total ?? this.total,
  );
}

/// All of them throw [Refused].
class VoiceCubit extends AppCubit<Voice> {
  VoiceCubit() : super(const Voice(engine: true, model: 'large-v3-turbo', done: 574)) {
    onClose(() {
      _installing?.cancel();
      _loading?.cancel();
    });
  }
  VoiceCubit.of(super.first);

  Timer? _installing, _loading;

  /// Speech can be written down.
  bool get isReady => state.engine && state.model.isNotEmpty;

  /// The words of [wav], in the language of the settings.
  Future<String> write(Uint8List wav) async => 'Also add a loading row at the end of the table';

  Future<void> check() async {}

  Future<void> install() async {
    emit(state.copyWith(installing: true));
    _installing = Timer(
      const Duration(milliseconds: 1500),
      () => emit(state.copyWith(installing: false, engine: true)),
    );
  }

  Future<void> download() async {
    emit(state.copyWith(loading: true, done: 0));
    _loading = Timer.periodic(const Duration(milliseconds: 200), (t) {
      final now = (state.done + 82).clamp(0, state.total), all = now == state.total;
      if (all) t.cancel();
      emit(state.copyWith(done: now, loading: !all, model: all ? 'large-v3-turbo' : ''));
    });
  }

  void stopInstall() {
    _installing?.cancel();
    emit(state.copyWith(installing: false));
  }

  void stopDownload() {
    _loading?.cancel();
    emit(state.copyWith(loading: false, done: 0));
  }

  Future<void> removeEngine() async => emit(state.copyWith(engine: false));
  Future<void> removeModel() async => emit(state.copyWith(model: '', done: 0));
}

enum UpdateStep { none, checking, found, loading, ready }

@immutable
class Update {
  const Update({
    this.step = UpdateStep.none,
    this.version = appVersion,
    this.latest = '',
    this.byHand = false,
    this.checked = false,
  });

  final UpdateStep step;

  /// The one that runs, and the newer one.
  final String version, latest;

  /// Playdown cannot put it in place itself; the page of the release can be opened.
  final bool byHand;

  /// Somebody looked, and this is what was found.
  final bool checked;

  Update copyWith({UpdateStep? step, String? version, String? latest, bool? byHand, bool? checked}) => Update(
    step: step ?? this.step,
    version: version ?? this.version,
    latest: latest ?? this.latest,
    byHand: byHand ?? this.byHand,
    checked: checked ?? this.checked,
  );
}

/// All of them throw [Refused].
class UpdatesCubit extends AppCubit<Update> {
  UpdatesCubit() : super(const Update());

  /// What happens to the sessions, said before the restart.
  String get restartNote => 'The engine keeps your sessions running.';

  Future<void> _after(int ms) => Future<void>.delayed(Duration(milliseconds: ms));

  Future<void> check() async {
    emit(state.copyWith(step: UpdateStep.checking));
    await _after(900);
    if (isClosed) return;
    emit(
      state.version == appVersion
          ? state.copyWith(step: UpdateStep.found, latest: '2.1.0')
          : state.copyWith(step: UpdateStep.none, checked: true),
    );
  }

  Future<void> install() async {
    emit(state.copyWith(step: UpdateStep.loading));
    await _after(1500);
    if (!isClosed) emit(state.copyWith(step: UpdateStep.ready));
  }

  /// The app ends for a [restart], and is opened again by the engine.
  bool get quits => false;

  /// Ids of the sessions at work, when that is why it did not; [force] ends
  /// them. Null: it restarts.
  Future<List<String>?> restart({bool force = false}) async {
    emit(state.copyWith(step: UpdateStep.none, version: state.latest));
    return null;
  }
}
