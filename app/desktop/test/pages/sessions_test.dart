import 'package:flutter/gestures.dart' show kSecondaryButton;
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:playdown_desktop/data/models.dart';
import 'package:playdown_desktop/sessions/actions.dart';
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
    // It is in History now, and goes on from there.
    expect(find.text('Paging fixed'), findsOneWidget);
    await tester.tap(find.text('Paging fixed'));
    await app.settle();
    await tester.tap(find.text('Resume'));
    await app.settle();
    expect(app.window.state.view, MainView.work);
    expect(app.read<SessionsCubit>().state.any((s) => s.name == 'Paging fixed'), isTrue);
    expect(app.read<SettingsCubit>().get(endedSessions), isEmpty);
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
    await tester.enterText(find.byType(EditableText).last, 'Write the tests');
    await tester.sendKeyDownEvent(LogicalKeyboardKey.metaLeft);
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await tester.sendKeyUpEvent(LogicalKeyboardKey.metaLeft);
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
    expect(find.text('62% left'), findsOneWidget);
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
