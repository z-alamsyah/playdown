// A real engine in demo mode, for one test file.

import 'dart:io';
import 'dart:io' as io show Process;

import 'package:flutter_test/flutter_test.dart';
import 'package:playdown_desktop/engine/at_login.dart';
import 'package:playdown_desktop/engine/engine.dart';
import 'package:playdown_desktop/shell/app.dart';
import 'package:playdown_desktop/state/work.dart';
import 'package:playdown_mobile/app/di/di.dart';

final demoEngine = Platform.environment['PLAYDOWN_DEMO_ENGINE'];

/// The made-up Claude Code of the engine's own tests, engine/tests/claude.py.
final madeUpClaude = Platform.environment['PLAYDOWN_TEST_CLAUDE'];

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

  /// [real]: the engine itself, with a shell of this Mac and a home folder of the
  /// test: `claude` there is made up, and so is Tailscale. [rest]: how long one
  /// has nothing to do before it is ended. [program]: another one than
  /// [demoEngine], with [env].
  static Future<Demo> start({
    String scenario = '',
    bool real = false,
    Duration? rest,
    IconAtLogin? icon,
    List<Setup> setups = const [],
    String claudeIn = '.local/bin',
    String? program,
    Map<String, String> env = const {},
  }) async {
    final bin = program ?? demoEngine;
    if (real && madeUpClaude == null) fail('PLAYDOWN_TEST_CLAUDE is not set: <playdown repo>/engine/tests/claude.py');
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
        '#!/bin/zsh\n${real ? await _person(home, claudeIn) : ''}${[for (final e in env.entries) 'export ${e.key}=${e.value}\n'].join()}${rest == null ? '' : 'export PLAYDOWN_ENGINE_REST_MS=${rest.inMilliseconds}\n'}if [[ \$1 == start ]]; then exec "$bin" "\$@" $how; fi\nexec "$bin" "\$@"\n',
      );
    Process.runSync('chmod', ['+x', start.path]);
    final deps = desktopDeps([...engineSetups(EngineProgram(start.path, home.path), icon: icon), ...setups]);
    startWithEngine(deps);
    final engine = deps.read<EngineCubit>();
    await until(() => engine.state == EngineState.ready, 'ready, but ${engine.state}: ${engine.trouble}');
    return Demo._(home, deps);
  }

  /// The home folder of a [real] one. Beside [home]: the engine takes no folder
  /// with things of others in it.
  Directory get person => Directory('${home.path}.of/person');

  /// Makes it, and says how the engine gets it. The engine of `--features demo`
  /// takes the made-up Tailscale; two of them on this Mac can be a group.
  static Future<String> _person(Directory home, String claudeIn) async {
    final person = '${home.path}.of/person', net = '${home.path}.of/net';
    void program(String path, String text) {
      File(path)
        ..createSync(recursive: true)
        ..writeAsStringSync('#!/bin/sh\n$text');
      io.Process.runSync('chmod', ['+x', path]);
    }

    // The real one writes its files without spaces, and the engine reads them so.
    program('$person/$claudeIn/claude', '''
exec /usr/bin/python3 -c 'import functools, json, runpy, sys
json.dumps = functools.partial(json.dumps, separators=(",", ":"))
sys.argv = sys.argv[1:]
runpy.run_path(sys.argv[0], run_name="__main__")' "$madeUpClaude" "\$@"
''');
    File('$person/.zprofile').writeAsStringSync('export PATH=~/$claudeIn:\$PATH\n');
    // One that works: the engine knows it by the name of the program.
    Link('$person/claude').createSync('/bin/sh');
    File('$person/agent').writeAsStringSync('sh ~/meter < ~/said\necho made-up agent\nsleep 600\n');
    File('$net/addresses')
      ..createSync(recursive: true)
      ..writeAsStringSync('127.0.0.1\n');
    program('$net/tailscale', r'''
case "$*" in
'status --json') echo '{"BackendState":"Running","CertDomains":["mac.example.ts.net"],"TailscaleIPs":["127.0.0.1"]}' ;;
'serve status --json') echo '{}' ;;
*) exit 1 ;;
esac
''');
    final free = await ServerSocket.bind('127.0.0.1', 0), port = free.port;
    await free.close();
    // Nobody listens at that address: GitHub is not asked by a test.
    return 'export PLAYDOWN_ENGINE_UPDATES=http://127.0.0.1:9 PLAYDOWN_ENGINE_OPEN=/usr/bin/false\n'
        'export SHELL=/bin/zsh HOME=$person PLAYDOWN_ENGINE_TAILNET=$net PLAYDOWN_ENGINE_PORT=$port\n'
        'unset CLAUDE_CONFIG_DIR CODEX_HOME\n';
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
    for (final folder in [home, if (person.existsSync()) person.parent]) {
      // A program that the engine asked something may still write its last there.
      Object? left;
      await until(() {
        try {
          folder.deleteSync(recursive: true);
          return true;
        } on FileSystemException catch (e) {
          left = e;
          return !folder.existsSync();
        }
      }, '${folder.path} gone: $left');
    }
  }
}
