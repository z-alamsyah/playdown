// Who has the keyboard: a field that opens to be typed in takes it from
// whatever had it, and a terminal leaves the app its shortcuts.

import 'package:material_ui/material_ui.dart' show TextField;
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:playdown_desktop/files/desk.dart';
import 'package:playdown_desktop/kit/kit.dart';
import 'package:playdown_desktop/state/files.dart';
import 'package:playdown_desktop/state/panes.dart';
import 'package:playdown_desktop/state/windows.dart';
import 'package:playdown_desktop/terminal/screen.dart';
import 'package:playdown_mobile/ui/chat/composer.dart' show Composer;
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
}
