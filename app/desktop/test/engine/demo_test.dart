// The app's data layer against a real engine in demo mode, over its socket.
// Left out unless PLAYDOWN_DEMO_ENGINE names a development build of the engine
// (cargo build --features demo).

import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:playdown_desktop/data/models.dart' hide Process;
import 'package:playdown_desktop/engine/engine.dart';
import 'package:playdown_desktop/files/desk.dart';
import 'package:playdown_desktop/shell/app.dart';
import 'package:playdown_desktop/state/files.dart';
import 'package:playdown_desktop/state/terminals.dart';
import 'package:playdown_desktop/state/work.dart';
import 'package:playdown_mobile/app/di/di.dart';

final _bin = Platform.environment['PLAYDOWN_DEMO_ENGINE'];

/// Waits for [so]; the engine answers when it wants.
Future<void> until(bool Function() so, String what) async {
  for (var i = 0; i < 200; i++) {
    if (so()) return;
    await Future<void>.delayed(const Duration(milliseconds: 50));
  }
  fail('never: $what');
}

void main() {
  if (_bin == null) return test('the demo engine', () {}, skip: 'PLAYDOWN_DEMO_ENGINE is not set');

  late Directory home;
  late Deps deps;
  late SessionsCubit sessions;
  late TerminalsCubit terms;
  late FilesCubit files;
  late EngineCubit engine;
  const proj = Place('mac', '~/proj');

  setUpAll(() async {
    TestWidgetsFlutterBinding.ensureInitialized();
    HttpOverrides.global = null;
    // Short: a socket's path has 104 characters at most.
    home = Directory('/tmp').createTempSync('pd-t');
    final start = File(
      '${home.path}/start.sh',
    )..writeAsStringSync('#!/bin/zsh\nif [[ \$1 == start ]]; then exec "$_bin" "\$@" --demo; fi\nexec "$_bin" "\$@"\n');
    Process.runSync('chmod', ['+x', start.path]);
    deps = desktopDeps(engineSetups(EngineProgram(start.path, home.path)));
    startWithEngine(deps);
    sessions = deps.read<SessionsCubit>();
    terms = deps.read<TerminalsCubit>();
    files = deps.read<FilesCubit>();
    engine = deps.read<EngineCubit>();
    await until(() => engine.state == EngineState.ready, 'ready, but ${engine.state}: ${engine.trouble}');
    await until(() => sessions.state.isNotEmpty, 'sessions');
  });

  tearDownAll(() async {
    await engine.goodbye(keep: false);
    final sock = File('${home.path}/engine.sock');
    await until(() => FileSystemEntity.typeSync(sock.path) == FileSystemEntityType.notFound, 'the engine gone');
    await deps.close();
    home.deleteSync(recursive: true);
  });

  String text(String id) =>
      terms.screen(id)!.buffer.lines.toList().map((l) => l.getText().trimRight()).join('\n').trimRight();

  test('sessions, places, meters and limits', () async {
    final c1 = sessions.find(const SessionRef('mac', 'c1'))!;
    expect(c1.name, 'Fix the discount bug');
    expect(c1.place, proj);
    expect(c1.state, SessionState.ask);
    expect(c1.ask!.detail, 'cargo test --lib cart');
    await until(() => sessions.find(c1.ref)!.model.isNotEmpty, 'the model');
    expect(sessions.useOf(c1.ref).parts, isNotEmpty);
    final places = deps.read<PlacesCubit>();
    expect(places.state, contains(proj));
    expect(await places.inside('mac', '~'), containsAll(['~/proj', '~/proj2']));
    expect(await places.inside('mac', '~/proj'), contains('~/proj/src'));
    expect(await places.inside('mac', '~/not there'), isEmpty);
    await until(() => deps.read<LimitsCubit>().state.length == 2, 'limits');
    final loads = deps.read<LoadsCubit>(), stop = loads.watch('mac');
    await until(() => loads.state['mac'] != null, 'the load');
    expect(loads.state['mac']!.cpuTrend, isNotEmpty);
    stop();
  });

  test('an answer, a new agent, a fork, history', () async {
    const c1 = SessionRef('mac', 'c1');
    sessions.answer(c1, allow: true);
    await until(() => sessions.find(c1)!.state != SessionState.ask, 'the answer');
    final ref = await sessions.start(place: proj, prompt: 'Say hello');
    expect(sessions.find(ref)!.place, proj);
    sessions.rename(ref, 'My agent');
    await until(() => sessions.find(ref)!.name == 'My agent', 'the name');
    sessions.end(ref);
    await until(() => sessions.find(ref) == null, 'its end');
    // Two at once are two.
    final two = await Future.wait([sessions.start(place: proj), sessions.start(place: proj)]);
    expect(two.first, isNot(two.last));
    final history = deps.read<HistoryCubit>()..look(proj);
    await until(() => history.state.isNotEmpty, 'history');
    final past = history.state.firstWhere((h) => h.open == null);
    expect(sessions.find(await sessions.resume(past)), isNotNull);
    expect(sessions.find(await sessions.resume(past, fork: true)), isNotNull);
  });

  test('a terminal: shown, typed into, renamed, ended', () async {
    final id = await terms.open(proj);
    expect(terms.find(id)!.place, proj);
    final hide = terms.show(id);
    await until(() => text(id).contains('new terminal'), 'its screen');
    terms.screen(id)!.textInput('echo hi');
    await until(() => text(id).contains('echo hi'), 'the echo');
    hide();
    terms.rename(id, 'mine');
    await until(() => terms.find(id)!.name == 'mine', 'the name');
    terms.end(id);
    await until(() => terms.find(id) == null, 'its end');
    expect(terms.screen(id), isNull);
  });

  test('an agent goes between terminal and chat', () async {
    final id = await terms.open(proj, agent: true);
    expect(terms.find(id)!.agent, isTrue);
    final chat = await sessions.asChat(id, proj);
    expect(sessions.find(chat)!.kind, SessionKind.chat);
    final back = await sessions.asTerminal(chat);
    expect(terms.find(back!)!.agent, isTrue);
    terms.end(back);
  });

  test('files: tree, read, save, changed outside, made, moved, deleted', () async {
    final desk = FilesDesk.from(files), disk = files.diskPath(proj);
    files.of(proj);
    await until(() => files.of(proj).known, 'the tree');
    expect(files.of(proj).exists('src/list.ts'), isTrue);
    expect(files.of(proj).text('README.md'), isNull);
    await files.load(proj, 'README.md');
    final was = files.of(proj).text('README.md')!;
    expect(was, File('$disk/README.md').readAsStringSync());
    files.edit(proj, 'README.md', '$was\nmore');
    expect(await files.save(proj, 'README.md'), SaveResult.saved);
    expect(File('$disk/README.md').readAsStringSync(), '$was\nmore');
    expect(files.of(proj).isUnsaved('README.md'), isFalse);

    // Another program changes it: shown at once; with typed text it is asked.
    await Future<void>.delayed(const Duration(milliseconds: 600));
    File('$disk/README.md').writeAsStringSync('from outside');
    await until(() => files.of(proj).text('README.md') == 'from outside', 'the change');
    files.edit(proj, 'README.md', 'typed');
    File('$disk/README.md').writeAsStringSync('again from outside');
    await until(() => desk.news(proj, 'README.md') == DiskNews.changed, 'the strip');
    expect(files.of(proj).text('README.md'), 'typed');
    desk.settled(proj, 'README.md');
    expect(await files.save(proj, 'README.md'), SaveResult.saved);

    await files.load(proj, 'assets/blob.bin');
    expect(files.of(proj).facts['assets/blob.bin'], FileFact.notText);
    await files.load(proj, 'assets/logo.png');
    expect(files.of(proj).text('assets/logo.png'), startsWith('data:image/png'));

    expect(files.create(proj, 'src/new.ts', text: 'one'), isTrue);
    await until(() => File('$disk/src/new.ts').existsSync(), 'the new file');
    expect(files.move(proj, 'src/new.ts', 'docs/new.ts'), isTrue);
    await until(() => File('$disk/docs/new.ts').existsSync(), 'the moved file');
    files.delete(proj, 'docs/new.ts');
    await until(() => !File('$disk/docs/new.ts').existsSync(), 'the deleted file');
    File('$disk/made.md').writeAsStringSync('x');
    await until(() => files.of(proj).exists('made.md'), 'a file of another program');

    final lines = await files.linesWith(proj, 'listchats');
    expect(lines.map((l) => l.path), contains('src/list.ts'));
    expect(lines.firstWhere((l) => l.path == 'src/list.ts').line, 4);
  });

  test('what the engine refuses is said', () async {
    await expectLater(terms.open(const Place('mac', '/nowhere')), throwsA(isA<Refused>()));
    final said = files.troubles.stream.first;
    File('${files.diskPath(proj)}/taken').writeAsStringSync('');
    files.create(proj, 'taken');
    expect(await said, contains('exists'));
  });

  test('it crashes: started again, and the terminals too', () async {
    final before = terms.state.length, said = <EngineState>[];
    final sub = engine.stream.listen(said.add);
    final status =
        Process.runSync(
              '${home.path}/start.sh',
              ['status', '--json'],
              environment: {'PLAYDOWN_ENGINE_HOME': home.path},
            ).stdout
            as String;
    Process.killPid(int.parse(RegExp(r'"pid": ?(\d+)').firstMatch(status)![1]!), ProcessSignal.sigkill);
    await until(() => engine.state == EngineState.restarted, 'restarted, but $said');
    expect(said, contains(EngineState.reconnecting));
    await until(() => terms.state.isNotEmpty, 'terminals, of $before');
    await sub.cancel();
  });
}
