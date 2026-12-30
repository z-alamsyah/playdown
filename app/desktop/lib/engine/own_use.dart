// Measures the app and its engine, and keeps it on this Mac: a line a minute in
// one file a day, for 30 days. Nothing of it is ever sent anywhere. While the
// app is closed the icon in the menu bar goes on (macos/MenuBar/Usage.swift).
//
//   ~/Library/Application Support/app.playdown.playdownDesktop/usage/2026-12-31.csv

import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:math';

import '../state/own_use.dart';
import '../state/work.dart' show appVersion;
import 'lists.dart' show filled, spans, ticksOf;
import 'mac.dart';

/// A program between two looks at it.
class _Meter {
  ({double cpu, int memory, int started})? _was;
  Used? now;

  // Of the minute that is not written yet.
  double _cpu = 0, _most = 0;
  int _memory = 0, _largest = 0, _n = 0;

  /// [pid] null: it does not run. [seconds] since the last look; null: too long
  /// ago, the Mac was asleep.
  void look(int? pid, double? seconds) {
    final use = pid == null ? null : useOfProcess(pid), was = _was;
    _was = use;
    now = null;
    if (use == null || was == null || was.started != use.started || seconds == null) return;
    final cpu = max(0, use.cpu - was.cpu) / seconds;
    now = (cpu: cpu, memory: use.memory);
    _cpu += cpu;
    _most = max(_most, cpu);
    _memory += use.memory;
    _largest = max(_largest, use.memory);
    _n++;
  }

  /// The minute as four fields, and begins the next one. Average and peak:
  /// percent of one core, MB. Empty when it did not run.
  List<String> take() {
    String mb(num bytes) => (bytes / (1 << 20)).toStringAsFixed(1);
    final out = _n == 0
        ? const ['', '', '', '']
        : [(_cpu / _n * 100).toStringAsFixed(1), (_most * 100).toStringAsFixed(1), mb(_memory / _n), mb(_largest)];
    _cpu = _most = 0;
    _memory = _largest = _n = 0;
    return out;
  }
}

class LiveOwnUse extends OwnUseCubit {
  /// [_home]: the folder of the engine. [beside]: where the settings are kept;
  /// null writes nothing. [every]: between two looks.
  LiveOwnUse(this._home, Directory? beside, {Duration every = const Duration(seconds: 10), this._now = DateTime.now})
    : _to = beside == null ? null : Directory('${beside.path}/usage'),
      super.of(const OwnUse()) {
    final often = Timer.periodic(every, (_) => _look());
    onClose(often.cancel);
    _look();
    unawaited(_begin());
  }

  static const _head =
      'time,app_cpu_percent,app_cpu_peak,app_mb,app_mb_peak,'
      'engine_cpu_percent,engine_cpu_peak,engine_mb,engine_mb_peak,swap_mb,version,mode';
  static const _days = 30;

  final String _home;
  final DateTime Function() _now;
  final Directory? _to;
  final _app = _Meter(), _engine = _Meter();
  final _since = Stopwatch()..start();
  int _watching = 0;
  late DateTime _minute = _minuteOf(_now());

  /// Minute of the epoch and bytes, of the last hour.
  final _swap = <(int, double)>[];

  static DateTime _minuteOf(DateTime t) => DateTime(t.year, t.month, t.day, t.hour, t.minute);
  static String _nameOf(DateTime t) => '${t.toIso8601String().substring(0, 10)}.csv';

  @override
  String? get folder => _to?.path;

  @override
  void Function() watch() {
    _watching++;
    _show();
    return () => _watching--;
  }

  /// The engine writes its number into the file it holds.
  int? _enginePid() {
    try {
      final said = jsonDecode(File('$_home/engine.lock').readAsStringSync());
      return said is Map && said['pid'] is int ? said['pid'] as int : null;
    } catch (_) {
      return null;
    }
  }

  void _look() {
    final seconds = _since.elapsedMicroseconds / 1e6, now = _minuteOf(_now());
    if (seconds > 0) {
      final gap = seconds > 60 ? null : seconds;
      _app.look(pid, gap);
      _engine.look(_enginePid(), gap);
    }
    _since.reset();
    if (now != _minute) {
      _write(_minute);
      _minute = now;
      _show();
    } else if (_watching > 0) {
      _show();
    }
  }

