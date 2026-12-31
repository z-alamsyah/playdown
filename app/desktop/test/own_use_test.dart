// What is measured and kept of Playdown itself, the names of sessions, and the
// command for terminals: files in a folder of the test only.

import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:playdown_desktop/engine/mac.dart';
import 'package:playdown_desktop/engine/names.dart';
import 'package:playdown_desktop/engine/own_use.dart';
import 'package:playdown_desktop/engine/shell_command.dart';
import 'package:playdown_desktop/state/keep.dart';
import 'package:playdown_desktop/state/work.dart' show Refused, appVersion;

void main() {
  late Directory dir;
  setUp(() => dir = Directory.systemTemp.createTempSync('pd-own'));
  tearDown(() => dir.deleteSync(recursive: true));

  test('macOS tells what a process uses', () {
    /// Seconds of a core, as `ps` counts them: '1:02.34'.
    double ps() => '${Process.runSync('ps', ['-o', 'time=', '-p', '$pid']).stdout}'
        .trim()
        .split(':')
        .fold(0.0, (sum, part) => sum * 60 + double.parse(part));
    // Between two looks of ps, so that a busy Mac changes nothing.
    final before = ps(), a = useOfProcess(pid)!, after = ps();
    expect(before, greaterThan(.1));
    expect(a.cpu, inInclusiveRange(before - .05, after + .05));
    expect(a.memory, inInclusiveRange(10 << 20, 4 << 30));
    expect(useOfProcess(pid)!.started, a.started);
    expect(useOfProcess(999999), isNull);
  });

  test('a line a minute, read again, and old files go', () async {
    File('${dir.path}/engine.lock').writeAsStringSync('{"pid":$pid,"version":"0.1.0"}');
    final usage = Directory('${dir.path}/usage')..createSync();
    final now = DateTime.now();
    File('${usage.path}/2020-01-01.csv').writeAsStringSync('old');
    File('${usage.path}/mine.csv').writeAsStringSync('not ours');
    var at = now.subtract(const Duration(minutes: 3));
    final own = LiveOwnUse(dir.path, dir, every: const Duration(milliseconds: 20), now: () => at);
    final stop = own.watch();
    for (var i = 0; i < 3; i++) {
      await Future<void>.delayed(const Duration(milliseconds: 120));
      at = at.add(const Duration(minutes: 1));
    }
    await Future<void>.delayed(const Duration(milliseconds: 120));
    expect(own.state.app!.memory, greaterThan(10 << 20));
    expect(own.state.engine, isNotNull);
    expect(own.state.swap.where((v) => v >= 0), isNotEmpty);
    stop();
    expect(File('${usage.path}/2020-01-01.csv').existsSync(), isFalse);
    expect(File('${usage.path}/mine.csv').existsSync(), isTrue);
    final lines = [
      for (final f in usage.listSync().whereType<File>())
        if (!f.path.endsWith('mine.csv')) ...f.readAsLinesSync(),
    ];
    expect(lines.first, startsWith('time,app_cpu_percent,'));
    expect(lines[1].split(','), hasLength(12));
    final h = await own.history(0);
    expect(h.appMemory.where((v) => v > 0), isNotEmpty);
    expect(h.appMemory.first, -1, reason: 'nothing was measured an hour ago');
    expect(h.ticks, hasLength(5));
    await own.close();
    // Another start knows the last hour.
    final next = LiveOwnUse(dir.path, dir, now: () => at);
    await Future<void>.delayed(const Duration(milliseconds: 100));
    expect(next.state.swap.where((v) => v >= 0), isNotEmpty);
    await next.close();
  });

  test('the minutes in the background, with lines from before there was a mode', () async {
    final now = DateTime(2026, 5, 4, 12), usage = Directory('${dir.path}/usage')..createSync();
    String line(int ago, String mode) =>
        '${now.subtract(Duration(minutes: ago)).toUtc().toIso8601String()},1,,50,,1,,14,,0,2.0.0$mode';
    File('${usage.path}/2026-05-04.csv').writeAsStringSync(
      [for (var i = 59; i > 0; i--) line(i, i > 40 ? '' : (i > 20 ? ',background' : ',app'))].join('\n'),
    );
    final own = LiveOwnUse(dir.path, dir, now: () => now);
    final h = await own.history(0);
    await own.close();
    final (from, to) = h.background.single;
    expect(from, closeTo(20 / 60, .03));
    expect(to, closeTo(40 / 60, .03));
    expect(h.engineMemory.where((v) => v > 0).length, greaterThan(200), reason: 'no gap in it');
  });

  test('the menu bar writes the version of the app from its bundle', () {
    expect(File('pubspec.yaml').readAsStringSync(), contains('\nversion: $appVersion+'));
  });

  test('names of sessions from before are forgotten once the engine has them', () {
    final file = File('${dir.path}/desktop.json');
    final keep = Keep(file)..['sessionNames'] = {'a': 'One', 'b': 'Two'};
    final names = SessionNames(keep);
    expect((names['a'], names['b'], names['c']), ('One', 'Two', null));
    names.forget('a');
    keep.write();
    final again = Keep(file), left = SessionNames(again);
    expect((left['a'], left['b']), (null, 'Two'));
    left.forget('b');
    expect(again['sessionNames'], isNull);
  });

  test('the playdown command', () async {
    final a = Directory('${dir.path}/a')..createSync();
    final none = '${dir.path}/none';
    final command = LiveShellCommand([none, a.path]);
    expect(command.state, '');
    await command.install();
    expect(command.state, '${a.path}/playdown');
    expect(File(command.state).statSync().mode & 0x49, 0x49, reason: 'it can be run');
    expect(Process.runSync('/bin/sh', ['-n', command.state]).exitCode, 0);
    expect(LiveShellCommand([none, a.path]).state, command.state);
    await command.uninstall();
    expect(command.state, '');
    expect(File('${a.path}/playdown').existsSync(), isFalse);
    // One that is not ours stays as it is.
    File('${a.path}/playdown').writeAsStringSync('theirs');
    await expectLater(command.install(), throwsA(isA<Refused>()));
    await command.uninstall();
    expect(File('${a.path}/playdown').readAsStringSync(), 'theirs');
  });
}
