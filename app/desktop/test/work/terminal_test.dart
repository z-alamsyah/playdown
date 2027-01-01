import 'dart:ui' show PointerDeviceKind;

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:playdown_desktop/data/sample/engine.dart';
import 'package:playdown_desktop/kit/kit.dart';
import 'package:playdown_desktop/state/panes.dart';
import 'package:playdown_desktop/state/terminals.dart';
import 'package:playdown_desktop/terminal/extras.dart';
import 'package:playdown_desktop/terminal/links.dart';
import 'package:playdown_desktop/terminal/screen.dart';
import 'package:playdown_desktop/terminal/terminal.dart' show TerminalPane;
import 'package:xterm/xterm.dart';
import 'package:playdown_desktop/state/windows.dart';

import '../support/harness.dart';

String _text(TestApp app, String id) {
  final s = app.read<TerminalsCubit>().screen(id)!;
  return [for (var y = 0; y < s.buffer.lines.length; y++) rowText(s, y).trimRight()].join('\n');
}

TermExtras _extras(TestApp app) => TermExtras.from(app.deps);

Offset _cell(WidgetTester t, String id, int x, int y) {
  final view = find.descendant(of: find.byKey(ValueKey(id)), matching: find.byType(TerminalView)).first;
  final r = t.state<TerminalViewState>(view).renderTerminal;
  return r.localToGlobal(r.getOffset(CellOffset(x, y)) + Offset(4, r.lineHeight / 2));
}

int _row(TestApp app, String id, String has) => _text(app, id).split('\n').indexWhere((l) => l.contains(has));

