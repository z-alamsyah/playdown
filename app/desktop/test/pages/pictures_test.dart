// Pictures of every main state, to lay next to the design.

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:playdown_desktop/activity/activity.dart';
import 'package:playdown_desktop/devices/device_state.dart';
import 'package:playdown_desktop/dialogs/dialogs.dart';
import 'package:playdown_desktop/state/files.dart';
import 'package:playdown_desktop/state/windows.dart';
import 'package:playdown_desktop/state/work.dart';

import '../support/harness.dart';

void main() {
  for (final theme in [ThemePick.dark, ThemePick.light]) {
    final t = theme == ThemePick.dark ? '' : '-light';
    testWindow('sessions$t', (tester) async {
      final app = await pumpWindow(tester, theme: theme, secondWindow: true);
      app.window.show(MainView.sessions);
      await app.settle();
      await app.shot('sessions$t');
      if (t.isNotEmpty) return;
      app.run('agent.new');
      await app.settle();
      await app.shot('sessions-new');
    });
    testWindow('devices$t', (tester) async {
      final app = await pumpWindow(tester, theme: theme);
      app.window.show(MainView.devices);
      await app.settle();
      await app.shot('devices-mini$t');
      if (t.isNotEmpty) return;
      for (final id in ['mac', 'studio', 'iphone']) {
        showDevice(app.window, app.deps, id);
        await app.settle();
        await app.shot('devices-$id');
      }
      app.run('devices.pair');
      await app.settle();
      await app.shot('devices-pair');
      for (var i = 0; i < 6; i++) {
        await tester.pump(const Duration(seconds: 1));
      }
      await app.settle();
      await app.shot('devices-approve');
    });
    testWindow('settings$t', (tester) async {
      final app = await pumpWindow(tester, theme: theme, kind: WindowKind.settings, size: const Size(900, 816));
      for (final s in [
        'General', 'Editor', 'Terminal', 'Shortcuts', 'Updates', 'Accounts and limits', 'Agent setup', 'Voice', //
      ]) {
        if (t.isNotEmpty && s != 'General' && s != 'Agent setup') continue;
        app.read<WindowsCubit>().openSettings(s);
        await app.settle();
        await app.shot('settings-${s.split(' ').first}$t');
      }
      if (t.isNotEmpty) return;
      app.read<WindowsCubit>().openSettings('Agent setup');
      await app.settle();
      await tester.tap(find.text('release-notes'));
      await app.settle();
      await app.shot('settings-Agent-row');
      await tester.tap(find.bySemanticsLabel(RegExp('^Codex reads it: release-notes')));
      await app.settle();
      await app.shot('settings-Agent-remove');
    });
    testWindow('commands$t', (tester) async {
      final app = await pumpWindow(tester, theme: theme);
      app.run('go.search');
      await app.settle();
      await tester.enterText(find.byType(EditableText).last, 'pag');
      await app.settle();
      await app.shot('palette$t');
      app.window.closePopup();
      if (t.isNotEmpty) return;
      app.run('agent.skills');
      await app.settle();
      await app.shot('skills');
      app.window.closePopup();
      app.run('place.open');
      await app.settle();
      await app.shot('place');
      app.run('place.open');
      await app.settle();
      await app.shot('folder');
      app.window.closePopup();
      app.read<FilesCubit>().edit(webApp, 'README.md', 'x');
      app.run('app.quit');
      await app.settle();
      await app.shot('quit-files');
      await tester.tap(find.text('Save all'));
      await app.settle();
      await app.shot('quit');
      app.window.closePopup();
      await app.settle();
      app.run('agent.new');
      await app.settle();
      await app.shot('new-work');
      app.window.closePopup();
      app.window.showDetails(wave);
      await app.settle();
      await app.shot('details');
      app.window.showDetails(null);
      await app.settle();
      await app.shot('work');
    });
  }

  testWindow('start and engine', (tester) async {
    final app = await pumpWindow(tester, place: null);
    await app.shot('start');
    app.read<SettingsCubit>().set(claudeState, ClaudeState.missing);
    await app.settle();
    await app.shot('start-no-claude');
    app.window.openPlace(docsSite);
    app.window.panes((p) => p.map((_) => null));
    await app.settle();
    await app.shot('no-tabs');
    for (final s in EngineState.values) {
      if (s == EngineState.ready) continue;
      app.read<EngineCubit>().show(s);
      await app.settle();
      if (const {EngineState.reconnecting, EngineState.failed, EngineState.updateWaiting}.contains(s)) {
        await app.shot('engine-${s.name}');
      }
    }
  });

  testWindow('right column folded', (tester) async {
    final app = await pumpPiece(
      tester,
      const SizedBox(width: 272, height: 836, child: ActivityColumn()),
      size: const Size(272, 836),
    );
    await app.shot('activity');
    await tester.tap(find.bySemanticsLabel('Hide MacBook load'));
    await app.settle();
    expect(find.text('34%'), findsOneWidget);
    await app.shot('activity-folded');
  });

  testWindow('narrow window', (tester) async {
    final app = await pumpWindow(tester, size: const Size(760, 620), place: null);
    for (final v in [MainView.sessions, MainView.devices]) {
      app.window.show(v);
      await app.settle();
      await app.shot('narrow-${v.name}');
    }
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
  });
}
