// Playdown goes on when its windows are closed or the app is killed.
//
//   PLAYDOWN_DEMO_ENGINE=<playdown-engine> tool/check.sh engine test/engine

import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:playdown_desktop/dialogs/dialogs.dart' show QuitSettings;
import 'package:playdown_desktop/engine/at_login.dart';
import 'package:playdown_desktop/engine/engine.dart';
import 'package:playdown_desktop/state/settings.dart';
import 'package:playdown_desktop/state/windows.dart';
import 'package:playdown_desktop/state/work.dart';
import 'package:playdown_mobile/app/di/di.dart';

import 'demo.dart';

class _Mac extends NativeWindows {
  final shown = <String>[];
  @override
  Future<void> menuBar(List<String> args) async => shown.add(args.first);
}

void main() {
  if (demoEngine == null) return test('in the background', () {}, skip: 'PLAYDOWN_DEMO_ENGINE is not set');

  // As the installed app starts; the other tests have no icon at login.
  test('with an icon at login: it starts, and takes away one that is not wanted', () async {
    final dir = Directory.systemTemp.createTempSync('pd-icon');
    addTearDown(() => dir.deleteSync(recursive: true));
    final file = File('${dir.path}/icon.plist')..writeAsStringSync('of before');
    final demo = await Demo.start(icon: IconAtLogin(file, '/none'), setups: [put<NativeWindows>(_Mac())]);
    await until(() => !file.existsSync(), 'the old one gone');
    await demo.end();
  });

  test('the engine goes on after a goodbye, until it is told to stop', () async {
    final mac = _Mac(), demo = await Demo.start(setups: [put<NativeWindows>(mac)]);
    final engine = demo.deps.read<EngineCubit>(), local = demo.deps.read<LocalEngine>();
    final socket = '${demo.home.path}/engine.sock';
    await until(() => mac.shown.isNotEmpty, 'the icon');
    expect(mac.shown.toSet(), {socket});

    bool runs() => FileSystemEntity.typeSync(socket) != FileSystemEntityType.notFound;
    final before = await local.call<Map<String, dynamic>>('engine_status');

    await engine.goodbye(keep: true);
    local.link.disconnect();
    await Future<void>.delayed(const Duration(seconds: 1));
    expect(runs(), isTrue);

    // Opened again: the same engine, not a new one.
    engine.start();
    await until(() => engine.state == EngineState.ready, 'ready again');
    expect((await local.call<Map<String, dynamic>>('engine_status'))['started'], before['started']);

    // Switched off, no icon is asked for; on again, it is.
    final settings = demo.deps.read<SettingsCubit>();
    settings.set(QuitSettings.background, false);
    await Future<void>.delayed(const Duration(milliseconds: 300));
    final n = mac.shown.length;
    settings.set(QuitSettings.background, true);
    await until(() => mac.shown.length > n, 'the icon again');
    await demo.end();
  });
}