void main() {
  test('links in a row of a terminal', () {
    final s = Terminal()..write('at src/api/paging.ts(17,5) see http://localhost:5173/ and nope.ts');
    String? there(String p) => p == 'src/api/paging.ts' || p == '/x/src/api/paging.ts' ? 'src/api/paging.ts' : null;
    final file = linkAt(s, const CellOffset(6, 0), there)!;
    expect((file.path, file.line, file.start, file.end), ('src/api/paging.ts', 17, 3, 20));
    expect(linkAt(s, const CellOffset(35, 0), there)!.url, 'http://localhost:5173/');
    expect(linkAt(s, const CellOffset(1, 0), there), isNull);
    expect(linkAt(s, const CellOffset(60, 0), there), isNull);
    final whole = Terminal()..write('at /x/src/api/paging.ts:4');
    expect(linkAt(whole, const CellOffset(6, 0), there)!.path, 'src/api/paging.ts');
  });

  testWindow('split, focus, find', (t) async {
    final app = await pumpWindow(t);
    app.run('terminal.focus');
    await app.settle();
    app.window.splitDock(term: 'zsh');
    await app.settle();
    expect(find.bySemanticsLabel('Hide from split'), findsNWidgets(2));
    expect(_extras(app).info('dev').focus.hasFocus, isTrue);
    app.run('terminal.switchPane');
    await app.settle();
    expect(_extras(app).info('zsh').focus.hasFocus, isTrue);
    app.run('terminal.switchPane');
    await app.settle();
    app.run('terminal.find');
    await app.settle();
    await t.enterText(find.descendant(of: find.byType(TermScreen), matching: find.byType(EditableText)), 'orders');
    await app.settle();
    expect(find.text('2 of 2'), findsOneWidget);
    await app.shot('term-find');
    await t.sendKeyEvent(LogicalKeyboardKey.enter);
    await app.settle();
    expect(find.text('1 of 2'), findsOneWidget);
    await t.sendKeyEvent(LogicalKeyboardKey.escape);
    await app.settle();
    expect(_extras(app).info('dev').finding.value, isFalse);
    await t.tap(find.bySemanticsLabel('Hide from split').first);
    await app.settle();
    expect(app.window.state.bench.dockSplit, isEmpty);
    expect(app.window.state.bench.dockActive, 'zsh');
  });

  testWindow('typing, a failed command, run again, exit', (t) async {
    final app = await pumpWindow(t);
    final terms = app.read<TerminalsCubit>();
    app.window.showTerminal('zsh');
    await app.settle();
    terms.screen('zsh')!.textInput('pwd\r');
    await app.settle();
    expect(_text(app, 'zsh'), contains('web-app'));
    terms.screen('zsh')!.textInput('pnpm build\r');
    await app.settle();
    expect(_extras(app).info('zsh').end, TermEnd.failed);
    expect(find.text('Exit code 1'), findsOneWidget);
    expect(find.text('x1'), findsOneWidget);
    await app.shot('term-failed');
    await t.tap(find.text('Run again'));
    await app.settle();
    expect(_extras(app).info('zsh').end, TermEnd.failed);
    _extras(app).runAgain('zsh');
    _extras(app).show('zsh');
    await app.settle();
    app.window.newTerminal();
    await app.settle();
    final id = app.window.state.bench.dockActive!;
    terms.screen(id)!.textInput('exit\r');
    await app.settle();
    expect(find.text('Process exited'), findsOneWidget);
    await app.shot('term-exited');
    // Nothing is lost: no question.
    await t.tap(find.text('Close').last);
    await app.settle();
    expect(terms.find(id), isNull);
  });

  testWindow('an agent in a terminal goes on as a chat', (t) async {
    final app = await pumpWindow(t);
    app.window.showTerminal('zsh');
    await app.settle();
    app.read<TerminalsCubit>().screen('zsh')!.textInput('claude\rhello\r');
    await app.settle();
    expect(find.text('Agent in a terminal'), findsOneWidget);
    expect(_text(app, 'zsh'), contains('sample answer'));
    app.window.splitDock(term: 'dev');
    await app.settle();
    await app.shot('term-split-agent');
    await t.tap(find.text('Show as chat'));
    await app.settle();
    expect(app.window.state.session?.id, startsWith('new'));
    expect(app.read<TerminalsCubit>().find('zsh'), isNull);
  });

  testWindow('an agent in a tab: the switch goes back to the chat, at the same place', (t) async {
    final app = await pumpWindow(t);
    app.window.openTab(const TerminalTab('zsh'));
    await app.settle();
    final chat = find.descendant(of: find.byType(TerminalPane), matching: find.text('Chat'));
    expect(chat, findsNothing);
    app.read<TerminalsCubit>().screen('zsh')!.textInput('claude\r');
    await app.settle();
    await app.shot('term-switch');
    final tabs = app.window.state.panes.focusedLeaf.tabs, at = tabs.indexOf(const TerminalTab('zsh'));
    expect(chat, findsOneWidget);
    await t.tap(chat);
    await app.settle();
    final now = app.window.state.panes.focusedLeaf;
    expect(now.tabs, hasLength(tabs.length));
    expect(now.tabs[at], isA<ChatTab>());
    expect(now.active, now.tabs[at]);
  });

  testWindow('links: hover, command-click; the menu; rename', (t) async {
    final browser = _Browser();
    final app = await pumpWindow(t, setups: [(d) => d.lazy<NativeWindows>((_) => browser)]);
    final y = _row(app, 'dev', 'Local');
    final mouse = await t.createGesture(kind: PointerDeviceKind.mouse);
    await mouse.addPointer(location: Offset.zero);
    await mouse.moveTo(_cell(t, 'dev', 14, y));
    await app.settle();
    expect(find.textContaining('Open link', findRichText: true), findsOneWidget);
    await app.shot('term-link');
    await t.sendKeyDownEvent(LogicalKeyboardKey.metaLeft);
    await mouse.down(_cell(t, 'dev', 14, y));
    await mouse.up();
    await t.sendKeyUpEvent(LogicalKeyboardKey.metaLeft);
    await app.settle();
    expect(browser.opened, ['http://localhost:5173/']);
    await mouse.removePointer();
    await t.tapAt(_cell(t, 'dev', 3, y), buttons: 2, kind: PointerDeviceKind.mouse);
    await app.settle();
    expect(find.text('Select all'), findsOneWidget);
    await app.shot('term-menu');
    await t.tap(find.text('Split'));
    await app.settle();
    expect(app.window.state.bench.dockSplit, hasLength(2));

    app.run('terminal.rename');
    await app.settle();
    await t.enterText(find.descendant(of: find.byType(Field), matching: find.byType(EditableText)).last, 'dev server');
    await app.shot('term-rename');
    await t.sendKeyEvent(LogicalKeyboardKey.enter);
    await t.testTextInput.receiveAction(TextInputAction.done);
    await app.settle();
    expect(app.read<TerminalsCubit>().find(app.window.state.bench.dockActive!)!.name, 'dev server');
  });

  testWindow('closing one that runs asks first; no terminals', (t) async {
    final app = await pumpWindow(t);
    app.window.showTerminal('dev');
    await app.settle();
    app.run('terminal.kill');
    await app.settle();
    expect(find.text('End “pnpm dev”?'), findsOneWidget);
    await app.shot('term-close');
    await t.tap(find.text('Cancel'));
    await app.settle();
    expect(app.read<TerminalsCubit>().find('dev'), isNotNull);
  });

  testWindow('could not start, used by a phone, not connected; text size', (t) async {
    final app = await pumpWindow(t);
    app.window
      ..showTerminal('dev')
      ..splitDock(term: 'zsh')
      ..dockAt(DockSide.right);
    await app.settle();
    _extras(app)
      ..show('zsh', end: TermEnd.noStart)
      ..show('dev', usedOn: 'iPhone');
    app.read<SettingsCubit>().set(Settings.terminalSize, 14.0);
    await app.settle();
    expect(find.text('Could not start'), findsOneWidget);
    expect(find.text('In use on iPhone'), findsOneWidget);
    await app.shot('term-states');
    await t.tap(find.text('Take over here'));
    app.read<SampleEngine>().setOnline('mac', false);
    await app.settle();
    expect(find.text('Not connected'), findsNWidgets(2));
    app.read<SampleEngine>().setOnline('mac', true);
    await app.settle();
    expect(find.text('Not connected'), findsNothing);
  });

  testWindow('light', (t) async {
    final app = await pumpWindow(t, theme: ThemePick.light);
    app.window.splitDock(term: 'zsh');
    await app.settle();
    await app.shot('term-light');
  });
}

class _Browser extends NativeWindows {
  final opened = <String>[];

  @override
  Future<bool> openUrl(String url) async {
    opened.add(url);
    return true;
  }
}
