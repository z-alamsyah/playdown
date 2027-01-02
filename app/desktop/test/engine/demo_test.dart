// The app's data layer against a real engine in demo mode, over its socket.
// Left out unless PLAYDOWN_DEMO_ENGINE names a development build of the engine
// (cargo build --features demo).

import 'dart:io';
import 'dart:typed_data';

import 'package:flutter_test/flutter_test.dart';
import 'package:playdown_desktop/chat/whole.dart' show isCut, wholeText;
import 'package:playdown_desktop/data/models.dart' hide Process;
import 'package:playdown_desktop/devices/device_state.dart';
import 'package:playdown_desktop/engine/engine.dart';
import 'package:playdown_desktop/files/desk.dart';
import 'package:playdown_desktop/settings/general.dart' show GeneralSettings;
import 'package:playdown_desktop/settings/tools.dart' show ToolSettings;
import 'package:playdown_desktop/state/access.dart';
import 'package:playdown_desktop/state/accounts.dart';
import 'package:playdown_desktop/state/files.dart';
import 'package:playdown_desktop/state/panes.dart';
import 'package:playdown_desktop/state/settings.dart';
import 'package:playdown_desktop/state/setup.dart';
import 'package:playdown_desktop/state/skills.dart';
import 'package:playdown_desktop/state/terminals.dart';
import 'package:playdown_desktop/state/tools.dart';
import 'package:playdown_desktop/state/window.dart';
import 'package:playdown_desktop/state/windows.dart';
import 'package:playdown_desktop/state/work.dart';
import 'package:playdown_mobile/app/di/di.dart';
import 'package:playdown_mobile/data/cubits.dart' show ChatViewCubit;

import 'demo.dart';

/// 16 kHz, mono, 16 bits, 32,000 bytes.
const _wavHead = [
  0x52, 0x49, 0x46, 0x46, 0x24, 0x7d, 0, 0, 0x57, 0x41, 0x56, 0x45, 0x66, 0x6d, 0x74, 0x20, 16, 0, 0, 0, 1, 0, //
  1, 0, 0x80, 0x3e, 0, 0, 0, 0x7d, 0, 0, 2, 0, 16, 0, 0x64, 0x61, 0x74, 0x61, 0, 0x7d, 0, 0,
];

