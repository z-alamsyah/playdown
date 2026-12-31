// An engine that has only terminals: nothing is shown of what it cannot do.

import 'package:flutter/widgets.dart' show Scrollable;
import 'package:flutter_test/flutter_test.dart';
import 'package:playdown_desktop/activity/activity.dart' show ActivityColumn;
import 'package:playdown_desktop/data/caps.dart';
import 'package:playdown_desktop/data/models.dart';
import 'package:playdown_desktop/devices/devices.dart' show showDevice;
import 'package:playdown_desktop/kit/kit.dart' show Btn, Switcher;
import 'package:playdown_desktop/sessions/sessions.dart' show openNewAgent;
import 'package:playdown_desktop/commands/commands.dart' show openPalette;
import 'package:playdown_desktop/state/accounts.dart';
import 'package:playdown_desktop/state/commands.dart';
import 'package:playdown_desktop/state/terminals.dart';
import 'package:playdown_desktop/state/windows.dart';
import 'package:playdown_desktop/state/work.dart' show LimitsCubit;
import 'package:playdown_mobile/app/di/di.dart';

import 'support/harness.dart';

final _few = <Setup>[
  put<Caps>(
    Caps(
      without: const {Cap.chat, Cap.files, Cap.load, Cap.limits, Cap.awake, Cap.setup, Cap.update, Cap.voice},
      imports: '',
    ),
  ),
];

void main() {
  testWindow('limits that nobody reads yet: where to connect them', (t) async {
    final app = await pumpWindow(
      t,
      place: const Place('mac', '~/code/other'),
      setups: [
        put<LimitsCubit>(LimitsCubit.of(const [])),
        put<AccountsCubit>(AccountsCubit.of(const Accounts(claude: ClaudeState.ready))),
      ],
    );
    // The sample has so many sessions that it is below the window.
    await t.scrollUntilVisible(
      find.text('Not connected.'),
      200,
      scrollable: find.descendant(of: find.byType(ActivityColumn), matching: find.byType(Scrollable)).first,
    );
    await app.settle();
    await app.shot('no-limits');
    expect(find.text('Not connected.'), findsOneWidget);
    await t.tap(find.text('Connect'));
    await app.settle();
    expect(app.read<WindowsCubit>().state.settings, 'Accounts and limits');
  });

  testWindow('limits that are connected and not there yet: why', (t) async {
    const locked = Provider('claude', 'Claude Code', on: true, locked: true);
    final app = await pumpWindow(
      t,
      place: const Place('mac', '~/code/other'),
      setups: [
        put<LimitsCubit>(LimitsCubit.of(const [])),
        put<AccountsCubit>(AccountsCubit.of(const Accounts(claude: ClaudeState.ready, reader: true, quota: locked))),
      ],
    );
    await t.scrollUntilVisible(
      find.text('Login is in the Keychain.'),
      200,
      scrollable: find.descendant(of: find.byType(ActivityColumn), matching: find.byType(Scrollable)).first,
    );
    await app.settle();
    await t.tap(find.text('Details'));
    await app.settle();
    expect(app.read<WindowsCubit>().state.settings, 'Accounts and limits');
  });

  testWindow('the work view without files, chats and meters', (t) async {
    final app = await pumpWindow(t, place: const Place('mac', '~/code/other'), setups: _few);
    expect(find.text('Files'), findsNothing);
    expect(find.text('Limits'), findsNothing);
    expect(find.text('May sleep'), findsNothing);
    expect(find.text('History'), findsNothing);
    expect(find.text('Find file'), findsNothing);
    expect(find.text('New terminal'), findsOneWidget);
    expect(find.text('Search sessions, commands'), findsOneWidget);
    await app.shot('few-work');

    // Its commands are off, also by their keys.
    final all = app.read<Commands>(), at = CommandContext(app.deps, app.windowId);
    for (final id in ['go.file', 'edit.findInFiles', 'file.new', 'view.left', 'app.updates', 'session.resume']) {
      expect(all.run(id, at), isFalse, reason: id);
    }
    openPalette(app.window);
    await app.settle();
    expect(find.text('New file'), findsNothing);
    app.window.closePopup();
    await app.settle();
  });

  testWindow('a new agent runs in a terminal', (t) async {
    final app = await pumpWindow(t, place: const Place('mac', '~/code/other'), setups: _few);
    openNewAgent(app.window);
    await app.settle();
    expect(find.text('Mode'), findsNothing);
    expect(find.text('Open as'), findsNothing);
    await app.shot('few-agent');
    final before = app.read<TerminalsCubit>().state.length;
    await t.tap(find.widgetWithText(Btn, 'Start'));
    await app.settle();
    expect(app.read<TerminalsCubit>().state.length, before + 1);
    // It has no chat to go on in.
    expect(find.text('Show as chat'), findsNothing);
    expect(find.text('Agent in a terminal'), findsNothing);
  });

  testWindow('sessions, this computer and Settings', (t) async {
    final app = await pumpWindow(t, setups: _few);
    app.window.show(MainView.sessions);
    await app.settle();
    expect(find.text('Past'), findsNothing);
    await app.shot('few-sessions');
    showDevice(app.window, app.deps, 'mac');
    await app.settle();
    expect(find.text('Load'), findsNothing);
    expect(find.text('Top processes'), findsNothing);
    expect(find.text('Remote access'), findsOneWidget);
    await app.shot('few-device');
  });

  testWindow('sections of Settings', (t) async {
    final app = await pumpWindow(t, kind: WindowKind.settings, setups: _few);
    for (final later in ['Editor', 'Updates', 'Accounts and limits', 'Agent setup', 'Voice']) {
      expect(find.text(later), findsOneWidget, reason: later);
    }
    expect(find.text('Soon'), findsNWidgets(5));
    expect(find.text('Keep this Mac awake'), findsNothing);
    expect(find.text('Files column'), findsNothing);
    expect(find.text('Shortcuts'), findsOneWidget);
    await app.shot('few-settings');
    // One that is not there yet says what will be in it, and does nothing.
    app.read<WindowsCubit>().openSettings('Voice');
    await app.settle();
    expect(find.textContaining('later version of the engine'), findsOneWidget);
    expect(find.text('Hold right Option to talk'), findsOneWidget);
    expect(find.byType(Switcher), findsNothing);
    await app.shot('few-voice');
  });
}
