// A newer Playdown on the engine itself. GitHub, `open` and both apps are made
// up, but the engine is really in one of them.
//
//   PLAYDOWN_DEMO_ENGINE=<playdown-engine> tool/check.sh engine test/engine

import 'dart:convert';
import 'dart:io' hide Process;
import 'dart:io' as io show Process;

import 'package:flutter_test/flutter_test.dart';
import 'package:playdown_desktop/engine/engine.dart' show LocalEngine;
import 'package:playdown_desktop/engine/tools.dart' show LiveUpdates;
import 'package:playdown_desktop/state/tools.dart';
import 'package:playdown_desktop/state/work.dart';

import 'demo.dart';

void _run(String program, List<String> args) {
  final done = io.Process.runSync(program, args);
  if (done.exitCode != 0) fail('$program $args: ${done.stderr}');
}

/// Playdown.app in [folder] with the engine that is tested.
String _app(String folder, String version) {
  final app = '$folder/Playdown.app';
  Directory('$app/Contents/MacOS').createSync(recursive: true);
  File(demoEngine!).copySync('$app/Contents/MacOS/playdown-engine');
  File('$app/Contents/Info.plist').writeAsStringSync('''
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>playdown-engine</string>
<key>CFBundleIdentifier</key><string>app.playdown.test</string>
<key>CFBundleShortVersionString</key><string>$version</string>
</dict></plist>
''');
  _run('codesign', ['--force', '--sign', '-', app]);
  return app;
}

void main() {
  test('versions are compared as numbers', () {
    expect((LiveUpdates.isNewer('1.10.0', '1.9.2'), LiveUpdates.isNewer('0.41.1', '1.0.0')), (true, false));
    expect((LiveUpdates.isNewer('2', '2.0.0'), LiveUpdates.isNewer('2.0.1-a', '2.0')), (false, true));
  });

  if (demoEngine == null) return test('an update', () {}, skip: 'PLAYDOWN_DEMO_ENGINE is not set');

  test('found, put in place, and the app opens again with it', () async {
    final dir = Directory('/tmp').createTempSync('pd-u'), at = dir.resolveSymbolicLinksSync();
    HttpOverrides.global = null;
    final github = await HttpServer.bind('127.0.0.1', 0), web = 'http://127.0.0.1:${github.port}';
    addTearDown(() async {
      await github.close(force: true);
      dir.deleteSync(recursive: true);
    });
    final old = _app('$at/Applications', '1.0.0');
    _app('$at/new', '9.9.9');
    final packed = File('$at/new.tar');
    _run('tar', ['-cf', packed.path, '-C', '$at/new', 'Playdown.app']);
    final sum = '${io.Process.runSync('shasum', ['-a', '256', packed.path]).stdout}'.split(' ').first;
    github.listen((ask) async {
      if (ask.uri.path == '/file') {
        ask.response.contentLength = packed.lengthSync();
        await ask.response.addStream(packed.openRead());
      } else {
        ask.response.write(
          jsonEncode({
            'tag_name': 'v9.9.9',
            'assets': [
              {
                'name': 'Playdown_aarch64.app.tar.gz',
                'size': packed.lengthSync(),
                'digest': 'sha256:$sum',
                'browser_download_url': '$web/file',
              },
            ],
          }),
        );
      }
      await ask.response.close();
    });
    final opens = File('$at/opens')..writeAsStringSync('#!/bin/sh\necho "\$*" > "\$0.with"\n');
    _run('chmod', ['+x', opens.path]);

    final demo = await Demo.start(
      real: true,
      program: '$old/Contents/MacOS/playdown-engine',
      env: {'PLAYDOWN_ENGINE_UPDATES': web, 'PLAYDOWN_ENGINE_OPEN': opens.path},
    );
    final updates = demo.deps.read<UpdatesCubit>(), engine = demo.deps.read<EngineCubit>();
    String version() => File('$old/Contents/Info.plist').readAsStringSync();
    await updates.check();
    expect((updates.state.step, updates.state.latest, updates.state.byHand), (UpdateStep.found, '9.9.9', false));
    await updates.install();
    expect((updates.state.step, version().contains('9.9.9')), (UpdateStep.ready, true));
    // Looked again before the restart: it still waits for that.
    await updates.check();
    expect((updates.state.step, engine.state, engine.isOld), (UpdateStep.ready, EngineState.ready, false));
    expect(await updates.restart(), isNull);
    await until(() => engine.state == EngineState.stopped, 'the end of the engine');
    // It waits for the app that asked, which is this test: so nothing is opened.
    expect(File('${opens.path}.with').existsSync(), isFalse);
    await demo.end();
  });

  test('an app that cannot be replaced: compared by its own version, and fetched by hand', () async {
    final dir = Directory('/tmp').createTempSync('pd-u'), at = dir.resolveSymbolicLinksSync();
    HttpOverrides.global = null;
    var latest = '0.41.1';
    final github = await HttpServer.bind('127.0.0.1', 0), web = 'http://127.0.0.1:${github.port}';
    github.listen((ask) {
      ask.response
        ..write(
          jsonEncode({
            'tag_name': 'v$latest',
            'assets': [
              {
                'name': 'Playdown_aarch64.app.tar.gz',
                'size': 1000,
                'digest': 'sha256:${'0' * 64}',
                'browser_download_url': '$web/file',
              },
            ],
          }),
        )
        ..close();
    });
    final app = _app('$at/Applications', '1.0.0');
    _run('chmod', ['555', '$at/Applications']);
    addTearDown(() async {
      await github.close(force: true);
      _run('chmod', ['755', '$at/Applications']);
      dir.deleteSync(recursive: true);
    });
    final demo = await Demo.start(
      real: true,
      program: '$app/Contents/MacOS/playdown-engine',
      env: {'PLAYDOWN_ENGINE_UPDATES': web},
    );
    addTearDown(demo.end);
    final updates = demo.deps.read<UpdatesCubit>();
    // Of the Playdown before 2.0: newer than the engine's 0.1.0, not than the app.
    final said = await demo.deps.read<LocalEngine>().call<Map<String, dynamic>>('app_update_check');
    expect((said['way'], said['newer']), ('page', false));
    await updates.check();
    expect(updates.state.step, UpdateStep.none);
    latest = '9.9.9';
    await updates.check();
    expect((updates.state.step, updates.state.latest, updates.state.byHand), (UpdateStep.found, '9.9.9', true));
  });
}
