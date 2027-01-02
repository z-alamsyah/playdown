// The menu of the icon in the menu bar (macos/MenuBar), on a real engine in demo
// mode. The icon is there while this runs. Left out without PLAYDOWN_DEMO_ENGINE.

import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:io' as io show Process;

import 'package:flutter_test/flutter_test.dart';
import 'package:playdown_desktop/devices/device_state.dart';
import 'package:playdown_desktop/state/access.dart';
import 'package:playdown_desktop/state/settings.dart';
import 'package:playdown_desktop/state/work.dart';

import 'demo.dart';

const _build = 'macos/MenuBar/build.sh';

typedef _Item = Map<String, dynamic>;

/// The icon with test/engine/menu_bar/main.swift in the place of its own.
class _Icon {
  _Icon._(this._it, this._said, this._named);

  final io.Process _it;

  /// What each icon of this engine was started with.
  final String _named;
  final StreamIterator<String> _said;

  static Future<_Icon> start(Directory app, Demo demo) async {
    final dir = Directory.systemTemp.createTempSync('pd-bar');
    final settings = File('${dir.path}/settings.json')
      // The Mac would ask the person about notifications.
      ..writeAsStringSync('{"set.notify.ask": false, "set.notify.done": false}');
    final it = await io.Process.start('${app.path}/Helpers/PlaydownMenuBar.app/Contents/MacOS/playdown-menubar', [
      '${demo.home.path}/engine.sock',
      settings.path,
    ]);
    final socket = '${demo.home.path}/engine.sock';
    addTearDown(() async {
      it.kill();
      await it.exitCode;
      dir.deleteSync(recursive: true);
      // The lock of MenuBar.swift.
      final lock = File('${Directory.systemTemp.path}/playdown-menubar${socket.replaceAll('/', '-')}.lock');
      if (lock.existsSync()) lock.deleteSync();
    });
    unawaited(it.stderr.drain<void>());
    return _Icon._(it, StreamIterator(it.stdout.transform(utf8.decoder).transform(const LineSplitter())), socket);
  }

  /// The processes with that name.
  Future<List<int>> all() async {
    final found = await io.Process.run('pgrep', ['-f', 'playdown-menubar $_named']);
    return [for (final line in const LineSplitter().convert(found.stdout as String)) int.parse(line)];
  }

  /// Ends this one. The process that is there instead.
  Future<int> handOver() async {
    _it.stdin.writeln('hand over');
    expect(await _it.exitCode.timeout(const Duration(seconds: 20)), 0);
    final now = await all();
    expect(now, [isNot(_it.pid)]);
    return now.single;
  }

  Future<List<_Item>> _ask(String line) async {
    _it.stdin.writeln(line);
    final all = <_Item>[];
    while (await _said.moveNext() && _said.current.isNotEmpty) {
      all.add(jsonDecode(_said.current) as _Item);
    }
    return all;
  }

  Future<List<_Item>> menu() => _ask('menu');

  /// Without the lines between its parts.
  Future<List<String>> names() async => [for (final i in await menu()) ?i['name'] as String?];

  Future<void> click(String name) async => expect(await _ask('click $name'), isEmpty, reason: 'no $name');

  Future<void> until(FutureOr<bool> Function(List<String> names) so, String what) async {
    for (var i = 0; i < 200; i++) {
      if (await so(await names())) return;
      await Future<void>.delayed(const Duration(milliseconds: 50));
    }
    fail('never: $what, but ${await names()}');
  }

  /// What is ticked in 'Keep this Mac awake'.
  Future<List<String>> awake() async {
    final item = (await menu()).firstWhere((i) => i['name'] == 'Keep this Mac awake');
    final on = [
      for (final i in (item['menu'] as List).cast<_Item>())
        if (i['on'] == true) i['name'] as String,
    ];
    expect(item['on'], on.first != 'Off');
    return on;
  }
}

