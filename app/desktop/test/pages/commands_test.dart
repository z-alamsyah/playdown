import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:playdown_desktop/commands/commands.dart';
import 'package:playdown_desktop/commands/run_at.dart';
import 'package:playdown_desktop/data/models.dart';
import 'package:playdown_desktop/dialogs/dialogs.dart';
import 'package:playdown_desktop/state/commands.dart';
import 'package:playdown_desktop/state/files.dart';
import 'package:playdown_desktop/state/panes.dart';
import 'package:playdown_desktop/state/terminals.dart';
import 'package:playdown_desktop/state/windows.dart';
import 'package:playdown_desktop/state/lost.dart';
import 'package:playdown_desktop/state/work.dart';

import '../support/harness.dart';

class _Native extends NativeWindows {
  int quits = 0;
  @override
  void quit() => quits++;
}

void main() {
  Future<void> keys(WidgetTester tester, LogicalKeyboardKey key, {bool shift = false}) async {
    await tester.sendKeyDownEvent(LogicalKeyboardKey.metaLeft);
    if (shift) await tester.sendKeyDownEvent(LogicalKeyboardKey.shiftLeft);
    await tester.sendKeyEvent(key);
    if (shift) await tester.sendKeyUpEvent(LogicalKeyboardKey.shiftLeft);
    await tester.sendKeyUpEvent(LogicalKeyboardKey.metaLeft);
  }

  testWindow('the palette finds, moves and opens', (tester) async {
    final app = await pumpWindow(tester);
    await keys(tester, LogicalKeyboardKey.keyP);
    await app.settle();
    await tester.enterText(find.byType(EditableText).last, 'client');
    await app.settle();
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await app.settle();
    expect(app.window.state.file, 'src/api/client.ts');

    app.run('go.command');
    await app.settle();
    await tester.enterText(find.byType(EditableText).last, 'theme dim');
    await app.settle();
    await tester.sendKeyEvent(LogicalKeyboardKey.arrowDown);
    await tester.sendKeyEvent(LogicalKeyboardKey.arrowUp);
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await app.settle();
    expect(app.read<SettingsCubit>().get(Settings.theme), ThemePick.dimmed);

    app.run('go.line');
    await app.settle();
    await tester.enterText(find.byType(EditableText).last, '4:2');
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await app.settle();
    final v = app.window.state.fileView('src/api/client.ts');
    expect((v.line, v.column), (4, 2));

    app.run('go.search');
    await app.settle();
    await tester.enterText(find.byType(EditableText).last, 'zzzz');
    await app.settle();
    expect(find.text('No files, sessions or commands match.'), findsOneWidget);
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await app.settle();
    expect(app.window.state.popup, isNull);
  });

  testWindow('under a question no other command runs', (tester) async {
    final app = await pumpWindow(tester);
    app.window.open(Popup('ask', dim: true, (_) => const SizedBox()));
    final at = CommandContext(app.deps, app.windowId);
    expect(mayRun(at, 'terminal.new'), isFalse);
    expect(mayRun(at, 'app.quit'), isTrue);
  });

  testWindow('the switcher opens folders and asks about unsaved files', (tester) async {
    final app = await pumpWindow(tester);
    app.read<FilesCubit>().save(webApp, 'src/api/paging.ts');
    app.read<FilesCubit>().edit(webApp, 'README.md', 'changed');
    app.run('place.open');
    await app.settle();
    await tester.tap(find.text('docs-site').last);
    await app.settle();
    expect(find.text('Open “docs-site” in this window?'), findsOneWidget);
    await tester.tap(find.text('Save and open'));
    await app.settle();
    expect(app.window.state.place, docsSite);
    expect(app.read<FilesCubit>().of(webApp).text('README.md'), 'changed');
    expect(app.read<FilesCubit>().of(webApp).drafts, isEmpty);

    app.run('place.open');
    await app.settle();
    app.run('place.open');
    await app.settle();
    await tester.enterText(find.byType(EditableText).last, '~/code/new');
    await app.settle();
    await tester.tap(find.text('Open'));
    await app.settle();
    expect(app.window.state.place?.name, 'new');
  });

  testWindow('quitting asks about files, then sessions', (tester) async {
    final native = _Native();
    final app = await pumpWindow(tester, setups: [(d) => d.lazy<NativeWindows>((_) => native)]);
    app.read<SettingsCubit>().set(QuitSettings.background, false);
    app.read<FilesCubit>().edit(webApp, 'README.md', 'x');
    app.run('app.quit');
    await app.settle();
    await tester.tap(find.text('Discard changes'));
    await app.settle();
    expect(app.read<FilesCubit>().of(webApp).drafts, isEmpty);
    expect(find.text('Quit Playdown?'), findsOneWidget);
    await tester.tap(find.text('Cancel'));
    await app.settle();
    expect(native.quits, 0);
    app.run('app.quit');
    await app.settle();
    await tester.tap(find.text('Keep running in background'));
    await app.settle();
    expect(native.quits, 1);
    app.read<SettingsCubit>().set(QuitSettings.pick, QuitPick.keep);
    app.run('app.quit');
    await app.settle();
    expect(native.quits, 2);
  });

  testWindow('closing the last window of a folder asks about its files', (tester) async {
    final app = await pumpWindow(tester, secondWindow: true);
    app.read<FilesCubit>().edit(webApp, 'README.md', 'x');
    app.run('window.close');
    await app.settle();
    expect(find.textContaining('Your changes are lost'), findsOneWidget);
    await tester.tap(find.text('Cancel'));
    await app.settle();
    expect(app.read<WindowsCubit>().state.work, hasLength(2));
  });

  testWindow('a tab moves to a new window', (tester) async {
    final app = await pumpWindow(tester);
    app.window.openFile('docs/plan.md');
    await app.settle();
    app.run('window.moveTab');
    await app.settle();
    final windows = app.read<WindowsCubit>().state;
    expect(app.read<WindowCubit>(windows.active).state.panes.allTabs, [const FileTab('docs/plan.md')]);
    expect(app.window.state.panes.allTabs, isNot(contains(const FileTab('docs/plan.md'))));
  });

  testWindow('a running terminal is asked about', (tester) async {
    final app = await pumpWindow(tester);
    final done = endTerminal(app.deps, app.window, 'dev');
    await app.settle();
    await tester.tap(find.text('End terminal'));
    await app.settle();
    expect(await done, isTrue);
    expect(app.read<TerminalsCubit>().find('dev'), isNull);
    expect(app.read<SessionsCubit>().find(pnpmDev), isNull);
  });

  testWindow('the menu bar has every command once', (tester) async {
    late List<PlatformMenuItem> menus;
    final app = await pumpPiece(
      tester,
      Builder(
        builder: (context) {
          menus = buildMenus(context);
          return const SizedBox();
        },
      ),
    );
    final names = <String>[], keys = <String>[];
    void walk(PlatformMenuItem i) {
      if (i is PlatformMenu) {
        i.menus.forEach(walk);
      } else if (i is PlatformMenuItemGroup) {
        i.members.forEach(walk);
      } else if (i is! PlatformProvidedMenuItem) {
        names.add(i.label.replaceFirst('✓ ', ''));
        if (i.shortcut case final SingleActivator s) keys.add(keysLabel(s));
      }
    }

    menus.forEach(walk);
    expect(menus.map((m) => (m as PlatformMenu).label), [
      'Playdown', 'File', 'Edit', 'View', 'Session', 'Terminal', 'Go', 'Window', 'Help', //
    ]);
    expect(keys.toSet(), hasLength(keys.length), reason: '$keys');
    const elsewhere = {'theme.auto', 'theme.dark', 'theme.dimmed', 'theme.light', 'devices.pair'};
    for (final c in app.read<Commands>().all) {
      if (elsewhere.contains(c.id)) continue;
      expect(names.where((n) => n == c.title), hasLength(1), reason: c.id);
    }
  });

  testWindow('start screen opens a recent folder; the engine comes back', (tester) async {
    final app = await pumpWindow(tester, place: null);
    await tester.tap(find.text('api').first);
    await app.settle();
    expect(app.window.state.place, apiMac);
    app.read<EngineCubit>().show(EngineState.failed);
    await app.settle();
    await tester.tap(find.text('Try again'));
    await app.settle(const Duration(seconds: 2));
    expect(app.read<EngineCubit>().state, EngineState.ready);
  });

  testWindow('sessions of before a crash are offered', (tester) async {
    final app = await pumpWindow(tester), lost = app.read<LostCubit>();
    app.read<EngineCubit>().show(EngineState.restarted);
    lost.pretend(
      const Lost(
        crashed: true,
        sessions: [
          LostSession('c1', 'Paging', webApp, SessionKind.chat),
          LostSession('t9', 'build', apiMac, SessionKind.terminal),
        ],
      ),
    );
    await app.settle();
    // It asks by itself.
    expect(find.text('Open your last sessions?'), findsOneWidget);
    expect(find.textContaining('stopped unexpectedly'), findsOneWidget);
    await app.shot('lost-ask');
    // Closed without an answer: a band is left.
    app.window.closePopup();
    await app.settle();
    await app.shot('lost-band');
    expect(find.textContaining('2 sessions were open'), findsOneWidget);
    await tester.tap(find.text('Open again…'));
    await app.settle();
    await tester.tap(find.text('Choose…'));
    await app.settle();
    expect(find.text('Open 2'), findsOneWidget);
    await tester.tap(find.text('build'));
    await app.settle();
    await app.shot('lost');
    await tester.tap(find.text('Open 1'));
    await app.settle(const Duration(seconds: 4));
    expect(lost.state.sessions, isEmpty);
    expect(find.text('Open again…'), findsNothing);
    // And no.
    lost.pretend(const Lost(sessions: [LostSession('c1', 'Paging', webApp, SessionKind.chat)]));
    await app.settle();
    await tester.tap(find.text('No').last);
    await app.settle();
    expect(lost.state.sessions, isEmpty);
    expect(app.window.state.popup, isNull);
  });

  testWindow('no access to a folder covers only its windows', (tester) async {
    final app = await pumpWindow(tester);
    app.read<EngineCubit>().show(EngineState.noAccess);
    await app.settle();
    expect(find.textContaining('cannot read'), findsOneWidget);
    await tester.tap(find.text('Close').last);
    await app.settle();
    expect(app.read<EngineCubit>().state, EngineState.ready);
  });
}
