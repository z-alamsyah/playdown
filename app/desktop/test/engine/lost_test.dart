// After a crash: what was open is offered, in a window too.

import 'package:flutter_test/flutter_test.dart';
import 'package:playdown_desktop/data/models.dart';
import 'package:playdown_desktop/state/lost.dart';
import 'package:playdown_desktop/state/terminals.dart';
import 'package:playdown_desktop/state/work.dart';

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
}
