// The engine itself, as far as it is there today, in a folder of the test. No
// `claude`: a made-up one stands for it. Chats are in chat_test.dart.
//
//   PLAYDOWN_DEMO_ENGINE=<playdown-engine> tool/check.sh engine test/engine

import 'dart:async';
import 'dart:convert';
import 'dart:io' hide Process;
import 'dart:io' as io show Platform, Process;
import 'dart:typed_data';

import 'package:flutter/foundation.dart' show listEquals;
import 'package:flutter_test/flutter_test.dart';
import 'package:playdown_desktop/data/caps.dart';
import 'package:playdown_desktop/data/models.dart';
import 'package:playdown_desktop/engine/engine.dart';
import 'package:playdown_desktop/settings/tools.dart' show ToolSettings;
import 'package:playdown_desktop/devices/device_state.dart';
import 'package:playdown_desktop/state/access.dart';
import 'package:playdown_desktop/state/accounts.dart';
import 'package:playdown_desktop/state/files.dart';
import 'package:playdown_desktop/state/settings.dart';
import 'package:playdown_desktop/state/setup.dart';
import 'package:playdown_desktop/state/terminals.dart';
import 'package:playdown_desktop/state/tools.dart';
import 'package:playdown_desktop/state/work.dart';
import 'package:playdown_mobile/app/di/di.dart';
import 'package:playdown_mobile/data/cubits.dart' show ChatViewCubit;
import 'package:playdown_mobile/data/sync/models.dart' show Json;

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
    for (final c in Cap.values) {
      expect(caps.has(c), isTrue, reason: c.name);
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
    final found = await files.linesWith(shop, r'\b(?:cart = [1])\b$', regex: true);
    expect([for (final l in found) (l.path, l.line)], [('src/list.ts', 2)]);
    final no = throwsA(isA<Refused>().having((e) => e.words, 'words', contains('look-around')));
    await expectLater(files.linesWith(shop, 'a(?=b)', regex: true), no);

    // Copied as it is; a name that is taken gets a number.
    expect(await files.copyInto(shop, 'blob.bin', shop, 'src'), 'src/blob.bin');
    expect(await files.copyInto(shop, 'blob.bin', shop, 'src'), 'src/blob (1).bin');
    expect(File('$disk/src/blob (1).bin').readAsBytesSync(), [1, 255, 254, 0]);
    expect(files.of(shop).exists('src/blob (1).bin'), isTrue);
    // As it comes from Finder.
    final own = File('${demo.home.path}/A plan +1.md')..writeAsStringSync('Plan');
    expect(await files.copyInto(const Place('mac', '~'), own.path, shop, ''), 'A plan +1.md');
    expect((await files.lookUp(const Place('mac', '~'), '$disk/src'))!.isFolder, isTrue);
    await expectLater(files.copyInto(shop, 'nothing', shop, ''), throwsA(isA<Refused>()));
  });

  test('an HTML page gets the files beside it, and nothing else', () async {
    final files = deps.read<FilesCubit>(), disk = files.diskPath(shop);
    File('$disk/site/css/look.css')
      ..createSync(recursive: true)
      ..writeAsStringSync('p{}');
    File('$disk/site/index.html').writeAsStringSync('<link rel=stylesheet href=css/look.css>');
    final css = await files.partOf(shop, 'site/index.html', 'css/look.css');
    expect((css!.mime, utf8.decode(base64Decode(css.base64))), ('text/css', 'p{}'));
    expect(await files.partOf(shop, 'site/index.html', '../README.md'), isNull);
    expect(await files.partOf(shop, 'site/index.html', 'gone.css'), isNull);
    // Once the folder is watched for what was made just now.
    final touched = <(Place, String)>[], stop = files.touched.stream.listen(touched.add);
    await Future<void>.delayed(const Duration(milliseconds: 600));
    File('$disk/site/css/look.css').writeAsStringSync('b{}');
    await until(() => touched.contains((shop, 'site/css/look.css')), 'the change of the style sheet');
    await stop.cancel();
  });

  // Nothing is deleted here: that goes to the real trash.
  test('skills and rules of the agents, and back to before a change', () async {
    final setup = deps.read<SetupCubit>(), files = deps.read<FilesCubit>(), home = demo.person.path;
    File put(String path, String text) => File('$home/$path')
      ..createSync(recursive: true)
      ..writeAsStringSync(text);
    put('.agents/skills/tidy/SKILL.md', '---\nname: tidy\ndescription: Tidies up\n---\nDo it.\n');
    final rules = put('.claude/CLAUDE.md', '# Mine\n\n## Style\n\nPlain words.\n');
    Directory('$home/.codex').createSync();
    await setup.look(project: false);
    SetupRow row(String name) => setup.state.rows.firstWhere((r) => r.name == name);
    final claude = setup.state.agents.firstWhere((a) => a.id == 'claude');
    expect((setup.state.trouble, setup.state.keepsBackups, setup.state.backups.length), ('', true, 0));
    expect((row('tidy').marks['claude'], row('tidy').marks['codex']), (SetupMark.off, SetupMark.on));

    await setup.apply(await setup.plan(GiveTo(row('tidy'), claude, on: true)));
    expect((row('tidy').marks['claude'], Link('$home/.claude/skills/tidy').existsSync()), (SetupMark.on, true));

    await setup.apply(await setup.plan(PutRule('Style', 'Short words.', const ['claude', 'codex'], row('Style'))));
    expect((row('Style').text.trim(), row('Style').marks['codex']), ('Short words.', SetupMark.on));
    expect(rules.readAsStringSync(), allOf(startsWith('# Mine'), contains('Short words.')));

    // Changed by somebody else after it was planned.
    final plan = await setup.plan(PutRule('Style', 'Few words.', const ['claude'], row('Style')));
    rules.writeAsStringSync('${rules.readAsStringSync()}\n## Tests\n\nRun them.\n');
    await expectLater(setup.apply(plan), throwsA(isA<Refused>()));
    expect(row('Tests').marks['claude'], SetupMark.on);

    final kept = setup.state.backups.first;
    expect((kept.when.startsWith('Today '), kept.files.any((f) => f.endsWith('CLAUDE.md'))), (true, true));
    final place = Place('mac', home);
    files.edit(place, '.claude/CLAUDE.md', 'typed');
    await expectLater(setup.restore(kept), throwsA(isA<Refused>()));
    files.discard(place, '.claude/CLAUDE.md');
    expect(await setup.restore(kept), startsWith('Restored'));
    expect(rules.readAsStringSync(), contains('Plain words.'));
  });

  test('GitHub cannot be reached: it says so', () async {
    final updates = deps.read<UpdatesCubit>();
    await expectLater(updates.check(), throwsA(isA<Refused>()));
    expect(updates.state.step, UpdateStep.none);
  });

  // whisper.cpp is made up. Nothing is installed or downloaded: that would be real.
  test('speech becomes text, and what does it can be taken away', () async {
    final voice = deps.read<VoiceCubit>(), models = Directory('${demo.person.path}/.playdown/models');
    final cli = File('${demo.person.path}/.local/bin/whisper-cli')
      ..writeAsStringSync('#!/bin/sh\necho "\$(basename "\$2") \$6"\n');
    io.Process.runSync('chmod', ['+x', cli.path]);
    models.createSync(recursive: true);
    File('${models.path}/ggml-small.bin').openSync(mode: FileMode.write)
      ..truncateSync(20 << 20)
      ..closeSync();
    await voice.check();
    final link = deps.read<LocalEngine>(), got = await link.call<Json>('voice_status');
    expect('${got['cli']}', endsWith('/person/.local/bin/whisper-cli'));
    expect((voice.isReady, voice.state.model, voice.state.installing), (true, 'small', false));
    final wav = Uint8List(44 + 32000)
      ..setAll(0, ascii.encode('RIFF'))
      ..setAll(8, ascii.encode('WAVEfmt '))
      ..setAll(16, [16, 0, 0, 0, 1, 0, 1, 0, 0x80, 0x3e, 0, 0, 0, 0x7d, 0, 0, 2, 0, 16, 0])
      ..setAll(36, ascii.encode('data'));
    expect(await voice.write(wav), 'ggml-small.bin auto');
    await expectLater(voice.write(Uint8List(5)), throwsA(isA<Refused>()));
    // Not one of Homebrew's: it is not ours to remove.
    await expectLater(voice.removeEngine(), throwsA(isA<Refused>()));
    expect((voice.state.engine, voice.state.removing), (true, false));
    await voice.removeModel();
    expect((voice.state.model, voice.isReady, models.listSync().length), ('', false, 0));
  });

  test('where a path in a text leads, also out of the folder', () async {
    final files = deps.read<FilesCubit>(), disk = files.diskPath(shop);
    final other = Directory('${Directory(demo.home.path).resolveSymbolicLinksSync()}/other')..createSync();
    File('${other.path}/note.md').writeAsStringSync('elsewhere');
    File('${other.path}/app.bin').writeAsBytesSync([1, 255, 254, 0]);
    File('$disk/src/look.ts').writeAsStringSync('x');
    expect(await files.lookUp(shop, 'src/look.ts'), (path: 'src/look.ts', isFolder: false));
    expect(await files.lookUp(shop, '$disk/src/'), (path: 'src', isFolder: true));
    expect(await files.lookUp(shop, disk), (path: '', isFolder: true));
    expect(await files.lookUp(shop, 'src/gone.ts'), isNull);
    final note = '${other.path}/note.md';
    expect(await files.lookUp(shop, note), (path: note, isFolder: false));
    expect(await files.canShow(shop, note), isTrue);
    expect(await files.canShow(shop, '${other.path}/app.bin'), isFalse);
    expect(files.diskPath(shop, note), note);

    await files.load(shop, note);
    expect(files.of(shop).text(note), 'elsewhere');
    expect(files.of(shop).paths, isNot(contains(note)));
    files.edit(shop, note, 'changed');
    expect(await files.save(shop, note), SaveResult.saved);
    expect(File(note).readAsStringSync(), 'changed');
    // The folder is listed again: it stays open.
    File('$disk/src/more.ts').writeAsStringSync('x');
    await until(() => files.of(shop).exists('src/more.ts'), 'the tree');
    expect(files.of(shop).text(note), 'changed');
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

  test('the Mac is kept awake, and may sleep again', () async {
    final settings = deps.read<SettingsCubit>(), engine = deps.read<LocalEngine>();
    Future<Json> now() => engine.call<Json>('keep_awake_get');
    expect(settings.get(Settings.awake), AwakePick.off);
    settings.set(Settings.awake, AwakePick.hour1);
    await Future<void>.delayed(const Duration(milliseconds: 300));
    final held = await now();
    expect((held['mode'], held['held'], held['display']), (60, true, false));
    // Another Playdown may do the same. What other apps say there can be cut in the
    // middle of a letter.
    const words = Utf8Codec(allowMalformed: true);
    expect(
      '${io.Process.runSync('pmset', ['-g', 'assertions'], stdoutEncoding: words).stdout}',
      matches(RegExp(r'\(playdown-engine\).*Playdown: keep awake')),
    );
    settings.set(Settings.awake, AwakePick.working);
    await Future<void>.delayed(const Duration(milliseconds: 300));
    expect((await now())['held'], isFalse);
    settings.set(Settings.awake, AwakePick.off);
    await Future<void>.delayed(const Duration(milliseconds: 300));
    expect((await now())['mode'], 'off');
    expect(settings.get(Settings.awake), AwakePick.off);
  });

  test('the load of this Mac', () async {
    final loads = deps.read<LoadsCubit>(), stop = loads.watch('mac');
    await until(() => loads.state['mac']?.swap != null, 'the first point');
    final now = loads.state['mac']!;
    expect(now.memUsed, inExclusiveRange(0, now.memTotal));
    expect(now.cores, io.Platform.numberOfProcessors);
    final swap = '${io.Process.runSync('sysctl', ['-n', 'vm.swapusage']).stdout}';
    final used = double.parse(RegExp(r'used = ([\d.]+)M').firstMatch(swap)![1]!) / 1024;
    expect(now.swap, closeTo(used, .5));
    expect(loads.rowsOf('mac'), isNotEmpty);
    await loads.history('mac', 1);
    stop();
  });

  test('who is logged in, and what an agent in a terminal used', () async {
    final accounts = deps.read<AccountsCubit>(), sessions = deps.read<SessionsCubit>();
    await accounts.check();
    expect(
      (accounts.state.claude, accounts.state.account, accounts.state.plan),
      (ClaudeState.ready, 'me@example.com', 'Max plan'),
    );
    expect(accounts.state.reader, isFalse);
    expect(accounts.state.statusLine, isFalse);
    await accounts.connectClaude(on: true);
    expect(accounts.state.statusLine, isTrue);

    // The made-up claude runs the status line as the real one does.
    final kept = jsonDecode(File('${demo.person.path}/.claude/settings.json').readAsStringSync()) as Map;
    File('${demo.person.path}/meter').writeAsStringSync('${(kept['statusLine'] as Map)['command']}\n');
    final at = DateTime.now().millisecondsSinceEpoch ~/ 1000 + 7300;
    File('${demo.person.path}/said').writeAsStringSync(
      jsonEncode({
        'session_id': 'a0000000-0000-4000-8000-000000000001',
        'model': {'id': 'claude-x', 'display_name': 'Claude X'},
        'cost': {'total_cost_usd': .5},
        'context_window': {'total_input_tokens': 50000, 'context_window_size': 200000},
        'rate_limits': {
          'five_hour': {'used_percentage': 40, 'resets_at': at},
        },
      }),
    );
    deps.read<SettingsCubit>().set(ToolSettings.command, '~/claude ~/agent');
    await Future<void>.delayed(const Duration(milliseconds: 300));
    final id = await terms.open(shop, name: 'claude', agent: true), hide = terms.show(id);
    final ref = await sessions.start(place: shop, kind: SessionKind.terminal, terminal: id);
    await until(() => text(id).contains('made-up agent'), 'the agent');
    final stop = sessions.watchUse(ref);
    await until(() => sessions.useOf(ref).parts.isNotEmpty && sessions.find(ref)!.cost != null, 'its use');
    final s = sessions.find(ref)!;
    expect((s.name, s.contextLeft, s.tokens, s.cost), ('claude', 75, 50000, .5));
    expect(s.model, isNotEmpty);
    stop();

    final limits = deps.read<LimitsCubit>();
    await limits.look();
    expect((limits.state.single.name, limits.state.single.used), ('5-hour', 40));
    await accounts.connectClaude(on: false);
    expect(accounts.state.statusLine, isFalse);
    hide();
    terms.end(id);
    await until(() => sessions.find(ref) == null, 'the session gone');
  });

  test('another computer: joined, its terminals, files and load', () async {
    final other = await Demo.start(real: true);
    addTearDown(other.end);
    final access = deps.read<AccessCubit>(), there = other.deps.read<AccessCubit>();
    deps.read<SettingsCubit>().set(DeviceSettings.remote, true);
    await until(() => access.state.address.isNotEmpty, 'the address');
    await access.open();
    await until(() => access.state.code != null, 'the code');
    final link = access.state.code!.computerLink;
    await there.join(link, Uri.parse(link).queryParameters['c']!);
    await until(() => access.state.asking?.isComputer ?? false, 'the question');
    final devices = deps.read<DevicesCubit>();
    // Once the list says that it is there, a click on it works at once.
    bool listed(List<Device> all) => all.any((d) => d.isOpen && !d.isThis && d.isUp);
    final first = devices.stream.firstWhere(listed).timeout(const Duration(seconds: 10));
    unawaited(access.answer(access.state.asking!, yes: true));
    await first;
    final node = devices.state.firstWhere((d) => d.isOpen && !d.isThis).id;

    Directory('${other.home.path}/billing').createSync();
    File('${other.home.path}/billing/a.txt').writeAsStringSync('far away');
    final place = await deps.read<PlacesCubit>().real(Place(node, '${other.home.path}/billing'));
    final id = await terms.open(place), hide = terms.show(id);
    terms.run(id, r'echo there $((40 + 2))');
    await until(() => text(id).contains('there 42'), 'its answer');
    await until(() => there.state.joining?.done ?? false, 'the yes');
    hide();
    terms.end(id);

    final files = deps.read<FilesCubit>()..of(place);
    await until(() => files.of(place).exists('a.txt'), 'its files');
    await files.load(place, 'a.txt');
    expect(files.of(place).text('a.txt'), 'far away');
    files.edit(place, 'a.txt', 'changed from here');
    expect(await files.save(place, 'a.txt'), SaveResult.saved);
    expect(File('${other.home.path}/billing/a.txt').readAsStringSync(), 'changed from here');

    // Files between the two, whatever is in them.
    final far = '${other.home.path}/billing', near = files.diskPath(shop);
    final large = Uint8List.fromList(List.generate(30000000, (i) => i % 251));
    File('$far/a film.mov').writeAsBytesSync(large);
    final heard = <int>[];
    void part(int now, int all) => heard.addAll([now, all]);
    expect(await files.copyInto(place, 'a film.mov', shop, 'src', part: part), 'src/a film.mov');
    expect(listEquals(File('$near/src/a film.mov').readAsBytesSync(), large), isTrue);
    expect(heard.length, greaterThan(4));
    expect(heard.sublist(heard.length - 2), [30000000, 30000000]);
    final most = Uint8List.sublistView(large, 0, 12000000);
    File('$near/most.bin').writeAsBytesSync(most);
    expect(await files.copyInto(shop, 'most.bin', place, ''), 'most.bin');
    expect(listEquals(File('$far/most.bin').readAsBytesSync(), most), isTrue);
    expect(await files.copyInto(place, 'a.txt', place, ''), 'a (1).txt');
    Matcher no(String words) => throwsA(isA<Refused>().having((e) => e.words, 'words', contains(words)));
    await expectLater(files.copyInto(shop, 'src/a film.mov', place, ''), no('larger than 12 MB'));
    await expectLater(files.copyInto(place, 'nothing', shop, ''), no('No such file'));
    await expectLater(files.copyInto(const Place('0000', '/'), 'etc/hosts', shop, ''), no('No such computer'));
    final aside = Directory.systemTemp.listSync().where((f) => f.path.contains('playdown-copy-'));
    expect(aside, isEmpty);

    // Its name, given there and here.
    final theirs = other.deps.read<DevicesCubit>();
    await theirs.rename('mac', 'Build server');
    await until(() => devices.nameOf(node) == 'Build server', 'the name from there');
    await devices.rename(node, 'Far away');
    await until(() => theirs.nameOf('mac') == 'Far away', 'the name from here');

    // Its Claude Code, asked and answered from here.
    final sessions = deps.read<SessionsCubit>();
    final ref = await sessions.start(
      place: place,
      prompt: 'run for i in \$(seq 500); do echo far \$((40 + 2)) no \$i; done',
    );
    final chat = deps.lease<ChatViewCubit>(ref.chat);
    await until(() => sessions.find(ref)?.ask != null, 'the question');
    sessions.answer(ref, allow: true);
    // All 7,000 characters: a phone is sent the first 2,500.
    bool ran() => chat.it.state.turns.any((t) => '${t.json}'.contains('far 42 no 500') && t.done);
    await until(ran, 'the answer');
    chat.release();
    sessions.rename(ref, 'Far work');
    await until(() => sessions.find(ref)?.name == 'Far work', 'its name');
    sessions.end(ref);
    await until(() => sessions.find(ref) == null, 'its end');
    final history = deps.read<HistoryCubit>()..look(place);
    HistoryEntry? entry() => history.state.where((h) => h.place == place && h.name == 'Far work').firstOrNull;
    await until(() => entry() != null, 'it in history');
    // Gone on with.
    final again = await sessions.resume(entry()!);
    final old = deps.lease<ChatViewCubit>(again.chat);
    await until(() => old.it.state.turns.any((t) => '${t.json}'.contains('far 42')), 'what was said');
    expect(sessions.find(again)!.name, 'Far work');
    old.release();
    sessions.end(again);

    final loads = deps.read<LoadsCubit>(), stop = loads.watch(node);
    await until(() => loads.state[node]?.swap != null, 'its load, and its swap');
    final past = await loads.history(node, 0);
    expect(past.cpu.any((v) => v >= 0), isTrue);
    stop();
    await devices.revoke(node);
    await until(() => devices.find(node) == null, 'it gone');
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

  test('it says which folder is its own, also when none runs', () {
    const person = '/tmp/pd-nobody';
    final mine = EngineProgram.find({'HOME': person, 'PLAYDOWN_ENGINE_BIN': demoEngine!})!.home;
    expect(['$person/.playdown-next', '$person/.playdown/engine'], contains(mine));
    expect(Directory(person).existsSync(), false);
  });
}
