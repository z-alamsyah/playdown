// The engine itself, as far as it is there today: terminals of this Mac, in a
// folder of the test. No `claude`: a made-up command stands for the agent.
//
//   PLAYDOWN_DEMO_ENGINE=<playdown-engine> tool/check.sh engine test/engine

import 'dart:io' hide Process;
import 'dart:io' as io show Process;

import 'package:flutter_test/flutter_test.dart';
import 'package:playdown_desktop/data/caps.dart';
import 'package:playdown_desktop/data/models.dart';
import 'package:playdown_desktop/engine/engine.dart';
import 'package:playdown_desktop/settings/tools.dart' show ToolSettings;
import 'package:playdown_desktop/state/files.dart';
import 'package:playdown_desktop/state/settings.dart';
import 'package:playdown_desktop/state/terminals.dart';
import 'package:playdown_desktop/state/work.dart';
import 'package:playdown_mobile/app/di/di.dart';

import 'demo.dart';

void main() {
  if (demoEngine == null) return test('the engine itself', () {}, skip: 'PLAYDOWN_DEMO_ENGINE is not set');

  late Demo demo;
  late Deps deps;
  late TerminalsCubit terms;
  late Place shop;

  setUpAll(() async {
    demo = await Demo.start(real: true);
    deps = demo.deps;
    terms = deps.read<TerminalsCubit>();
    Directory('${demo.home.path}/web-shop/src').createSync(recursive: true);
  });
  tearDownAll(() => demo.end());

  String text(String id) => terms.screen(id)!.buffer.lines.toList().map((l) => l.getText().trimRight()).join('\n');

  test('what it can do', () {
    final caps = deps.read<Caps>();
    expect((caps.has(Cap.group), caps.has(Cap.files)), (true, true));
    // Each of these is to be looked at here once the engine has it.
    for (final c in [Cap.chat, Cap.load, Cap.limits, Cap.setup, Cap.voice]) {
      expect(caps.has(c), isFalse, reason: c.name);
    }
  });

  test('a folder is known by one name, however it was typed', () async {
    final places = deps.read<PlacesCubit>(), said = <String>[];
    final stop = deps.read<FilesCubit>().troubles.stream.listen(said.add);
    shop = await places.real(Place('mac', '${demo.home.path}/web-shop'));
    // /tmp is a link to /private/tmp.
    expect(shop.path, Directory('${demo.home.path}/web-shop').resolveSymbolicLinksSync());
    places.opened(shop);
    deps.read<FilesCubit>().of(shop);
    await Future<void>.delayed(const Duration(milliseconds: 300));
    expect(places.state.where((p) => p.name == 'web-shop'), [shop]);
    expect(said, isEmpty);
    await expectLater(places.real(Place('mac', '${demo.home.path}/nothing')), throwsA(isA<Refused>()));
    expect(await places.inside('mac', shop.path), ['${shop.path}/src']);
    await stop.cancel();
  });

  // Deleting is not tried: it goes to the real trash of whoever runs this.
  test('files: read, saved, changed outside, made, moved, searched', () async {
    final files = deps.read<FilesCubit>(), disk = files.diskPath(shop);
    File('$disk/README.md').writeAsStringSync('# Web shop');
    File('$disk/src/list.ts').writeAsStringSync('one\nconst cart = 1');
    File('$disk/blob.bin').writeAsBytesSync([1, 255, 254, 0]);
    File('$disk/large.txt').writeAsBytesSync(List.filled((16 << 20) + 1, 97));
    await until(() => files.of(shop).exists('large.txt') && files.of(shop).exists('src/list.ts'), 'the tree');
    await files.load(shop, 'README.md');
    expect(files.of(shop).text('README.md'), '# Web shop');
    files.edit(shop, 'README.md', '# Shop');
    expect(await files.save(shop, 'README.md'), SaveResult.saved);
    expect(File('$disk/README.md').readAsStringSync(), '# Shop');

    await Future<void>.delayed(const Duration(milliseconds: 600));
    File('$disk/README.md').writeAsStringSync('from outside');
    files.edit(shop, 'README.md', 'typed');
    expect(await files.save(shop, 'README.md'), SaveResult.conflict);
    expect(File('$disk/README.md').readAsStringSync(), 'from outside');

    await files.load(shop, 'blob.bin');
    await files.load(shop, 'large.txt');
    expect(files.of(shop).facts, {'blob.bin': FileFact.notText, 'large.txt': FileFact.tooLarge});

    expect(files.create(shop, 'src/new.ts', text: 'const cart = 2'), isTrue);
    await until(() => File('$disk/src/new.ts').existsSync(), 'the new file');
    await Future<void>.delayed(const Duration(milliseconds: 200));
    expect(files.move(shop, 'src/new.ts', 'moved.ts'), isTrue);
    await until(() => File('$disk/moved.ts').existsSync(), 'the moved file');
    final lines = await files.linesWith(shop, 'cart');
    expect({for (final l in lines) (l.path, l.line)}, {('moved.ts', 1), ('src/list.ts', 2)});
  });

  test('a very large folder: what is open deep inside stays open', () async {
    final files = deps.read<FilesCubit>(), said = <String>[];
    final stop = files.troubles.stream.listen(said.add);
    // 60,000 is the most the engine lists.
    Directory('${demo.home.path}/huge/a/b/d1').createSync(recursive: true);
    io.Process.runSync('zsh', [
      '-fc',
      r'cd $1/huge/a/b && (cd d1 && for i in {1..601}; do : > f$i; done) && for d in {2..100}; do cp -Rc d1 d$d; done',
      'make',
      demo.home.path,
    ]);
    final huge = await deps.read<PlacesCubit>().real(Place('mac', '${demo.home.path}/huge'));
    files.of(huge);
    await until(() => files.of(huge).known, 'the tree');
    expect(said.single, contains('very large'));
    const deep = 'a/b/d1/f1';
    expect(files.of(huge).exists(deep), isFalse);
    await files.load(huge, deep);
    expect(files.of(huge).text(deep), '');
    File('${files.diskPath(huge)}/new').writeAsStringSync('');
    await until(() => files.of(huge).exists('new'), 'the tree again');
    expect(files.of(huge).text(deep), '');
    await stop.cancel();
  }, timeout: const Timeout(Duration(minutes: 1)));

  test('one that is not there yet takes any size', () {
    terms.screen('soon')
      ?..resize(120, 60)
      ..resize(20, 3);
  });

  test('a shell of this Mac: typed into, ended', () async {
    final id = await terms.open(shop), hide = terms.show(id);
    await until(() => terms.find(id) != null, 'the terminal');
    expect(terms.find(id)!.place, shop);
    terms.run(id, r'echo sum $((40 + 2)) in $(basename $PWD)');
    await until(() => text(id).contains('sum 42 in web-shop'), 'its answer');
    hide();
    terms.end(id);
    await until(() => terms.find(id) == null, 'it gone');
  });

  test('an agent in a terminal is a session', () async {
    final sessions = deps.read<SessionsCubit>();
    deps.read<SettingsCubit>().set(ToolSettings.command, 'echo made-up agent; cat');
    await Future<void>.delayed(const Duration(milliseconds: 300));
    final id = await terms.open(shop, name: 'claude', agent: true), hide = terms.show(id);
    final ref = await sessions.start(place: shop, kind: SessionKind.terminal, terminal: id);
    final s = sessions.find(ref)!;
    expect((s.kind, s.place, s.terminal), (SessionKind.terminal, shop, id));
    expect(terms.find(id)!.name, 'claude');
    await until(() => text(id).contains('made-up agent'), 'the agent');
    hide();
    terms.end(id);
    await until(() => sessions.find(ref) == null, 'the session gone');
  });

  test('it goes on without the app, terminals and all', () async {
    final id = await terms.open(shop), hide = terms.show(id), engine = deps.read<EngineCubit>();
    terms.run(id, 'echo before');
    await until(() => text(id).contains('\nbefore'), 'the first words');
    await engine.goodbye(keep: true);
    deps.read<LocalEngine>().link.disconnect();
    await Future<void>.delayed(const Duration(milliseconds: 500));
    engine.start();
    await until(() => engine.state == EngineState.ready && terms.find(id) != null, 'back');
    terms.run(id, 'echo after');
    await until(() => text(id).contains('\nafter'), 'the same shell');
    expect(text(id), contains('\nbefore'));
    hide();
  });
}