  void _show() {
    if (isClosed) return;
    final end = _minute.millisecondsSinceEpoch ~/ 60000, line = List.filled(60, -1.0);
    for (final (at, bytes) in _swap) {
      final i = 59 - (end - at);
      if (i >= 0 && i < 60) line[i] = bytes;
    }
    emit(OwnUse(app: _app.now, engine: _engine.now, swap: line));
  }

  void _write(DateTime minute) {
    final swap = swapUsed(), app = _app.take(), engine = _engine.take(), to = _to;
    final at = minute.millisecondsSinceEpoch ~/ 60000;
    if (swap != null) _swap.add((at, swap.toDouble()));
    _swap.removeWhere((s) => at - s.$1 > 60);
    if (to == null) return;
    final file = File('${to.path}/${_nameOf(minute)}');
    try {
      final isNew = !file.existsSync();
      if (isNew) {
        to.createSync(recursive: true);
        _clean();
      }
      final line = [
        minute.toUtc().toIso8601String(), //
        ...app, ...engine,
        swap == null ? '' : (swap / (1 << 20)).round(),
        appVersion,
        'app',
      ].join(',');
      file.writeAsStringSync('${isNew ? '$_head\n' : ''}$line\n', mode: FileMode.append);
    } on FileSystemException {
      // No room or no permission: this minute is missing.
    }
  }

  /// Only files of its own, by their name.
  void _clean() {
    final oldest = _nameOf(_now().subtract(const Duration(days: _days)));
    final ours = RegExp(r'^\d{4}-\d\d-\d\d\.csv$');
    for (final f in _to!.listSync().whereType<File>()) {
      final name = f.uri.pathSegments.last;
      if (ours.hasMatch(name) && name.compareTo(oldest) < 0) f.deleteSync();
    }
  }

  /// The lines of the last [seconds], as fields.
  Future<List<(int, List<String>)>> _read(int seconds) async {
    final now = _now(), from = now.subtract(Duration(seconds: seconds)), to = _to;
    final out = <(int, List<String>)>[];
    if (to == null) return out;
    for (var day = DateTime(from.year, from.month, from.day); !day.isAfter(now);) {
      try {
        for (final line in await File('${to.path}/${_nameOf(day)}').readAsLines()) {
          final f = line.split(','), t = DateTime.tryParse(f.first);
          if (t != null && f.length >= 11 && !t.isBefore(from)) out.add((t.millisecondsSinceEpoch ~/ 1000, f));
        }
      } on FileSystemException {
        // The app did not run on that day.
      }
      day = DateTime(day.year, day.month, day.day + 1);
    }
    return out;
  }

  Future<void> _begin() async {
    // Files that the menu bar began have not cleaned up.
    if (_to?.existsSync() ?? false) _clean();
    final before = await _read(spans[0]);
    if (isClosed || before.isEmpty) return;
    _swap.insertAll(0, [
      for (final (t, f) in before)
        if (double.tryParse(f[9]) case final mb?) (t ~/ 60, mb * (1 << 20)),
    ]);
    _show();
  }

  static const _wide = 240;

  @override
  Future<OwnHistory> history(int range) async {
    final span = spans[range], rows = await _read(span), from = _now().millisecondsSinceEpoch ~/ 1000 - span;
    // The average of what a slot has, and the slots between two minutes filled.
    List<double> of(double? Function(List<String>) value) {
      final sum = List.filled(_wide, 0.0), n = List.filled(_wide, 0);
      for (final (t, f) in rows) {
        final v = value(f);
        if (v == null) continue;
        final i = ((t - from) * _wide / span).floor().clamp(0, _wide - 1);
        sum[i] += v;
        n[i]++;
      }
      return filled(sum, n, (3 * 60 * _wide / span).ceil());
    }

    List<double> line(int field, double unit) => of(
      (f) => switch (double.tryParse(f[field])) {
        final v? => v * unit,
        _ => null,
      },
    );
    // Lines from before there was a mode are all of the app.
    final closed = of((f) => f.length > 11 && f[11] == 'background' ? 1 : 0);

    return OwnHistory(
      appCpu: line(1, .01),
      appMemory: line(3, 1048576),
      engineCpu: line(5, .01),
      engineMemory: line(7, 1048576),
      background: rangesOf(closed),
      ticks: ticksOf(range),
    );
  }
}
