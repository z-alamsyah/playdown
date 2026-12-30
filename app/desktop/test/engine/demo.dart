// A real engine in demo mode, for one test file.

import 'dart:io';
import 'dart:io' as io show Process;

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

  /// [real]: the engine itself, with a shell of this Mac and a home folder of the
  /// test: `claude` there is made up, and so is Tailscale.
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
        '#!/bin/zsh\n${real ? await _person(home) : ''}if [[ \$1 == start ]]; then exec "$demoEngine" "\$@" $how; fi\nexec "$demoEngine" "\$@"\n',
      );
    Process.runSync('chmod', ['+x', start.path]);
    final deps = desktopDeps([...engineSetups(EngineProgram(start.path, home.path)), ...setups]);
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
  static Future<String> _person(Directory home) async {
    final person = '${home.path}.of/person', net = '${home.path}.of/net';
    void program(String path, String text) {
      File(path)
        ..createSync(recursive: true)
        ..writeAsStringSync('#!/bin/sh\n$text');
      io.Process.runSync('chmod', ['+x', path]);
    }

    program('$person/.local/bin/claude', r'''
[ "$*" = "auth status --json" ] && echo '{"loggedIn":true,"email":"me@example.com","subscriptionType":"max"}' 
''');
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
    return 'export HOME=$person PLAYDOWN_ENGINE_TAILNET=$net PLAYDOWN_ENGINE_PORT=$port\n'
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
    home.deleteSync(recursive: true);
    if (person.existsSync()) person.parent.deleteSync(recursive: true);
  }
}
