// What Playdown itself uses of this Mac: the app and its engine, each for
// itself. This one is the sample; the measured one is lib/engine/own_use.dart.

import 'package:flutter/foundation.dart';
import 'package:playdown_mobile/app/di/di.dart';

/// Of one program now.
typedef Used = ({double cpu, int memory});

@immutable
class OwnUse {
  const OwnUse({this.app, this.engine, this.swap = const []});

  /// `cpu` in cores, `memory` in bytes; null while it is not known.
  final Used? app, engine;

  /// Bytes of memory on the disk in the last hour, a value a minute; -1 where
  /// nothing was measured.
  final List<double> swap;
}

/// The same over time, oldest first, equally far apart; -1 where nothing was
/// measured, as while the app was closed.
@immutable
class OwnHistory {
  const OwnHistory({
    this.appCpu = const [],
    this.engineCpu = const [],
    this.appMemory = const [],
    this.engineMemory = const [],
    this.ticks = const [],
  });

  final List<double> appCpu, engineCpu, appMemory, engineMemory;
  final List<String> ticks;
}

class OwnUseCubit extends AppCubit<OwnUse> {
  OwnUseCubit()
    : super(
        OwnUse(
          app: (cpu: .03, memory: 58 << 20),
          engine: (cpu: .01, memory: 14 << 20),
          swap: [for (var i = 0; i < 60; i++) (i < 25 ? .7 : (i < 40 ? .9 : 1.2)) * (1 << 30)],
        ),
      );
  OwnUseCubit.of(super.first);

  /// The folder with the measured values, one file a day; null: none is written.
  String? get folder => null;

  /// While somebody looks at the values now; what it returns ends that.
  void Function() watch() => () {};

  /// [range] 0: an hour, 1: a day, 2: a week.
  Future<OwnHistory> history(int range) => SynchronousFuture(
    OwnHistory(
      appCpu: [for (var i = 0; i < 60; i++) .02 + (i * 7 % 11) / 200],
      engineCpu: [for (var i = 0; i < 60; i++) .01 + (i * 5 % 7) / 400],
      appMemory: [for (var i = 0; i < 60; i++) (54.0 + i % 9) * (1 << 20)],
      engineMemory: [for (var i = 0; i < 60; i++) (13.0 + i % 4) * (1 << 20)],
      ticks: const ['09:42', '09:57', '10:12', '10:27', 'now'],
    ),
  );
}
