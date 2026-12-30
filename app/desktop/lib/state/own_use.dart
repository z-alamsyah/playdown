// What Playdown itself uses of this Mac: the app and its engine, each for
// itself. This one is the sample; the measured one is lib/engine/own_use.dart.

import 'dart:math';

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
    this.background = const [],
    this.ticks = const [],
  });

  final List<double> appCpu, engineCpu, appMemory, engineMemory;

  /// From and to, 0 to 1 of the time: the app was closed, and only its icon in
  /// the menu bar and the engine went on. The app's values are the icon's then.
  final List<(double, double)> background;
  final List<String> ticks;
}

/// Where [line] is more than half, as parts of its length.
List<(double, double)> rangesOf(List<double> line) {
  final out = <(double, double)>[], last = line.length - 1;
  for (var i = 0; i <= last; i++) {
    if (line[i] <= .5) continue;
    final from = i;
    while (i < last && line[i + 1] > .5) {
      i++;
    }
    out.add((max(0, from - .5) / last, min(last, i + .5) / last));
  }
  return out;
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

  static bool _closed(int i) => i >= 20 && i < 38;

  /// [range] 0: an hour, 1: a day, 2: a week.
  Future<OwnHistory> history(int range) => SynchronousFuture(
    OwnHistory(
      appCpu: [for (var i = 0; i < 60; i++) _closed(i) ? .001 : .02 + (i * 7 % 11) / 200],
      engineCpu: [for (var i = 0; i < 60; i++) .01 + (i * 5 % 7) / 400],
      appMemory: [for (var i = 0; i < 60; i++) (_closed(i) ? 25.0 : 54.0 + i % 9) * (1 << 20)],
      engineMemory: [for (var i = 0; i < 60; i++) (13.0 + i % 4) * (1 << 20)],
      background: rangesOf([for (var i = 0; i < 60; i++) _closed(i) ? 1 : 0]),
      ticks: const ['09:42', '09:57', '10:12', '10:27', 'now'],
    ),
  );
}
