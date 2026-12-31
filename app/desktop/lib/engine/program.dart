// The engine as a program: which one, how it is started, and the socket it
// answers on (contract/CONTRACT.md, K7).
//
// PLAYDOWN_ENGINE_BIN names the program, else it is the one inside the app.
// PLAYDOWN_ENGINE_HOME is the folder of its data, else the engine says which: it
// goes with its version (from 2.0.0 on the place of the old one). A script that adds --demo
// makes it the demo mode: nothing here knows the difference.

import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:playdown_mobile/data/link/link.dart';

import '../state/sources.dart' show Refused, withSample;

class EngineProgram {
  const EngineProgram(this.bin, this.home);

  /// Null: there is none, and a development build shows the sample. A release
  /// has no sample: it says that its engine is missing.
  static EngineProgram? find([Map<String, String>? env]) {
    env ??= Platform.environment;
    final named = env['PLAYDOWN_ENGINE_BIN'];
    final inside = '${File(Platform.resolvedExecutable).parent.path}/playdown-engine';
    final bin = named != null && named.isNotEmpty ? named : inside;
    if (bin == inside && withSample && !File(inside).existsSync()) return null;
    final home = env['PLAYDOWN_ENGINE_HOME'];
    return EngineProgram(bin, home != null && home.isNotEmpty ? home : _home(bin, env));
  }

  /// A few milliseconds, also while none runs.
  static String _home(String bin, Map<String, String> env) {
    try {
      final said = Process.runSync(bin, ['status', '--json'], environment: env, includeParentEnvironment: false);
      if (jsonDecode('${said.stdout}') case {'sock': final String sock}) return File(sock).parent.path;
    } catch (_) {
      // Missing or broken: starting it says so.
    }
    return '${env['HOME']}/.playdown-next';
  }

  final String bin, home;
  String get socket => '$home/engine.sock';

  /// Starts it unless it runs, and returns when its socket is ready. It goes on
  /// without this app; it ends when the app says goodbye, or a minute after
  /// the app is gone.
  Future<void> start() => _run(['start', '--hold'], const Duration(seconds: 20));

  /// Tells two of the same version apart; '' when it does not say.
  Future<String> build() async {
    final said = await _run(['--version'], const Duration(seconds: 5));
    return RegExp(r'\((\w+)\)').firstMatch(said)?[1] ?? '';
  }

  /// Waits until none runs any more.
  Future<void> ended() async {
    for (var i = 0; i < 200 && FileSystemEntity.typeSync(socket) != FileSystemEntityType.notFound; i++) {
      await Future<void>.delayed(const Duration(milliseconds: 50));
    }
  }

  Future<String> log([int lines = 200]) => _run(['logs', '--lines', '$lines'], const Duration(seconds: 5));

  Future<String> _run(List<String> args, Duration within) async {
    final Process p;
    try {
      p = await Process.start(bin, args, environment: {'PLAYDOWN_ENGINE_HOME': home});
    } on ProcessException catch (e) {
      throw Refused('${e.message}: $bin');
    }
    final out = StringBuffer(), err = StringBuffer();
    // The engine it starts may keep the pipes open, so the end is the exit code.
    final subs = [
      p.stdout.transform(systemEncoding.decoder).listen(out.write),
      p.stderr.transform(systemEncoding.decoder).listen(err.write),
    ];
    try {
      final code = await p.exitCode.timeout(within);
      await Future<void>.delayed(const Duration(milliseconds: 20));
      if (code == 0) return '$out';
      throw Refused('$err'.trim().isEmpty ? 'It ended with exit code $code.' : '$err'.trim().split('\n').last);
    } on TimeoutException {
      p.kill();
      throw Refused('It did not answer within ${within.inSeconds} seconds.');
    } finally {
      for (final s in subs) {
        unawaited(s.cancel());
      }
    }
  }
}

/// The phone's link opens this instead of a network address.
SocketOpener unixSocket(String path) => (target, addr, {required timeout, required onText, required onClosed}) async {
  final client = HttpClient()
    ..connectionFactory = (_, _, _) => Socket.startConnect(InternetAddress(path, type: InternetAddressType.unix), 0);
  final WebSocket ws;
  try {
    ws = await WebSocket.connect(
      'ws://localhost/ws?engine=1',
      customClient: client,
      compression: CompressionOptions.compressionOff,
    ).timeout(timeout);
  } catch (e) {
    client.close(force: true);
    throw LinkError('$e');
  }
  final sub = ws.listen(
    (m) => m is String ? onText(m) : null,
    onError: (_) {},
    onDone: () {
      client.close(force: true);
      onClosed();
    },
  )..pause();
  // The hello can be here already. Who hears it asks something back, and that
  // needs the socket: it has it after this turn.
  Timer.run(sub.resume);
  return _Unix(ws);
};

class _Unix implements LinkSocket {
  _Unix(this._ws);

  final WebSocket _ws;

  @override
  void send(String text) {
    if (_ws.readyState == WebSocket.open) _ws.add(text);
  }

  @override
  void close() => unawaited(_ws.close());
}
