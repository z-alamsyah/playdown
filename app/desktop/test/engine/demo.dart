// A real engine in demo mode, for one test file.

import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:playdown_desktop/engine/engine.dart';
import 'package:playdown_desktop/shell/app.dart';
import 'package:playdown_desktop/state/work.dart';
import 'package:playdown_mobile/app/di/di.dart';

final demoEngine = Platform.environment['PLAYDOWN_DEMO_ENGINE'];

/// Waits for [so]; the engine answers when it wants.
Future<void> until(bool Function() so, String what) async {
  for (var i = 0; i < 200; i++) {
    if (so()) return;
    await Future<void>.delayed(const Duration(milliseconds: 50));
  }
  fail('never: $what');
}

class Demo {
  Demo._(this.home, this.deps);

  final Directory home;
  final Deps deps;

  /// [real]: the engine itself, with a shell of this Mac.
  static Future<Demo> start({String scenario = '', bool real = false, List<Setup> setups = const []}) async {
    TestWidgetsFlutterBinding.ensureInitialized();
    HttpOverrides.global = null;
    // Short: a socket's path has 104 characters at most.
    final home = Directory('/tmp').createTempSync('pd-t');
    final how = real
        ? ''
        : scenario.isEmpty
        ? '--demo'
        : '--demo --scenario $scenario';
    final start = File('${home.path}/start.sh')
      ..writeAsStringSync(
        '#!/bin/zsh\nif [[ \$1 == start ]]; then exec "$demoEngine" "\$@" $how; fi\nexec "$demoEngine" "\$@"\n',
      );
    Process.runSync('chmod', ['+x', start.path]);
    final deps = desktopDeps([...engineSetups(EngineProgram(start.path, home.path)), ...setups]);
    startWithEngine(deps);
    final engine = deps.read<EngineCubit>();
    await until(() => engine.state == EngineState.ready, 'ready, but ${engine.state}: ${engine.trouble}');
    return Demo._(home, deps);
  }

  /// Has something happen there: 'end t1 3'.
  void happens(String what) => _say('cmd', what);

  /// Has something happen in its group: 'offline'.
  void group(String what) => _say('group', what);

  void _say(String file, String what) => File('${deps.read<LocalEngine>().home}/$file').writeAsStringSync(what);

  Future<void> end() async {
    await deps.read<EngineCubit>().goodbye(keep: false);
    final sock = File('${home.path}/engine.sock');
    await until(() => FileSystemEntity.typeSync(sock.path) == FileSystemEntityType.notFound, 'the engine gone');
    await deps.close();
    home.deleteSync(recursive: true);
  }
}
