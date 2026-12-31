// Chats on the engine itself. Claude Code is the made-up one of the engine's
// own tests: 'run <command>' asks, 'wait' works until it is stopped.

import 'dart:async';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:playdown_desktop/data/caps.dart';
import 'package:playdown_desktop/data/models.dart';
import 'package:playdown_desktop/engine/engine.dart';
import 'package:playdown_desktop/engine/names.dart';
import 'package:playdown_desktop/state/accounts.dart';
import 'package:playdown_desktop/state/keep.dart';
import 'package:playdown_desktop/state/terminals.dart';
import 'package:playdown_desktop/state/work.dart';
import 'package:playdown_mobile/app/di/di.dart';
import 'package:playdown_mobile/data/cubits.dart' show ChatViewCubit;
import 'package:playdown_mobile/data/sync/chat_sync.dart' show ChatSync;
import 'package:playdown_mobile/data/sync/models.dart' show Json;

import 'demo.dart';

/// The names that an app from before had kept.
class _Before extends SessionNames {
  _Before(this.all) : super(Keep());
  final Map<String, String> all;
  @override
  String? operator [](String conversation) => all[conversation];
  @override
  void forget(String conversation) => all.remove(conversation);
}

void main() {
  if (demoEngine == null) return test('chats', () {}, skip: 'PLAYDOWN_DEMO_ENGINE is not set');

  final before = <String, String>{};
  late Demo demo;
  late Deps deps;
  late SessionsCubit sessions;
  late Place shop;

  setUpAll(() async {
    // Where only the person's shell looks, as with the Node.js of some.
    demo = await Demo.start(real: true, claudeIn: '.node/bin', setups: [make<SessionNames>((_) => _Before(before))]);
    deps = demo.deps;
    sessions = deps.read<SessionsCubit>();
    Directory('${demo.home.path}.of/web-shop').createSync();
    shop = await deps.read<PlacesCubit>().real(Place('mac', '${demo.home.path}.of/web-shop'));
  });
  tearDownAll(() => demo.end());

  /// A chat as its pane has it.
  Future<(SessionRef, ChatViewCubit, ChatSync, void Function())> chat([String prompt = '']) async {
    final ref = await sessions.start(place: shop, prompt: prompt);
    final view = deps.lease<ChatViewCubit>(ref.chat), sync = deps.lease<ChatSync>(ref.chat);
    final sub = view.it.stream.listen((v) => sessions.waits(ref, v.sends));
    return (
      ref,
      view.it,
      sync.it,
      () {
        unawaited(sub.cancel());
        sessions.waits(ref, null);
        view.release();
        sync.release();
      },
    );
  }

  test('Claude Code is found where the shell finds it', () async {
    final accounts = deps.read<AccountsCubit>();
    await until(() => accounts.state.claude == ClaudeState.ready, 'ready, but ${accounts.state.claude}');
    expect(accounts.state.plan, 'Max plan');
  });

  String said(ChatViewCubit v) => [for (final t in v.state.turns) '${t.json}'].join('\n');
  int times(ChatViewCubit v, String what) => v.state.turns.where((t) => t.userText == what).length;

  /// What waits in the engine.
  Future<Json?> queued(SessionRef ref) async {
    try {
      return await deps.read<LocalEngine>().call<Json>('chat_unqueue', {'id': ref.id});
    } on Refused {
      return null;
    }
  }

  test('a new one answers, and is a session', () async {
    expect(deps.read<Caps>().has(Cap.chat), isTrue);
    final (ref, view, sync, close) = await chat('hello there');
    await until(() => said(view).contains('You said: hello there'), 'the answer');
    final s = sessions.find(ref)!;
    expect((s.kind, s.place), (SessionKind.chat, shop));
    await until(() => sessions.find(ref)!.model.isNotEmpty, 'its model');
    sync.send('again', queue: true);
    await until(() => said(view).contains('You said: again'), 'the second answer');
    await until(() => sessions.useOf(ref).parts.isNotEmpty, 'what it uses');
    close();
    sessions.end(ref);
    await until(() => sessions.find(ref) == null, 'its end');
  });

  test('it asks: allowed, denied, stopped', () async {
    final (ref, view, _, close) = await chat('run echo sum \$((40 + 2))');
    await until(() => sessions.find(ref)!.ask != null, 'the question');
    expect(sessions.find(ref)!.ask!.detail, contains('echo sum'));
    sessions.answer(ref, allow: true);
    await until(() => said(view).contains('It ran.'), 'the run');
    expect(said(view), contains('sum 42'));
    await until(() => sessions.find(ref)!.state != SessionState.work, 'the end of the turn');
    expect(sessions.send(ref, 'run touch never'), isTrue);
    await until(() => sessions.find(ref)!.ask != null, 'the second question');
    sessions.answer(ref, allow: false);
    await until(() => said(view).contains('Then not.'), 'the no');
    expect(File('${demo.home.path}.of/web-shop/never').existsSync(), isFalse);
    await until(() => sessions.find(ref)!.state != SessionState.work, 'the end of the turn');
    sessions.send(ref, 'wait');
    await until(() => said(view).contains('I wait.'), 'it working');
    sessions.stop(ref);
    await until(() => sessions.find(ref)!.state != SessionState.work, 'it stopped');
    close();
    sessions.end(ref);
  });

  test('a message that waits: held by the engine, sent once', () async {
    final (ref, view, sync, close) = await chat('run sleep 1');
    await until(() => sessions.find(ref)!.ask != null, 'the question');
    sync.send('the first', queue: true);
    sync.send('the second', queue: true);
    await Future<void>.delayed(const Duration(milliseconds: 300));
    sessions.answer(ref, allow: true);
    await until(() => said(view).contains('You said: the second'), 'both answers');
    expect((times(view, 'the first'), times(view, 'the second')), (1, 1));
    expect(view.state.sends, isEmpty);

    // Cancelled here: the engine does not send it either.
    sync.send('wait', queue: true);
    await until(() => said(view).contains('I wait.'), 'it working');
    final gone = sync.send('not this', queue: true)!;
    await Future<void>.delayed(const Duration(milliseconds: 300));
    sync.discard(gone.cid);
    await Future<void>.delayed(const Duration(milliseconds: 300));
    expect(await queued(ref), isNull);

    // Stopped: it goes on with the next, as on the phone.
    sync.send('after that', queue: true);
    await Future<void>.delayed(const Duration(milliseconds: 300));
    sessions.stop(ref);
    await until(() => said(view).contains('You said: after that'), 'the next');
    expect((times(view, 'after that'), times(view, 'not this')), (1, 0));
    await until(() => view.state.sends.isEmpty, 'nothing left');
    close();
    sessions.end(ref);
  });

  test('a message that waits is sent without the app', () async {
    final (ref, view, sync, close) = await chat('run sleep 1');
    await until(() => sessions.find(ref)!.ask != null, 'the question');
    sessions.answer(ref, allow: true);
    sync.send('nobody there', queue: true);
    await Future<void>.delayed(const Duration(milliseconds: 300));
    final link = deps.read<LocalEngine>().link, engine = deps.read<EngineCubit>();
    await engine.goodbye(keep: true);
    link.disconnect();
    await Future<void>.delayed(const Duration(milliseconds: 1500));
    expect(said(view), isNot(contains('You said: nobody there')));
    engine.start();
    await until(() => said(view).contains('You said: nobody there'), 'the answer');
    expect(times(view, 'nobody there'), 1);
    close();
    sessions.end(ref);
  });

  test('history: found, gone on with, forked', () async {
    final (ref, view, _, close) = await chat('remember blue');
    await until(() => said(view).contains('You said: remember blue'), 'the answer');
    final turn = view.state.turns.firstWhere((t) => t.isUser);
    await until(() => sessions.find(ref)!.state != SessionState.work, 'the end of the turn');
    sessions.send(ref, 'and red');
    await until(() => said(view).contains('You said: and red'), 'the second');
    final red = view.state.turns.lastWhere((t) => t.isUser);
    expect(red.ix, isNot(turn.ix));
    await until(() => sessions.find(ref)!.state != SessionState.work, 'the end of the turn');
    final copy = await sessions.fork(ref, ix: red.ix, key: '${red.json['k']}', before: const []);
    final its = deps.lease<ChatViewCubit>(copy.chat);
    await until(() => said(its.it).contains('remember blue'), 'the copy');
    expect(said(its.it), isNot(contains('You said: and red')));
    its.release();
    close();
    sessions.end(copy);
    sessions.end(ref);
    await until(() => sessions.find(ref) == null, 'its end');

    final history = deps.read<HistoryCubit>()..look(shop);
    bool blue(HistoryEntry h) => h.name.contains('remember blue');
    await until(() => history.state.any(blue), 'it in history');
    final again = await sessions.resume(history.state.firstWhere(blue));
    final old = deps.lease<ChatViewCubit>(again.chat);
    await until(() => said(old.it).contains('You said: remember blue'), 'what was said');
    // It keeps the name of the conversation, whatever is said first now.
    await until(() => sessions.find(again)!.name.contains('remember blue'), 'its name');
    sessions.send(again, 'c');
    await until(() => said(old.it).contains('You said: c'), 'the answer');
    await Future<void>.delayed(const Duration(milliseconds: 500));
    expect(sessions.find(again)!.name, contains('remember blue'));
    old.release();
    sessions.end(again);
  });

  test('a chat goes on in a terminal, and back', () async {
    final terms = deps.read<TerminalsCubit>();
    final (ref, view, _, close) = await chat('keep this');
    await until(() => said(view).contains('You said: keep this'), 'the answer');
    await until(() => sessions.find(ref)!.state != SessionState.work, 'the end of the turn');
    final id = (await sessions.asTerminal(ref))!, hide = terms.show(id);
    String text() => terms.screen(id)!.buffer.lines.toList().map((l) => l.getText().trimRight()).join('\n');
    await until(() => text().contains('going on'), 'Claude in it');
    close();
    hide();
    final back = await sessions.asChat(id, shop), its = deps.lease<ChatViewCubit>(back.chat);
    await until(() => said(its.it).contains('You said: keep this'), 'what was said');
    its.release();
    sessions.end(back);
  });

  test('Claude Code breaks: the session says so', () async {
    final (ref, _, _, close) = await chat('crash');
    await until(() => sessions.find(ref)?.state == SessionState.err, 'the error');
    close();
    sessions.end(ref);
  });

  test('a name that a person gave stays with the conversation', () async {
    final (ref, view, _, done) = await chat('hello');
    await until(() => said(view).contains('hello'), 'the turn');
    await until(() => sessions.find(ref)?.state != SessionState.work, 'done');
    sessions.rename(ref, 'My own name');
    await until(() => sessions.find(ref)?.name == 'My own name', 'the name');
    sessions.end(ref);
    done();
    await until(() => sessions.find(ref) == null, 'closed');

    final history = deps.read<HistoryCubit>()..look(shop);
    HistoryEntry? entry() => history.state.where((h) => h.name == 'My own name').firstOrNull;
    await until(() => entry() != null, 'its name in the history');
    final conversation = entry()!.id;
    final again = await sessions.resume(entry()!);
    final link = deps.read<LocalEngine>().link;
    // What every other device reads, not only what is shown here.
    bool named() => link.status.sessions.any((r) => r['id'] == again.id && r['custom'] == 'My own name');
    await until(named, 'the engine has the name');
    sessions.end(again);
    await until(() => sessions.find(again) == null, 'closed again');

    // Opened by a phone, which knows nothing of the name.
    final at = link.status.workspaces.firstWhere((w) => w.root.endsWith('web-shop'));
    link.send({'op': 'ui_open', 'ws': at.ws, 'resume': conversation});
    await until(() => link.status.sessions.any((r) => r['custom'] == 'My own name'), 'it got its name back');
    final phone = SessionRef('mac', '${link.status.sessions.firstWhere((r) => r['custom'] == 'My own name')['id']}');
    // Without a name it has its own title again, everywhere.
    await until(() => sessions.find(phone) != null, 'it in the list');
    sessions.rename(phone, '');
    await until(() => sessions.find(phone)!.name.contains('hello'), 'its own title');
    // One that was given before engines kept them, from the notes of this app.
    sessions.end(phone);
    await until(() => sessions.find(phone) == null, 'closed once more');
    before[conversation] = 'From before';
    final last = await sessions.resume(HistoryEntry(conversation, '', '', shop, 1));
    await until(
      () => link.status.sessions.any((r) => r['id'] == last.id && r['custom'] == 'From before'),
      'the old one',
    );
    expect(before, isEmpty);
    sessions.rename(last, 'Newer');
    await until(() => sessions.find(last)?.name == 'Newer', 'the newer one');
    sessions.end(last);
  });

  test('one with nothing to do rests, and goes on with a message', () async {
    final own = await Demo.start(real: true, rest: const Duration(milliseconds: 1500));
    addTearDown(own.end);
    final all = own.deps.read<SessionsCubit>();
    Directory('${own.home.path}.of/web-shop').createSync();
    final place = await own.deps.read<PlacesCubit>().real(Place('mac', '${own.home.path}.of/web-shop'));
    final ref = await all.start(place: place, prompt: 'one');
    final view = own.deps.lease<ChatViewCubit>(ref.chat);
    await until(() => said(view.it).contains('You said: one'), 'the answer');
    await Future<void>.delayed(const Duration(milliseconds: 2500));
    final stop = all.watchUse(ref);
    await until(() => all.useOf(ref).parts.firstOrNull?.$2 == 'Resting', 'it at rest');
    stop();
    expect(all.find(ref)!.state, SessionState.done);
    all.send(ref, 'two');
    await until(() => said(view.it).contains('You said: two'), 'the next answer');
    view.release();
  });
}
