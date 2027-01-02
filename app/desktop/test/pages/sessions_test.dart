import 'package:flutter/gestures.dart' show kSecondaryButton;
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:playdown_desktop/commands/commands.dart' show openPastSessions;
import 'package:playdown_desktop/commands/palette.dart';
import 'package:playdown_desktop/data/models.dart';
import 'package:playdown_desktop/kit/kit.dart';
import 'package:playdown_desktop/sessions/actions.dart';
import 'package:playdown_desktop/sessions/past_row.dart';
import 'package:playdown_desktop/sessions/session_row.dart';
import 'package:playdown_desktop/state/panes.dart';
import 'package:playdown_desktop/state/windows.dart';
import 'package:playdown_desktop/state/work.dart';

import '../support/harness.dart';

void main() {
  Future<TestApp> page(WidgetTester tester) async {
    final app = await pumpWindow(tester);
    app.window.show(MainView.sessions);
    await app.settle();
    return app;
  }

  Finder row(String name) => find.ancestor(of: find.text(name), matching: find.byType(SessionRow));

  testWindow('filters by state, folder and name', (tester) async {
    final app = await page(tester);
    expect(find.byType(SessionRow), findsNWidgets(8));
    await tester.tap(find.bySemanticsLabel(RegExp(r'^Needs you')).first);
    await app.settle();
    expect(find.byType(SessionRow), findsNWidgets(2));
    await tester.tap(find.bySemanticsLabel(RegExp('^All sessions')));
    await tester.enterText(find.byType(EditableText).first, 'paging');
    await app.settle();
    expect(find.byType(SessionRow), findsOneWidget);
    await tester.enterText(find.byType(EditableText).first, 'nothing like it');
    await app.settle();
    expect(find.text('No sessions match.'), findsOneWidget);
  });

  testWindow('answers, opens, renames and ends from the row', (tester) async {
    final app = await page(tester);
    await tester.tap(find.descendant(of: row('Rewrite intro'), matching: find.text('Allow')));
    await app.settle();
    expect(app.read<SessionsCubit>().find(intro)!.state, isNot(SessionState.ask));

    await tester.tap(find.text('Fix paging'), buttons: kSecondaryButton);
    await app.settle();
    await tester.tap(find.text('Rename…'));
    await app.settle();
    await tester.enterText(find.byType(EditableText).last, 'Paging fixed');
    await tester.tap(find.text('Rename'));
    await app.settle();
    expect(find.text('Paging fixed'), findsOneWidget);

    await tester.tap(find.text('Paging fixed'), buttons: kSecondaryButton);
    await app.settle();
    await tester.tap(find.text('End session'));
    await app.settle();
    await tester.tap(find.text('End session'));
    await app.settle();
    expect(app.read<SessionsCubit>().find(fixPaging), isNull);
    // It is a past one now, and goes on from there.
    expect(find.text('Paging fixed'), findsOneWidget);
    await tester.tap(find.text('Paging fixed'));
    await app.settle();
    await tester.tap(find.text('Resume'));
    await app.settle();
    expect(app.window.state.view, MainView.work);
    expect(app.read<SessionsCubit>().state.any((s) => s.name == 'Paging fixed'), isTrue);
    expect(app.read<SettingsCubit>().get(endedSessions), isEmpty);
  });

  testWindow('every row has a button that ends it, after a question', (tester) async {
    final app = await page(tester);
    final end = find.descendant(of: row('Fix paging'), matching: find.text('End'));
    expect(find.text('End'), findsNWidgets(8));
    await app.shot('sessions-end');
    await tester.tap(end);
    await app.settle();
    expect(app.read<SessionsCubit>().find(fixPaging), isNotNull);
    await tester.tap(find.text('End session'));
    await app.settle();
    expect(app.read<SessionsCubit>().find(fixPaging), isNull);
    expect(app.window.state.view, MainView.sessions);
  });

  for (final zoom in [1.0, 1.1, 1.2, 1.3]) {
    testWindow('a selected row fits in the smallest window, zoomed to $zoom', (tester) async {
      // Only what this page draws: the cards of the Work view behind it do not
      // fit either, which is another matter.
      final bad = <String>[], others = FlutterError.onError;
      FlutterError.onError = (e) {
        final said = e.toString();
        if (!said.contains('overflowed')) return others?.call(e);
        if (said.contains('lib/sessions/')) bad.add(said.split('\n').firstWhere((l) => l.contains('overflowed')));
      };
      addTearDown(() => FlutterError.onError = others);
      final app = await pumpWindow(tester, size: const Size(Sz.windowMinWidth, 876));
      app.read<SettingsCubit>().set(Settings.zoom, zoom);
      app.window.show(MainView.sessions);
      await app.settle();
      await tester.tap(find.text('Fix paging'));
      await app.settle();
      await app.shot('session-selected-$zoom');
      final open = tester.getRect(find.text('Open here')), end = tester.getRect(find.text('New window'));
      expect(end.right, lessThan(tester.getRect(find.descendant(of: row('Fix paging'), matching: find.text('End'))).left));
      expect(open.left, greaterThan(tester.getRect(find.text('Fix paging')).left));

      await tester.tap(find.bySemanticsLabel(RegExp('^Past')).first);
      await app.settle();
      await tester.tap(find.text('Add CSV export to orders'));
      await app.settle();
      await app.shot('past-selected-$zoom');
      await tester.tap(find.text('Resume'));
      await app.settle();
      expect(app.window.state.view, MainView.work);
      FlutterError.onError = others;
      expect(bad, isEmpty);
    });
  }

  testWindow('past sessions are in the same list', (tester) async {
    final app = await page(tester);
    expect(find.text('History'), findsNothing);
    await tester.tap(find.bySemanticsLabel(RegExp('^Past')).first);
    await app.settle();
    expect(find.byType(SessionRow), findsNothing);
    expect(find.byType(PastRow), findsNWidgets(10), reason: 'the newest; the others with All');
    await tester.enterText(find.byType(EditableText).first, 'pnpm');
    await app.settle();
    expect(find.byType(PastRow), findsOneWidget);
    await tester.tap(find.text('Upgrade to pnpm 9'));
    await app.settle();
    await app.shot('sessions-past');
    await tester.tap(find.text('Open as terminal'));
    await app.settle();
    expect(app.read<SessionsCubit>().state.first.kind, SessionKind.terminal);
    // A fork leaves the old one where it was.
    app.window.show(MainView.sessions);
    await app.settle();
    await tester.scrollUntilVisible(find.text('Fix flaky paging test'), 200, scrollable: find.byType(Scrollable).last);
    await tester.tap(find.text('Fix flaky paging test'));
    await app.settle();
    await tester.tap(find.text('Fork'));
    await app.settle();
    expect(app.window.state.view, MainView.work);
    expect(app.read<HistoryCubit>().state.any((h) => h.name == 'Fix flaky paging test'), isTrue);
  });

  testWindow('all past sessions in a popup, to search', (tester) async {
    final app = await page(tester);
    await tester.tap(find.bySemanticsLabel(RegExp('^Past')).first);
    await app.settle();
    expect(find.text('Set up CI for docs'), findsNothing);
    await tester.tap(find.text('All'));
    await app.settle();
    expect(find.byType(PaletteRow), findsNWidgets(12));
    await app.shot('past-all');
    await tester.sendKeyEvent(LogicalKeyboardKey.arrowUp);
    await app.settle();
    expect(tester.widget<PaletteRow>(find.byType(PaletteRow).last).current, isTrue);
    await tester.enterText(find.byType(EditableText).last, 'ci docs');
    await app.settle();
    expect(find.byType(PaletteRow), findsOneWidget);
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await app.settle();
    expect(app.window.state.popup, isNull);
    expect(app.window.state.view, MainView.work);
    expect(app.read<SessionsCubit>().state.any((s) => s.name == 'Set up CI for docs'), isTrue);
    expect(app.read<HistoryCubit>().state.any((h) => h.name == 'Set up CI for docs'), isFalse);
  });

  testWindow('a conversation is found by its ID and words, also while it is open', (tester) async {
    final app = await page(tester);
    final s = app.read<SessionsCubit>().state.firstWhere((s) => s.place == webApp && s.kind == SessionKind.chat);
    app.read<HistoryCubit>().emit([
      HistoryEntry('0a1b-open', s.name, 'Today', webApp, 9, open: s.ref.id, words: 'digest the plan'),
      const HistoryEntry('0c2d-past', 'Old one', 'Mon', webApp, 3, words: 'zebra crossing'),
    ]);
    await app.settle();
    final filter = find.byType(EditableText).first;
    await tester.enterText(filter, '0a1b-open');
    await app.settle();
    expect(find.byType(SessionRow), findsOneWidget);
    await tester.enterText(filter, 'zebra');
    await app.settle();
    expect(find.byType(SessionRow), findsNothing);
    expect(find.text('Old one'), findsOneWidget);
    openPastSessions(app.window);
    await app.settle();
    expect(find.byType(PaletteRow), findsOneWidget);
    await tester.enterText(find.byType(EditableText).last, '0a1b-open');
    await app.settle();
    expect(find.descendant(of: find.byType(PaletteRow), matching: find.text('Open')), findsOneWidget);
    await app.shot('past-open');
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await app.settle();
    expect(app.window.state.session, s.ref);
  });

  testWindow('many past sessions: the keys reach those out of sight', (tester) async {
    final app = await page(tester);
    app.read<HistoryCubit>().emit([
      for (var i = 0; i < 300; i++)
        HistoryEntry('m$i', 'Past number $i', 'Mon', app.read<PlacesCubit>().state.first, i),
    ]);
    await app.settle();
    await tester.tap(find.text('All'));
    await app.settle();
    expect(find.byType(PaletteRow).evaluate().length, lessThan(40));
    await tester.sendKeyEvent(LogicalKeyboardKey.arrowUp);
    await app.settle();
    Finder at(int i) =>
        find.descendant(of: find.byType(PaletteRow), matching: find.text('Past number $i')).hitTestable();
    expect(at(299), findsOneWidget);
    await tester.sendKeyEvent(LogicalKeyboardKey.arrowDown);
    await app.settle();
    expect(at(0), findsOneWidget);
    await tester.tap(at(1), buttons: kSecondaryButton);
    await app.settle();
    await tester.tap(find.text('Fork'));
    await app.settle();
    expect(app.window.state.popup, isNull);
    expect(app.read<HistoryCubit>().state, hasLength(300));
  });

  testWindow('opens in a tab or a new window', (tester) async {
    final app = await page(tester);
    await tester.tap(find.text('Rate-limit tests'));
    await app.settle();
    await tester.tap(find.text('New window'));
    await app.settle();
    final windows = app.read<WindowsCubit>().state;
    expect(windows.work, hasLength(2));
    expect(app.read<WindowCubit>(windows.active).state.session, rateTests);
    expect(app.window.state.view, MainView.sessions);
    await tester.tap(find.text('Open here'));
    await app.settle();
    expect(app.window.state.tab, const ChatTab(rateTests));
  });

  testWindow('starts an agent with the keyboard', (tester) async {
    final app = await pumpWindow(tester);
    final before = app.read<SessionsCubit>().state.length;
    app.run('agent.new');
    await app.settle();
    expect(find.text('Model'), findsNothing);
    expect(find.text('Mode'), findsNothing, reason: 'said in the chat');
    expect(find.text('First message'), findsNothing);
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await app.settle();
    expect(app.window.state.popup, isNull);
    expect(app.read<SessionsCubit>().state, hasLength(before + 1));
    expect(app.window.state.tab, isA<ChatTab>());
  });

  testWindow('an agent in a terminal opens in the dock', (tester) async {
    final app = await pumpWindow(tester);
    app.run('agent.newInTerminal');
    await app.settle();
    await tester.tap(find.text('Start'));
    await app.settle();
    final s = app.read<SessionsCubit>().state.firstWhere((s) => s.name == 'claude');
    expect(app.window.state.bench.dockActive, s.terminal);
  });

  testWindow('right column folds, opens the page and shows details', (tester) async {
    final app = await pumpWindow(tester);
    await tester.tap(find.bySemanticsLabel('Hide Limits'));
    await app.settle();
    expect(find.text('38% used'), findsOneWidget);
    expect(find.text('Weekly'), findsNothing);
    app.window.showDetails(wave);
    await app.settle();
    expect(find.text('Using now'), findsOneWidget);
    await tester.tap(find.bySemanticsLabel('Close details'));
    await app.settle();
    await tester.tap(find.text('All 8'));
    await app.settle();
    expect(app.window.state.view, MainView.sessions);
  });
}