void main() {
  if (demoEngine == null) return test('the demo engine', () {}, skip: 'PLAYDOWN_DEMO_ENGINE is not set');

  late Demo demo;
  late Directory home;
  late Deps deps;
  late SessionsCubit sessions;
  late TerminalsCubit terms;
  late FilesCubit files;
  late EngineCubit engine;
  const proj = Place('mac', '~/proj');

  setUpAll(() async {
    demo = await Demo.start();
    home = demo.home;
    deps = demo.deps;
    sessions = deps.read<SessionsCubit>();
    terms = deps.read<TerminalsCubit>();
    files = deps.read<FilesCubit>();
    engine = deps.read<EngineCubit>();
    await until(() => sessions.state.isNotEmpty, 'sessions');
  });

  tearDownAll(() => demo.end());

  String text(String id) =>
      terms.screen(id)!.buffer.lines.toList().map((l) => l.getText().trimRight()).join('\n').trimRight();

  test('sessions, places, meters and limits', () async {
    final c1 = sessions.find(const SessionRef('mac', 'c1'))!;
    expect(c1.name, 'Fix the discount bug');
    expect(c1.place, proj);
    expect(c1.state, SessionState.ask);
    expect(c1.ask!.detail, 'cargo test --lib cart');
    await until(() => sessions.find(c1.ref)!.model.isNotEmpty, 'the model');
    await until(() => sessions.useOf(c1.ref).parts.isNotEmpty, 'what it uses');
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

  test('settings that the engine keeps', () async {
    final settings = deps.read<SettingsCubit>();
    final troubles = <String>[], stop = settings.troubles.stream.listen(troubles.add);
    expect(settings.get(DeviceSettings.remote), isFalse);
    expect(settings.get(Settings.awake), AwakePick.off);
    settings.set(Settings.awake, AwakePick.hours2);
    settings.set(ToolSettings.command, 'claude --verbose');
    settings.set(GeneralSettings.notifyDone, false);
    final e = deps.read<LocalEngine>();
    await until(() => settings.get(Settings.awake) == AwakePick.hours2, 'awake');
    expect((await e.call<Map<String, dynamic>>('keep_awake_get'))['mode'], 120);
    expect((await e.call<Map<String, dynamic>>('settings_get'))['agentCommand'], 'claude --verbose');
    // Somebody else changes one.
    await e.call<Object?>('settings_set', {'key': 'shellIntegration', 'value': false});
    await until(() => !settings.get(ToolSettings.markFailed), 'the change of another');
    // One that is refused goes back, and says why.
    settings.set(DeviceSettings.telegramToken, 'two\nlines');
    await until(() => troubles.isNotEmpty, 'the refusal');
    expect(settings.get(DeviceSettings.telegramToken), '');
    settings.set(Settings.awake, AwakePick.off);
    await stop.cancel();
  });

  test('a bot in Telegram says how it is', () async {
    final settings = deps.read<SettingsCubit>(), access = deps.read<AccessCubit>();
    expect(access.state.bot, '');
    settings
      ..set(DeviceSettings.telegram, '42')
      ..set(DeviceSettings.telegramToken, '123:made-up');
    await until(() => access.state.botStarting, 'it asks Telegram');
    await until(() => access.state.bot.isNotEmpty, 'its name');
    expect((access.state.bot, access.state.botTrouble), ('made_up_bot', ''));
    expect(settings.get(DeviceSettings.telegramToken), 'set', reason: 'never told again');
    settings.set(DeviceSettings.telegramToken, '');
    await until(() => access.state.bot.isEmpty, 'off');
    expect(access.state.botStarting, isFalse);
    settings.set(DeviceSettings.telegram, '');
  });

  test('this computer gets another name', () async {
    final devices = deps.read<DevicesCubit>(), was = devices.nameOf('mac');
    expect(was, isNotEmpty);
    await devices.rename('mac', 'Desk');
    expect(devices.nameOf('mac'), 'Desk');
    final all = (await deps.read<LocalEngine>().call<Map<String, dynamic>>('group_state'))['computers'] as List;
    expect((all.first as Map)['name'], 'Desk', reason: 'the engine has it, for every device');
    await devices.rename('mac', was);
  });

  test('a phone is let in, may only look, and goes again', () async {
    final settings = deps.read<SettingsCubit>(), access = deps.read<AccessCubit>(), devices = deps.read<DevicesCubit>();
    expect(devices.machineOf('mac')!.cores, greaterThan(0));
    settings.set(DeviceSettings.remote, true);
    // Before Tailscale is there: it opens by itself then.
    await access.open();
    await until(() => access.state.code != null, 'the code');
    final code = access.state.code!;
    expect(code.code, matches(r'^[A-Z0-9]{4}-[A-Z0-9]{4}$'));
    expect(code.computerLink, contains('&f='));
    expect(code.browserCode, '');
    expect(code.seconds, inInclusiveRange(60, 600));
    expect(code.qr.length, code.qr.first.length);
    expect(code.qr.first, startsWith('#######.'));
    expect(code.qr.last, startsWith('#######.'));
    settings.set(DeviceSettings.https, true);
    await until(() => access.state.code?.browserCode.isNotEmpty ?? false, 'the code for a browser');
    expect(access.state.code!.browserLink, startsWith('${access.state.web}/#pair='));
    await until(() => access.state.asking != null, 'the phone');
    await access.answer(access.state.asking!, yes: true);
    await until(() => devices.state.length == 2, 'the device');
    final phone = devices.state.last;
    expect((phone.kind, phone.viewOnly, phone.isUp), (DeviceKind.phone, false, true));
    await devices.allow(phone.id, viewOnly: true);
    await devices.rename(phone.id, 'My phone');
    await until(() => devices.state.last.viewOnly && devices.state.last.name == 'My phone', 'the changes');
    await devices.revoke(phone.id);
    await until(() => devices.state.length == 1, 'it gone');
    await expectLater(devices.revoke(phone.id), throwsA(isA<Refused>()));
    access.shut();
    await until(() => access.state.code == null, 'pairing closed');
    settings.set(DeviceSettings.remote, false);
    await until(() => access.state.address.isEmpty, 'nobody can connect');
  });

  test('accounts and who reads their limits', () async {
    final accounts = deps.read<AccountsCubit>(), limits = deps.read<LimitsCubit>();
    await accounts.check();
    var a = accounts.state;
    expect((a.claude, a.account, a.plan), (ClaudeState.ready, 'dev@example.com', 'Max plan'));
    expect(a.version, isNotEmpty);
    expect(limits.plan, 'Max plan');
    expect((a.reader, a.needsNode), (false, false));
    expect(a.found, ['~/.claude-work']);
    expect(a.providers.map((p) => p.id), isNot(contains('claude')));
    await accounts.connectClaude(on: false);
    expect(accounts.state.statusLine, isFalse);
    await accounts.connectClaude(on: true);
    expect(accounts.state.statusLine, isTrue);
    await accounts.installReader(on: true);
    a = accounts.state;
    expect((a.reader, a.readerVersion, a.busy), (true, '0.1.74', ''));
    expect((a.providers.first.id, a.providers.first.found), ('codex', true));
    await accounts.connect(a.providers.first, on: true);
    expect(accounts.state.providers.first.note, '5 hours 28% used');

    // The default account too, which has a place of its own.
    expect((a.quota!.found, a.quota!.on), (true, false));
    await accounts.connect(a.quota!, on: true);
    expect(accounts.state.quota!.on, isTrue);
    expect(accounts.state.quota!.note, contains('% used'));
    await accounts.connect(a.quota!, on: false);
    expect(accounts.state.quota!.on, isFalse);
    // Cursor keeps its login in the Keychain, and nobody has allowed it yet.
    Provider cursor() => accounts.state.providers.firstWhere((p) => p.id == 'cursor');
    await accounts.connect(cursor(), on: true);
    expect(cursor().locked, isTrue);
    await accounts.unlock(cursor());
    expect(cursor().locked, isFalse);
    await accounts.connect(cursor(), on: false);
    await accounts.installNode();
    expect((accounts.state.needsNode, accounts.state.busy), (false, ''));
    await accounts.add('~/.claude-work');
    a = accounts.state;
    expect((a.extra.single.name, a.extra.single.folder), ('work', '~/.claude-work'));
    expect(a.found, isEmpty);
    await accounts.unlockAccount(a.extra.single);
    expect(accounts.state.extra.single.locked, isFalse);
    expect(accounts.signIn(), 'claude auth login');
    expect(accounts.signIn(a.extra.single), matches(r"^CLAUDE_CONFIG_DIR='/.*/\.claude-work' claude auth login$"));
    await accounts.remove(a.extra.single);
    expect(accounts.state.extra, isEmpty);
    await accounts.connect(accounts.state.providers.first, on: false);
    await accounts.installReader(on: false);
    expect(accounts.state.reader, isFalse);
    // The demo takes two seconds for each time that the limits are read.
  }, timeout: const Timeout(Duration(seconds: 90)));

  test('speech to text and updates', () async {
    final voice = deps.read<VoiceCubit>(), updates = deps.read<UpdatesCubit>();
    await voice.check();
    expect((voice.state.engine, voice.state.model), (false, ''));
    await voice.install();
    await voice.download();
    final v = voice.state;
    expect((v.engine, v.installing, v.model, v.loading), (true, false, 'large-v3-turbo', false));
    expect(voice.isReady, isTrue);
    // A second, as the microphone gives it: first of silence, then of sound.
    final wav = Uint8List(44 + 32000)..setAll(0, _wavHead);
    expect(await voice.write(wav), isEmpty);
    for (var i = 45; i < wav.length; i += 2) {
      wav[i] = i % 8 < 4 ? 0x20 : 0xe0;
    }
    expect(await voice.write(wav), isNotEmpty);
    await expectLater(voice.write(Uint8List(5)), throwsA(isA<Refused>()));
    await voice.removeModel();
    expect((voice.state.model, voice.state.engine), ('', true));
    await voice.removeEngine();
    expect((voice.state.engine, voice.state.removing, voice.isReady), (false, false, false));
    await updates.check();
    expect((updates.state.step, updates.state.latest, updates.state.byHand), (UpdateStep.found, '9.9.9', false));
    await updates.install();
    expect(updates.state.step, UpdateStep.ready);
    // Not while something works.
    expect(await updates.restart(), isNotEmpty);
    expect(updates.quits, isTrue);
    expect(engine.state, EngineState.ready);
  });

  test('skills, rules and subagents', () async {
    final setup = deps.read<SetupCubit>(), skills = deps.read<SkillsCubit>();
    SetupRow row(SetupKind kind, String name) => setup.state.rows.firstWhere((r) => r.kind == kind && r.name == name);
    await setup.refresh();
    expect((setup.state.trouble, setup.state.keepsBackups), ('', true));
    expect(setup.state.agents.map((a) => a.id), containsAll(['claude', 'codex', 'opencode']));
    final open = setup.state.agents.firstWhere((a) => a.id == 'opencode');
    var r = row(SetupKind.skill, 'code-review');
    expect((r.marks['claude'], r.marks['opencode'], r.source), (SetupMark.on, SetupMark.off, 'example/skills'));
    expect(r.path, '~/.agents/skills/code-review');
    var plan = await setup.plan(GiveTo(r, open, on: true));
    expect((plan.simple, plan.blocked, plan.steps.length), (true, '', 1));
    expect(await setup.apply(plan), isNotEmpty);
    r = row(SetupKind.skill, 'code-review');
    expect(r.marks['opencode'], SetupMark.on);
    plan = await setup.plan(GiveTo(r, open, on: false));
    await setup.apply(plan);
    expect(row(SetupKind.skill, 'code-review').marks['opencode'], SetupMark.off);

    // Not over changes that are not saved.
    const home = Place('mac', '~');
    files.edit(home, '.claude/CLAUDE.md', 'mine');
    plan = await setup.plan(const PutRule('Tone', 'Short words.', ['claude']));
    expect(plan.warnings, ['CLAUDE.md is open with changes that are not saved.']);
    files.discard(home, '.claude/CLAUDE.md');
    expect((await setup.plan(const PutRule('Tone', 'Short words.', ['claude']))).warnings, isEmpty);

    // A rule: made, renamed, given to all, deleted.
    await setup.apply(await setup.plan(const PutRule('Tone', 'Short words.', ['claude'])));
    r = row(SetupKind.rule, 'Tone');
    expect((r.text.trim(), r.marks['claude'], r.marks['codex']), ('Short words.', SetupMark.on, SetupMark.off));
    await setup.apply(await setup.plan(PutRule('Voice', 'Long words.', const ['claude'], r)));
    expect(setup.state.rows.where((x) => x.name == 'Tone'), isEmpty);
    r = row(SetupKind.rule, 'Voice');
    await setup.apply(await setup.plan(GiveAll(r)));
    r = row(SetupKind.rule, 'Voice');
    expect((r.text.trim(), r.marks['codex']), ('Long words.', SetupMark.on));
    await setup.apply(await setup.plan(DeleteRow(r)));
    expect(setup.state.rows.where((x) => x.name == 'Voice'), isEmpty);

    // From a repository.
    final got = await setup.fetch('example/skills');
    expect(got.map((s) => (s.name, s.isThere, s.blocked.isEmpty)), [
      ('code-review', true, true),
      ('release-notes', false, true),
      ('deploy', false, false),
    ]);
    await setup.install([got[1]]);
    expect(row(SetupKind.skill, 'release-notes').marks.values, contains(SetupMark.on));

    await skills.look(proj);
    expect(skills.state, isNotEmpty);
    expect(skills.state.map((s) => s.kind).toSet(), everyElement(isIn(['Skill', 'Agent', 'Command'])));
  });

  test('the page of this computer', () async {
    final loads = deps.read<LoadsCubit>(), stop = loads.watch('mac'), rows = loads.watchRows();
    await until(() => loads.rowsOf('mac').isNotEmpty, 'the processes');
    for (var range = 0; range < 3; range++) {
      final h = await loads.history('mac', range);
      expect(h.cpu.length, h.memory.length);
      expect(h.cpu.where((v) => v >= 0).length, greaterThan(h.cpu.length ~/ 2), reason: '$range');
      expect(h.ticks, hasLength(5));
    }
    final p = loads.rowsOf('mac').firstWhere((p) => !p.own);
    await loads.endProcess('mac', p);
    expect(loads.rowsOf('mac').any((x) => x.pid == p.pid), isFalse);
    await loads.clearHistory();
    expect((await loads.history('mac', 1)).cpu.where((v) => v >= 0).length, lessThan(5));
    rows();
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

  test('the rest of what comes cut', () async {
    const ref = SessionRef('mac', 'c3');
    final chat = deps.lease<ChatViewCubit>(ref.chat);
    addTearDown(chat.release);
    await until(() => chat.it.state.turns.length == 4, 'the chat');
    Map<String, dynamic> row(int ix, int at) =>
        (chat.it.state.turns[ix].json['rows'] as List)[at] as Map<String, dynamic>;
    final first = await sessions.whole(ref, 1, [0], 'out');
    expect(first.next, allOf(greaterThan(65000), lessThanOrEqualTo(65536)));
    expect(first.partial, isFalse);
    final out = await wholeText(sessions, ref, 1, [0], 'out');
    expect(first.total, greaterThan(out.length)); // in bytes
    expect('\n'.allMatches(out), hasLength(4000));
    final cut = '${row(1, 0)['out']}';
    expect(isCut(cut), isTrue);
    expect(out, startsWith(cut.substring(0, cut.length - 1)));
    expect('\n'.allMatches(await wholeText(sessions, ref, 1, [1], 'diff')), hasLength(450));
    expect(await wholeText(sessions, ref, 0, [], 'u'), endsWith('300. Check rule 300 of the discounts'));
    // A subagent has more rows than are in the chat.
    final kids = (row(2, 0)['kids'] as List).length, all = await sessions.rowsIn(ref, 2, [0]);
    expect((kids < all, all), (true, 140));
    expect(await wholeText(sessions, ref, 2, [0, 5], 'out'), contains('rule_300 ... ok'));
    expect((await sessions.whole(ref, 3, [0], 'out')).partial, isTrue);
    await expectLater(sessions.whole(ref, 9, [0], 'out'), throwsA(isA<Refused>()));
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

  test('a split has a chat or a terminal of its own', () async {
    const c1 = SessionRef('mac', 'c1');
    final windows = deps.read<WindowsCubit>(), id = windows.openWork(proj), w = deps.read<WindowCubit>(id);
    w.panes((_) => Panes.of(const [ChatTab(c1)]));
    await w.split(DropSide.right);
    final chat = (w.state.tab! as ChatTab).session;
    expect(chat, isNot(c1));
    expect(sessions.find(chat)!.place, proj);
    expect(w.state.panes.leaves.map((l) => l.tabs), [
      const [ChatTab(c1)],
      [ChatTab(chat)],
    ]);
    sessions.end(chat);
    await until(() => w.state.panes.leaves.length == 1, 'the end of its pane');

    final first = await terms.open(proj);
    w.panes((_) => Panes.of([TerminalTab(first)]));
    final dock = [...w.state.bench.dock]..remove(first);
    w.dropOnPane(TerminalTab(first), null, w.state.panes.focused, DropSide.centre);
    await w.split(DropSide.down);
    final second = (w.state.tab! as TerminalTab).id;
    expect(second, isNot(first));
    expect(terms.find(second)!.place, proj);
    expect(w.state.panes.leaves, hasLength(2));
    expect(w.state.bench.dock, dock);
    terms
      ..end(first)
      ..end(second);
    await until(() => terms.find(first) == null && terms.find(second) == null, 'their end');
    windows.closeWindow(id);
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

  test('what is wrong with the engine', () async {
    demo.happens('trouble disk_full');
    await until(() => engine.state == EngineState.diskFull, 'the full disk');
    engine.dismiss();
    expect(engine.state, EngineState.ready);
    final folder = deps.read<LocalEngine>().pathOf(proj);
    demo.happens('trouble no_access $folder');
    await until(() => engine.state == EngineState.noAccess, 'no access');
    expect(engine.troublePath, proj.path);
    expect(engine.coversAt(proj), isTrue);
    expect(engine.coversAt(const Place('mac', '~/proj2')), isFalse);
    demo.happens('trouble off no_access $folder');
    await until(() => engine.state == EngineState.ready, 'access again');
    demo.happens('trouble off disk_full');
  });

  test('a session that failed, and a shell that ended', () async {
    const c2 = SessionRef('mac', 'c2');
    demo.happens('fail c2 on');
    await until(() => sessions.find(c2)!.state == SessionState.err, 'the failure');
    expect((sessions.find(c2)!.model, sessions.find(c2)!.contextLeft), ('Sonnet 5.5', 79));
    demo.happens('fail c2 off');
    await until(() => sessions.find(c2)!.state != SessionState.err, 'its end');
    demo.happens('long c1 10');
    await until(() => sessions.state.any((s) => s.now.startsWith('Ran step')), 'the step');
    expect(terms.find('t1')!.exit, isNull);
    demo.happens('end t1 3');
    await until(() => terms.find('t1')!.exit == 3, 'the exit code');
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
