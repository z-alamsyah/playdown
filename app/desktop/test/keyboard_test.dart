// Who has the keyboard: a field that opens to be typed in takes it from
// whatever had it, and a terminal leaves the app its shortcuts.

import 'package:material_ui/material_ui.dart' show TextField;
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:playdown_desktop/data/models.dart';
import 'package:playdown_desktop/data/sample/engine.dart' show SampleEngine;
import 'package:playdown_desktop/files/desk.dart';
import 'package:playdown_desktop/kit/kit.dart';
import 'package:playdown_desktop/state/files.dart';
import 'package:playdown_desktop/state/panes.dart';
import 'package:playdown_desktop/state/windows.dart';
import 'package:playdown_desktop/state/work.dart';
import 'package:playdown_desktop/terminal/screen.dart';
import 'package:playdown_mobile/ui/chat/chat.dart' show Composer, LiveChatList;
import 'package:xterm/xterm.dart' show TerminalView;

import 'support/harness.dart';

/// The field one types in now, by its name or hint; else what has the keyboard.
String typing() {
  final at = FocusManager.instance.primaryFocus, context = at?.context;
  final text = context?.findAncestorWidgetOfExactType<TextField>();
  if (text == null) return at?.debugLabel ?? 'nothing with a name';
  if (context!.findAncestorWidgetOfExactType<Composer>() != null) return 'Message';
  final field = context.findAncestorWidgetOfExactType<Field>();
  return field == null ? 'File name' : field.name ?? field.hint;
}

