// Playdown goes on when its windows are closed or the app is killed.
//
//   PLAYDOWN_DEMO_ENGINE=<playdown-engine> tool/check.sh engine test/engine

import 'dart:io' hide Process;
import 'dart:io' as io show Process;

import 'package:flutter_test/flutter_test.dart';
import 'package:playdown_desktop/data/models.dart';
import 'package:playdown_desktop/dialogs/dialogs.dart' show QuitSettings;
import 'package:playdown_desktop/engine/at_login.dart';
import 'package:playdown_desktop/engine/engine.dart';
import 'package:playdown_desktop/shell/app.dart';
import 'package:playdown_desktop/state/settings.dart';
import 'package:playdown_desktop/state/terminals.dart';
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

  test('an engine of before an update: goes when nothing is open in it', () async {
    final demo = await Demo.start(real: true);
    // The same engine as another build.
    final newer = '${demo.home.path}.of/newer';
    File(demoEngine!).copySync(newer);
    final signed = io.Process.runSync('codesign', ['--force', '--sign', '-', '--identifier', 'newer', newer]);
    expect(signed.exitCode, 0, reason: '${signed.stderr}');
    final script = File('${demo.home.path}.of/newer.sh')
      ..writeAsStringSync(File('${demo.home.path}/start.sh').readAsStringSync().replaceAll(demoEngine!, newer));
    io.Process.runSync('chmod', ['+x', script.path]);

    final before = demo.deps.read<LocalEngine>(), first = demo.deps.read<EngineCubit>();
    expect(first.isOld, isFalse);
    final ws = await before.workspace(Place('mac', demo.person.path));
    final term = await before.call<Map<String, dynamic>>('term_open', {'ws': ws});

    final deps = desktopDeps(engineSetups(EngineProgram(script.path, demo.home.path)));
    final engine = deps.read<EngineCubit>(), said = <EngineState>[], sub = engine.stream.listen(said.add);
    startWithEngine(deps);
    await until(() => engine.state == EngineState.updateWaiting, 'the update that waits');
    expect(engine.isOld, isTrue);
    engine.dismiss();
    expect((engine.state, engine.isOld), (EngineState.ready, true));

    final local = deps.read<LocalEngine>();
    Future<Object?> build() async => (await local.call<Map<String, dynamic>>('engine_status'))['build'];
    final old = await build();
    deps.read<TerminalsCubit>().end('${term['id']}');
    await until(() => engine.state == EngineState.starting, 'the change');
    await until(() => engine.state == EngineState.ready, 'the new one');
    expect((engine.isOld, await build() == old), (false, false));
    expect(said, isNot(contains(EngineState.restarted)));
    expect(said, isNot(contains(EngineState.stopped)));
    await sub.cancel();
    await engine.goodbye(keep: false);
    await deps.close();
    await demo.end();
  });
}
