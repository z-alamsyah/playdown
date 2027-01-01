// The engine hears which messages of a chat wait.

import 'package:flutter_test/flutter_test.dart';
import 'package:playdown_desktop/data/models.dart';
import 'package:playdown_desktop/data/sample/engine.dart';
import 'package:playdown_desktop/state/panes.dart';
import 'package:playdown_desktop/state/work.dart';
import 'package:playdown_mobile/app/di/di.dart';
import 'package:playdown_mobile/data/sync/chat_sync.dart' show ChatSync;
import 'package:playdown_mobile/data/sync/models.dart' show PendingSend, SendState;

import '../support/harness.dart';

class _Heard extends SampleEngine {
  final told = <(SessionRef, List<String>?)>[];

  @override
  void waits(SessionRef ref, List<PendingSend>? sends) => told.add((
    ref,
    sends == null
        ? null
        : [
            for (final s in sends)
              if (s.state == SendState.queued) s.text,
          ],
  ));
}

void main() {
  testWindow('a message that waits is told, and that its chat closed', (tester) async {
    final heard = _Heard();
    final app = await pumpWindow(tester, setups: [put<SampleEngine>(heard)]);
    final ref = app
        .read<SessionsCubit>()
        .state
        .firstWhere((s) => s.state == SessionState.work && s.ref.node == 'mac')
        .ref;
    app.window.openSession(ref);
    await app.settle();
    final sync = app.deps.lease<ChatSync>(ref.chat);
    final waits = sync.it.send('and the docs', queue: true)!;
    await app.settle();
    final last = heard.told.last;
    expect(last.$1, ref);
    expect(last.$2, ['and the docs']);
    // One that waits would keep the chat for ever.
    sync.it.discard(waits.cid);
    sync.release();
    app.window.closeTab(app.window.state.panes.focused, ChatTab(ref));
    await app.settle();
    expect(heard.told.last.$2, isNull);
    // The phone's chat stays a minute after its screen.
    await tester.pump(const Duration(minutes: 1, seconds: 1));
  });
}