void main() {
  testWindow('a name in the files', (tester) async {
    final app = await pumpWindow(tester);
    String name() =>
        tester.widget<EditableText>(field('File name')).controller.value.selection.textInside('package.json');
    await tester.tap(find.text('package.json').first);
    await app.settle();
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await app.settle();
    expect((typing(), name()), ('File name', 'package'));
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await app.settle();
    expect(field('File name'), findsNothing);
    app.run('file.new');
    await app.settle();
    expect(typing(), 'File name');
  });

  testWindow('the name of a terminal', (tester) async {
    final app = await pumpWindow(tester);
    app.run('terminal.focus');
    await app.settle();
    expect(typing(), 'Terminal');
    app.run('terminal.rename');
    await app.settle();
    expect(typing(), 'Terminal name');
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await app.settle();
    expect(field('Terminal name'), findsNothing);
  });

  testWindow('a note', (tester) async {
    final app = await pumpWindow(tester);
    app.window.openFile('docs/plan.md');
    app
      ..run('file.preview')
      ..run('file.annotate');
    await app.settle();
    await tester.tapAt(tester.getCenter(find.textContaining('Sorting resets the cursor', findRichText: true).last));
    await app.settle();
    expect(typing(), 'Note');
  });

  testWindow('search in files, also when it is open already', (tester) async {
    final app = await pumpWindow(tester);
    for (var i = 0; i < 2; i++) {
      app.run('terminal.focus');
      await app.settle();
      expect(typing(), 'Terminal');
      await press(tester, LogicalKeyboardKey.keyF, meta: true, shift: true);
      await app.settle();
      expect(typing(), 'Search in files');
    }
  });

  testWindow('find in a chat, a file and a terminal', (tester) async {
    final app = await pumpWindow(tester);
    expect(app.window.state.tab, isA<ChatTab>());
    await press(tester, LogicalKeyboardKey.keyF, meta: true);
    await app.settle();
    expect(typing(), 'Find in chat');
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await app.settle();
    await tester.tap(find.text('package.json').first);
    await app.settle();
    await press(tester, LogicalKeyboardKey.keyF, meta: true);
    await app.settle();
    expect(typing(), 'Find');
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await app.settle();
    app.run('terminal.focus');
    await app.settle();
    expect(typing(), 'Terminal');
    await press(tester, LogicalKeyboardKey.keyF, meta: true);
    await app.settle();
    expect(typing(), 'Find');
    expect(FocusManager.instance.primaryFocus!.context!.findAncestorWidgetOfExactType<TermScreen>(), isNotNull);
  });

  testWindow('a new account', (tester) async {
    final app = await pumpWindow(
      tester,
      kind: WindowKind.settings,
      section: 'Accounts and limits',
      size: const Size(900, 816),
    );
    await tester.tap(find.text('Add account'));
    await app.settle();
    expect(typing(), 'Name or folder');
  });

  testWindow('a terminal leaves the app its shortcuts', (tester) async {
    final app = await pumpWindow(tester), sent = <String>[];
    app.window.openFile('package.json');
    app.run('terminal.focus');
    await app.settle();
    expect((typing(), app.window.state.tab), ('Terminal', const FileTab('package.json')));
    final views = tester.widgetList<TerminalView>(find.byType(TerminalView));
    final screen = views.firstWhere((v) => v.focusNode!.hasFocus).terminal, was = screen.onOutput;
    screen.onOutput = sent.add;
    await press(tester, LogicalKeyboardKey.tab, control: true);
    await app.settle();
    expect(app.window.state.tab, isA<ChatTab>());
    expect(sent, isEmpty);
    // Its own keys it keeps.
    expect(typing(), 'Terminal');
    await press(tester, LogicalKeyboardKey.arrowDown);
    await press(tester, LogicalKeyboardKey.tab);
    await press(tester, LogicalKeyboardKey.keyC, control: true);
    expect(sent, ['\x1b[B', '\t', '\x03']);
    screen.onOutput = was;
  });

  testWindow('a code file leaves ⌥⌘↓ to the app, and so does the file tree', (tester) async {
    final app = await pumpWindow(tester);
    for (final where in ['Editor', 'File tree']) {
      app.window.openFile('package.json');
      await app.settle();
      await tester.tap(find.text('package.json').first);
      await app.settle();
      if (where == 'Editor') {
        FilesDesk.from(app.read<FilesCubit>()).doc(webApp, 'package.json').editor!.requestFocus();
        await app.settle();
      }
      expect(typing(), where);
      await press(tester, LogicalKeyboardKey.arrowDown, meta: true, alt: true);
      await app.settle();
      expect(typing(), anyOf('Message', 'Terminal'));
    }
  });

  testWindow('from the page Sessions to the next one: it gets the keyboard, not the last one', (tester) async {
    final app = await pumpWindow(tester);
    await press(tester, LogicalKeyboardKey.arrowUp, meta: true, alt: true);
    await app.settle();
    await press(tester, LogicalKeyboardKey.arrowDown, meta: true, alt: true);
    await app.settle();
    final from = app.window.state.tab;
    for (final to in ['Message', 'Terminal']) {
      app.window.show(MainView.sessions);
      await app.settle();
      await press(tester, LogicalKeyboardKey.arrowDown, meta: true, alt: true);
      await app.settle();
      expect(app.window.state.view, MainView.work);
      expect(typing(), to);
      expect(app.window.state.tab, isNot(from));
    }
    // Without a step it goes back to where it was.
    app.window.show(MainView.sessions);
    await app.settle();
    app.window.show(MainView.work);
    await app.settle();
    expect(typing(), 'Terminal');
  });

  testWindow('Esc and ⌃C stop the agent, wherever in its chat the keyboard is', (tester) async {
    final app = await pumpWindow(tester), sessions = app.read<SessionsCubit>();
    SessionState of(SessionRef r) => sessions.find(r)!.state;
    final esc = (key: LogicalKeyboardKey.escape, control: false), c = (key: LogicalKeyboardKey.keyC, control: true);
    app.window.openSession(fixPaging);
    await app.settle();
    for (final k in [esc, c]) {
      for (final where in ['nothing', 'the message', 'the words']) {
        if (of(fixPaging) != SessionState.work) sessions.send(fixPaging, 'go on');
        await app.settle();
        expect(of(fixPaging), SessionState.work, reason: '$where, $k');
        final message = find.descendant(of: find.byType(Composer), matching: find.byType(EditableText));
        switch (where) {
          case 'the message':
            await tester.tap(message.first);
          case 'the words':
            await tester.tapAt(tester.getCenter(find.byType(LiveChatList).first));
          default:
            await tester.tap(find.text('Fix paging').first);
        }
        await app.settle();
        await press(tester, k.key, control: k.control);
        await app.settle();
        expect(of(fixPaging), isNot(SessionState.work), reason: '$where, $k');
      }
    }
    // A question goes with its turn.
    app.window.openSession(wave);
    await app.settle();
    expect(of(wave), SessionState.ask);
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await app.settle();
    expect(of(wave), isNot(SessionState.ask));
  });

  testWindow('Esc and ⌃C elsewhere do not stop the agent', (tester) async {
    final app = await pumpWindow(tester), sessions = app.read<SessionsCubit>();
    app.window.openSession(fixPaging);
    await app.settle();
    Future<void> both() async {
      await tester.sendKeyEvent(LogicalKeyboardKey.escape);
      await press(tester, LogicalKeyboardKey.keyC, control: true);
      await app.settle();
      expect(sessions.find(fixPaging)!.state, SessionState.work);
    }

    app.run('terminal.focus');
    await app.settle();
    expect(typing(), 'Terminal');
    await both();
    await tester.tap(find.text('src').first);
    await app.settle();
    expect(typing(), 'File tree');
    await both();
    // It closes what is open first, and then the message has the keyboard.
    app.run('edit.find');
    await app.settle();
    expect(typing(), 'Find in chat');
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await app.settle();
    expect(typing(), 'Message');
    expect(sessions.find(fixPaging)!.state, SessionState.work);
  });

  testWindow('⌃C with nothing to stop clears the message, and twice ends the session', (tester) async {
    final app = await pumpWindow(tester), sessions = app.read<SessionsCubit>();
    app.window.openSession(fixPaging);
    await app.settle();
    final message = find.descendant(of: find.byType(Composer), matching: find.byType(EditableText)).first;
    String words() => tester.widget<EditableText>(message).controller.text;
    await tester.tap(message);
    await app.settle();
    await press(tester, LogicalKeyboardKey.keyC, control: true);
    await tester.enterText(message, 'not this');
    await app.settle(const Duration(seconds: 1));
    await press(tester, LogicalKeyboardKey.keyC, control: true);
    await app.settle(const Duration(seconds: 1));
    expect(words(), isEmpty);
    await press(tester, LogicalKeyboardKey.keyZ, meta: true);
    await app.settle();
    expect(words(), 'not this');
    await press(tester, LogicalKeyboardKey.keyC, control: true);
    await press(tester, LogicalKeyboardKey.keyC, control: true);
    await app.settle();
    expect(find.text('Press ⌃C again to end the session'), findsOneWidget);
    // Too late for the second one.
    await app.settle(const Duration(seconds: 3));
    await press(tester, LogicalKeyboardKey.keyC, control: true);
    await app.settle();
    expect(sessions.find(fixPaging), isNotNull);
    await press(tester, LogicalKeyboardKey.keyC, control: true);
    await app.settle();
    expect(sessions.find(fixPaging), isNull);
    expect(app.window.state.panes.allTabs, isNot(contains(const ChatTab(fixPaging))));
    await app.settle(const Duration(seconds: 3));
  });

  testWindow('the arrows bring back what was written in the chat, and the draft', (tester) async {
    final app = await pumpWindow(tester), sessions = app.read<SessionsCubit>();
    app.window.openSession(fixPaging);
    await app.settle();
    final message = find.descendant(of: find.byType(Composer), matching: find.byType(EditableText)).first;
    TextEditingController text() => tester.widget<EditableText>(message).controller;
    // Through the lines of a longer message first.
    Future<String> key(LogicalKeyboardKey k) async {
      final was = text().text;
      for (var caret = -1; text().text == was && text().selection.extentOffset != caret;) {
        caret = text().selection.extentOffset;
        await tester.sendKeyEvent(k);
        await app.settle();
      }
      return text().text;
    }

    const up = LogicalKeyboardKey.arrowUp, down = LogicalKeyboardKey.arrowDown;
    const first = 'The paging tests fail on the last page. Fix them.';
    const second = 'Tests pass. Now the table: load the next page when the last row is visible.';
    await tester.tap(message);
    await tester.enterText(message, 'a draft');
    await app.settle(const Duration(seconds: 1));
    expect(await key(down), 'a draft');
    expect(await key(up), second);
    expect(text().selection, const TextSelection.collapsed(offset: second.length));
    // It takes two lines here, and the caret is on the last one.
    await tester.sendKeyEvent(up);
    await app.settle();
    expect(text().text, second);
    expect(await key(up), first);
    // No earlier one.
    expect(await key(up), first);
    expect(await key(down), second);
    expect(await key(down), 'a draft');
    expect(await key(down), 'a draft');

    // Among the lines of a draft they are the caret's.
    await tester.enterText(message, 'one\ntwo');
    await app.settle(const Duration(seconds: 1));
    await tester.sendKeyEvent(up);
    await app.settle();
    expect((text().text, text().selection.extentOffset), ('one\ntwo', 3));
    expect(await key(up), second);

    // Changed it is a new draft, and the one before is kept after what was sent.
    await tester.enterText(message, '$second Please.');
    await app.settle(const Duration(seconds: 1));
    expect(await key(up), 'one\ntwo');
    expect(await key(down), '$second Please.');

    // So is what ⌃C clears.
    if (sessions.find(fixPaging)!.state == SessionState.work) sessions.stop(fixPaging);
    await app.settle();
    await press(tester, LogicalKeyboardKey.keyC, control: true);
    await app.settle();
    expect(text().text, isEmpty);
    expect(await key(up), '$second Please.');
    expect(await key(down), isEmpty);

    // Still so after another tab was there; what was sent comes last.
    app.window.openSession(wave);
    await app.settle();
    app.window.openSession(fixPaging);
    await app.settle();
    sessions.send(fixPaging, 'go on');
    await app.settle();
    await tester.tap(message);
    await app.settle();
    expect(await key(up), 'go on');
    expect(await key(up), '$second Please.');
    await app.settle(const Duration(seconds: 3));
  });

  testWindow('⇧Tab goes through the permission modes, without Bypass', (tester) async {
    final app = await pumpWindow(tester), sessions = app.read<SessionsCubit>();
    app.window.openSession(fixPaging);
    app.read<SampleEngine>().configure(fixPaging, mode: 'default');
    await app.settle();
    await tester.tap(find.descendant(of: find.byType(Composer), matching: find.byType(EditableText)).first);
    await app.settle();
    Future<String> next() async {
      await press(tester, LogicalKeyboardKey.tab, shift: true);
      await app.settle();
      return sessions.find(fixPaging)!.mode;
    }

    expect([await next(), await next(), await next()], ['acceptEdits', 'plan', 'default']);
    app.read<SampleEngine>().configure(fixPaging, mode: 'bypassPermissions');
    await app.settle(const Duration(seconds: 5));
    expect(await next(), 'default');
    expect(typing(), 'Message');
  });
}
