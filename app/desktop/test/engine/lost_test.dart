// After a crash: what was open is offered, in a window too.

import 'dart:async';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:playdown_desktop/data/models.dart';
import 'package:playdown_desktop/dialogs/lost.dart' show reopenLost;
import 'package:playdown_desktop/engine/engine.dart';
import 'package:playdown_desktop/state/keep.dart';
import 'package:playdown_desktop/state/lost.dart';
import 'package:playdown_desktop/state/panes.dart';
import 'package:playdown_desktop/state/terminals.dart';
import 'package:playdown_desktop/state/window.dart';
import 'package:playdown_desktop/state/window_keep.dart';
import 'package:playdown_desktop/state/windows.dart';
import 'package:playdown_desktop/state/work.dart';
import 'package:playdown_mobile/app/di/di.dart';
import 'package:playdown_mobile/data/cubits.dart' show ChatViewCubit;
import 'package:playdown_mobile/data/sync/chat_sync.dart' show ChatSync, ChatSyncHub;

import 'demo.dart';

void main() {
  if (demoEngine == null) return test('after a crash', () {}, skip: 'PLAYDOWN_DEMO_ENGINE is not set');

  test('after a crash: some are opened again, the others forgotten', () async {
    final demo = await Demo.start(scenario: 'lost');
    addTearDown(demo.end);
    final lost = demo.deps.read<LostCubit>(), sessions = demo.deps.read<SessionsCubit>();
    await until(() => lost.state.sessions.isNotEmpty, 'the lost ones');
    expect((lost.state.crashed, lost.state.sessions.length), (true, 7));
    final c2 = lost.state.sessions.firstWhere((s) => s.id == 'c2');
    expect((c2.kind, c2.place), (SessionKind.chat, const Place('mac', '~/proj')));
    expect(sessions.state, isEmpty);
    await lost.reopen(['t1', 'c2']);
    expect(lost.state.sessions, isEmpty);
    await until(() => sessions.find(const SessionRef('mac', 'c2')) != null, 'the chat');
    await until(() => demo.deps.read<TerminalsCubit>().find('t1') != null, 'the terminal');
    expect(sessions.state, hasLength(1));
  });

  test('all are open again after the engine stopped, with what was said', () async {
    final demo = await Demo.start(real: true), deps = demo.deps;
    addTearDown(demo.end);
    final sessions = deps.read<SessionsCubit>(), lost = deps.read<LostCubit>(), terms = deps.read<TerminalsCubit>();
    final windows = deps.read<WindowsCubit>(), hub = deps.read<ChatSyncHub>();
    Directory('${demo.home.path}.of/web-shop').createSync();
    final shop = await deps.read<PlacesCubit>().real(Place('mac', '${demo.home.path}.of/web-shop'));
    windows.openWork(shop);
    final window = deps.read<WindowCubit>(windows.frontWork!);
    final one = await sessions.start(place: shop, prompt: 'keep this'),
        two = await sessions.start(place: shop, prompt: 'and this');
    final shell = await terms.open(shop);
    window
      ..openTab(ChatTab(one))
      ..openBeside(ChatTab(two));
    await until(() => window.state.bench.dock.contains(shell), 'the terminal in the dock');
    final view = deps.lease<ChatViewCubit>(one.chat), sync = deps.lease<ChatSync>(one.chat);
    String said() => [for (final t in view.it.state.turns) '${t.json}'].join();
    await until(() => said().contains('You said: keep this'), 'the answer');
    // One without a conversation is not kept by the engine.
    await until(() => sessions.state.every((s) => s.state != SessionState.work), 'the end of the turns');
    expect(window.state.panes.leaves, hasLength(2));

    // The chat of the tab, as its pane leaves it in memory when the tab goes.
    view.release();
    sync.release();
    await deps.read<EngineCubit>().stop();
    await deps.read<LocalEngine>().program.ended();
    deps.read<EngineCubit>().start();
    await until(() => lost.state.sessions.length == 3, 'the lost ones');
    await until(() => window.state.panes.allTabs.isEmpty && window.state.bench.dock.isEmpty, 'an empty window');
    await reopenLost(deps, window, lost.state.sessions);
    expect(window.state.panes.leaves, hasLength(2));
    expect(window.state.panes.allTabs, [ChatTab(one), ChatTab(two)]);
    expect(window.state.bench.dock, [shell]);
    expect(window.state.dock, isTrue);
    final again = deps.lease<ChatViewCubit>(one.chat), its = deps.lease<ChatSync>(one.chat);
    await until(() => [for (final t in again.it.state.turns) '${t.json}'].join().contains('You said: keep this'), 'it');
    expect(hub.held(one.chat), isNotNull);
    again.release();
    its.release();
  });

  test('the app was closed too: its tabs wait for the answer', () async {
    const proj = Place('mac', '~/proj'), chat = ChatTab(SessionRef('mac', 'c2'));
    final before = WindowState(
      place: proj,
      benches: {
        proj: Bench(
          panes: Panes.beside(const [
            [chat],
            [FileTab('README.md'), TerminalTab('t1')],
          ]),
        ),
      },
    );
    final demo = await Demo.start(
      scenario: 'lost',
      setups: [
        put<Keep>(
          Keep()
            ..['windows'] = [
              {'id': 'w1', 'front': true, ...windowJson(before)},
            ],
        ),
        // As the app does it: before the engine has said anything.
        (d) => scheduleMicrotask(d.read<WindowsCubit>().openKept),
      ],
    );
    addTearDown(demo.end);
    final lost = demo.deps.read<LostCubit>(), window = demo.deps.read<WindowCubit>('w1');
    List<PaneTab> tabs() => window.state.panes.allTabs.toList();
    await until(() => lost.state.sessions.isNotEmpty, 'the lost ones');
    await until(() => !tabs().any((t) => t is! FileTab), 'tabs with nothing in them closed: ${tabs()}');
    await reopenLost(demo.deps, window, lost.state.sessions);
    expect(tabs(), contains(chat));
    expect(tabs(), contains(const TerminalTab('t1')));
    expect(window.state.panes.leaves, hasLength(2));
    expect(window.state.bench.dock, isNot(contains('t1')));
  });
}