void main() {
  final skip = demoEngine == null
      ? 'PLAYDOWN_DEMO_ENGINE is not set'
      : (File(_build).existsSync() ? null : 'no $_build in this copy');
  if (skip != null) return test('the menu of the icon', () {}, skip: skip);

  final app = Directory.systemTemp.createTempSync('pd-bar');
  setUpAll(() async {
    final made = await io.Process.run('sh', [_build, app.path, 'test/engine/menu_bar/main.swift']);
    expect(made.exitCode, 0, reason: '${made.stderr}');
  });
  tearDownAll(() => app.deleteSync(recursive: true));

  Future<(_Icon, Demo)> start([String scenario = '']) async {
    final demo = await Demo.start(scenario: scenario);
    addTearDown(demo.end);
    final icon = await _Icon.start(app, demo);
    await icon.until((n) => !n.first.startsWith('0 '), 'the engine');
    return (icon, demo);
  }

  test('devices and keep awake, the same as in the app', () async {
    final (icon, demo) = await start();
    final settings = demo.deps.read<SettingsCubit>(), access = demo.deps.read<AccessCubit>();
    await icon.until((n) => n.contains('Remote access is off') && n.contains('Keep this Mac awake'), 'all of it');
    expect((await icon.names()).sublist(1), [
      'Open Playdown',
      'Online devices',
      'Remote access is off',
      'Keep this Mac awake',
      'Stop engine',
    ]);

    settings.set(DeviceSettings.remote, true);
    await icon.until((n) => n.contains('None') && !n.contains('Remote access is off'), 'remote access');
    await access.open();
    await until(() => access.state.asking != null, 'the phone');
    final name = access.state.asking!.name;
    await access.answer(access.state.asking!, yes: true);
    await icon.until((n) => n.contains(name) && !n.contains('None'), 'the phone');
    settings.set(DeviceSettings.remote, false);
    await icon.until((n) => n.contains('Remote access is off') && !n.contains(name), 'only who is online');

    expect(await icon.awake(), ['Off']);
    await icon.click('Until I turn it off');
    await until(() => settings.get(Settings.awake) == AwakePick.always, 'it in the app');
    await icon.click('Keep the screen on too');
    await until(() => settings.get(Settings.awakeScreen), 'the screen in the app');
    expect(await icon.awake(), ['Until I turn it off', 'Keep the screen on too']);
    settings.set(Settings.awake, AwakePick.hours2);
    await icon.until((_) async => (await icon.awake()).first.startsWith('For 2 hours · until '), 'it from the app');
    await icon.click('Keep the screen on too');
    await icon.click('Off');
    await until(() => settings.get(Settings.awake) == AwakePick.off, 'it off in the app');
    expect(await icon.awake(), ['Off']);
  });

  test('a Master has its computers', () async {
    final (icon, _) = await start('group');
    await icon.until((n) => n.contains('Linux server\tOnline'), 'the server');
    expect(await icon.names(), containsAllInOrder(['Master of 1 computer', 'Linux server\tOnline', 'Online devices']));
  });

  test('a Member has its Master, and no devices', () async {
    final (icon, _) = await start('master-off');
    await icon.until((n) => n.contains('Member of Mac mini\tOffline'), 'the Master');
    expect(await icon.names(), isNot(contains('Online devices')));
  });

  test('another one takes its place, and ends with the engine', () async {
    final (icon, demo) = await start();
    final other = await icon.handOver();
    addTearDown(() => io.Process.killPid(other));
    await demo.deps.read<EngineCubit>().goodbye(keep: false);
    for (var i = 0; i < 300 && (await icon.all()).isNotEmpty; i++) {
      await Future<void>.delayed(const Duration(milliseconds: 50));
    }
    expect(await icon.all(), isEmpty);
  });

  test('an engine without all that', () async {
    final (icon, _) = await start('few-caps');
    expect((await icon.names()).sublist(1), ['Open Playdown', 'Stop engine']);
  });
}
