// The files area: tree, search, editor, preview and notes (O2-Tree, O2-Files,
// O2-FileViews, O2-Search; proto 03 to 06).

import 'dart:convert';
import 'dart:io';

import 'package:flutter/gestures.dart' show PointerDeviceKind, kSecondaryButton;
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:playdown_desktop/files/diff.dart';
import 'package:playdown_desktop/files/files.dart';
import 'package:playdown_desktop/files/json_text.dart';
import 'package:playdown_desktop/files/markdown_parts.dart';
import 'package:playdown_desktop/files/outline.dart';
import 'package:playdown_desktop/files/search_model.dart';
import 'package:playdown_desktop/state/drops.dart';
import 'package:playdown_desktop/state/files.dart';
import 'package:playdown_desktop/state/panes.dart';

import '../support/harness.dart';

const paging = 'src/api/paging.ts';

/// The colours of the code come from another isolate.
Future<void> colours(WidgetTester tester, TestApp app) async {
  for (var i = 0; i < 4; i++) {
    await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 120)));
    await app.settle();
  }
}

FolderFiles files(TestApp app) => app.read<FilesCubit>().of(webApp);

void main() {
  testWidgets('the drawing library is there, packed', (t) async {
    final js = await t.runAsync(() async {
      final b = await rootBundle.load('lib/files/assets/mermaid.min.js.gz');
      return utf8.decode(gzip.decode(Uint8List.sublistView(b)));
    });
    expect(js, contains('mermaid'));
    expect(js!.length, greaterThan(3000000));
  });

  test('whole words, case and expressions', () {
    int n(FindOptions o, String q) => o.pattern(q)?.allMatches('Cursor cursor cursors a.b').length ?? -1;
    expect(n(const FindOptions(), 'cursor'), 3);
    expect(n(const FindOptions(matchCase: true), 'cursor'), 2);
    expect(n(const FindOptions(wholeWord: true), 'cursor'), 2);
    expect(n(const FindOptions(), 'a.b'), 1);
    expect(n(const FindOptions(regex: true), 'c(ursor'), -1);
    const o = FindOptions(regex: true);
    expect(o.fill(o.pattern(r'(\w)\.(\w)')!.firstMatch('a.b')!, r'$2.$1'), 'b.a');
  });

  test('lines of the engine become hits', () {
    final files = FolderFiles(saved: {'a.ts': ''});
    List<(int, int, int)> hits(String query, FindOptions o, String text) => [
      for (final f in hitsOf([(path: 'a.ts', line: 3, text: text)], files, query, o))
        for (final h in f.hits) (h.line, h.start, h.end),
    ];
    const words = FindOptions(), regex = FindOptions(regex: true);
    expect(hits('one', words, 'one One'), [(3, 0, 3), (3, 4, 7)]);
    expect(hits(r'one$', regex, 'one One'), [(3, 4, 7)]);
    // In the spaces before the text, or behind the part that is sent.
    expect(hits(r'^\s+one', regex, 'one'), [(3, 0, 0)]);
    expect(hits('two', words, 'one'), [(3, 0, 0)]);
    // The engine does not know of these.
    expect(hits('one', const FindOptions(matchCase: true), 'ONE'), isEmpty);
    expect(hits('one', const FindOptions(wholeWord: true), 'ones'), isEmpty);
    expect(const FindOptions(regex: true, wholeWord: true).sent('a|b'), r'\b(?:a|b)\b');
    expect(const FindOptions(wholeWord: true).sent('a.b'), 'a.b');
  });

  test('the two sides of a comparison', () {
    final rows = diffLines(['# Wave 1', '', 'one', 'No'], ['# Wave 2', '', 'one', 'x', 'y']);
    expect([for (final r in rows) (r.left, r.right)], [(0, 0), (1, 1), (2, 2), (3, 3), (null, 4)]);
    expect(changedPart('# Wave 1', '# Wave 2'), (7, 8));
    expect(changedPart('abc', 'xyz'), null);
  });

  test('Markdown in parts, with their lines', () {
    final parts = markdownParts('---\ntitle: x\n---\n# A *b*\n\ntext\nmore\n- one\n  - two\n```js\ncode\n```');
    expect(
      [for (final p in parts) (p.kind, p.line, p.depth)],
      [
        (PartKind.front, 1, 0),
        (PartKind.heading, 4, 0),
        (PartKind.text, 6, 0),
        (PartKind.item, 8, 0),
        (PartKind.item, 9, 1),
        (PartKind.code, 10, 0),
      ],
    );
    expect(parts[1].plain, 'A b');
    expect(parts[2].plain, 'text more');
  });

  test('outline and JSON', () {
    expect(
      [
        for (final o in outlineOf('a.ts', 'const A = 1;\nexport async function* go() {\n  const x = 1;\n}'))
          (o.kind, o.name, o.line),
      ],
      [('const', 'A', 1), ('fn', 'go', 2)],
    );
    expect(jsonProblem('{\n  "a": 1,,\n}'), 'Invalid JSON (line 2): unexpected “,”');
    expect(jsonProblem('{}'), null);
  });

  testWindow('the tree: filter, folders, keys', (tester) async {
    final app = await pumpWindow(tester);
    await colours(tester, app);
    await app.shot('files-main');
    expect(find.text('paging.test.ts'), findsOneWidget);
    await tester.tap(find.text('components'));
    await app.settle();
    expect(find.text('OrderTable.tsx'), findsOneWidget);
    await press(tester, LogicalKeyboardKey.arrowLeft);
    await app.settle();
    expect(find.text('OrderTable.tsx'), findsNothing);
    await tester.enterText(find.byType(EditableText).first, 'order');
    await app.settle();
    expect(find.text('orders.test.ts'), findsOneWidget);
    expect(find.text('client.ts'), findsNothing);
    await app.shot('files-filter');
  });

  testWindow('⌘C copies the path of what is picked, and words in a name', (tester) async {
    final app = await pumpWindow(tester), copied = <String>[];
    tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, (c) async {
      if (c.method == 'Clipboard.setData') copied.add((c.arguments as Map)['text'] as String);
      return null;
    });
    addTearDown(() => tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, null));
    await tester.tap(find.text('package.json').first);
    await app.settle();
    await press(tester, LogicalKeyboardKey.keyC, meta: true);
    await app.settle();
    expect(copied, ['~/code/web-app/package.json']);
    expect(find.text('Path copied'), findsOneWidget);
    await tester.sendKeyDownEvent(LogicalKeyboardKey.metaLeft);
    await tester.tap(find.text('README.md').first);
    await tester.sendKeyUpEvent(LogicalKeyboardKey.metaLeft);
    await app.settle();
    await press(tester, LogicalKeyboardKey.keyC, meta: true);
    expect(copied.last, '~/code/web-app/package.json\n~/code/web-app/README.md');
    // Files are not cut, and in a name it is the text.
    await press(tester, LogicalKeyboardKey.keyX, meta: true);
    expect(copied, hasLength(2));
    await tester.tap(find.text('README.md').first);
    await app.settle();
    await press(tester, LogicalKeyboardKey.enter);
    await app.settle();
    await press(tester, LogicalKeyboardKey.keyA, meta: true);
    await press(tester, LogicalKeyboardKey.keyC, meta: true);
    await app.settle();
    expect(copied.skip(2), ['README.md']);
    await press(tester, LogicalKeyboardKey.escape);
    await app.settle(const Duration(seconds: 3));
  });

  testWindow('files are copied with ⌘C and ⌘V, to another computer, and from Finder', (tester) async {
    final app = await pumpWindow(tester), all = app.read<FilesCubit>();
    var words = '';
    tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, (c) async {
      if (c.method == 'Clipboard.setData') words = (c.arguments as Map)['text'] as String;
      return c.method == 'Clipboard.getData' ? {'text': words} : null;
    });
    addTearDown(() => tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, null));
    Future<void> menu(Finder of, String item, [String? inner]) async {
      await tester.tap(of, buttons: kSecondaryButton);
      await app.settle();
      if (inner == null) return tester.tap(find.text(item));
      final mouse = await tester.createGesture(kind: PointerDeviceKind.mouse);
      await mouse.addPointer(location: tester.getCenter(find.text(item)));
      await mouse.moveTo(tester.getCenter(find.text(item)) + const Offset(1, 1));
      await app.settle();
      await app.shot('files-copy-to');
      await tester.tap(find.text(inner).last);
      await mouse.removePointer();
    }

    final text = files(app).text('package.json');
    await tester.tap(find.text('package.json').first);
    await app.settle();
    await press(tester, LogicalKeyboardKey.keyC, meta: true);
    await press(tester, LogicalKeyboardKey.keyV, meta: true);
    await app.settle();
    expect(files(app).saved['package (1).json'], text);
    expect(find.text('Copied package (1).json to web-app · MacBook'), findsOneWidget);
    // Into the folder that is picked.
    await tester.tap(find.text('components'));
    await app.settle();
    await press(tester, LogicalKeyboardKey.keyV, meta: true);
    await app.settle();
    expect(files(app).saved['src/components/package.json'], text);
    expect(find.text('Copied package.json to components'), findsOneWidget);
    // Once other words are on the clipboard it is not about files.
    words = 'something else';
    final before = files(app).saved.length;
    await press(tester, LogicalKeyboardKey.keyV, meta: true);
    await app.settle();
    expect(files(app).saved, hasLength(before));
    expect(find.text('Copy files with ⌘C first'), findsOneWidget);
    await menu(find.text('docs').first, 'Paste package.json here');
    await app.settle();
    expect(files(app).saved['docs/package.json'], text);

    await menu(find.text('types.ts').first, 'Copy to', 'api');
    await app.settle();
    expect(all.of(apiMini).saved['types.ts'], isNotNull);
    expect(all.of(apiMac).saved['types.ts'], isNull);
    expect(find.textContaining('to api · Mac mini'), findsOneWidget);

    final at = tester.getCenter(find.text('docs').first);
    expect(FinderDrops.dropped(app.windowId, at, ['/Users/dina/plan.pdf']), isTrue);
    await app.settle();
    expect(find.text('Couldn’t copy plan.pdf: No such file'), findsOneWidget, reason: 'the sample has no disk');
    await app.settle(const Duration(seconds: 3));
  });

  testWindow('new, rename, taken names, delete', (tester) async {
    final app = await pumpWindow(tester);
    app.run('file.new');
    await app.settle();
    await tester.enterText(field('File name'), 'types.ts');
    await app.settle();
    expect(find.text('“types.ts” already exists here.'), findsOneWidget);
    await app.shot('files-name-taken');
    await tester.enterText(field('File name'), 'limits.ts');
    await tester.testTextInput.receiveAction(TextInputAction.done);
    await app.settle();
    expect(files(app).exists('src/api/limits.ts'), isTrue);
    expect(app.window.state.tab, const FileTab('src/api/limits.ts'));

    await tester.tap(find.text('client.ts'));
    await app.settle();
    await press(tester, LogicalKeyboardKey.enter);
    await app.settle();
    await tester.enterText(field('File name'), 'http.ts');
    await tester.testTextInput.receiveAction(TextInputAction.done);
    await app.settle();
    expect(app.window.state.tab, const FileTab('src/api/http.ts'));

    await press(tester, LogicalKeyboardKey.backspace, meta: true);
    await app.settle();
    expect(find.text('Move http.ts to Trash?'), findsOneWidget);
    await app.shot('files-delete');
    await tester.tap(find.text('Move to Trash'));
    await app.settle();
    expect(files(app).exists('src/api/http.ts'), isFalse);
  });

  testWindow('the right-click menu, several files, dragging', (tester) async {
    final app = await pumpWindow(tester);
    await tester.tap(find.text('client.ts'), buttons: 2);
    await app.settle();
    await app.shot('files-menu');
    expect(find.text('Copy relative path'), findsOneWidget);
    await tester.tap(find.text('Select for compare'));
    await app.settle();
    await tester.tap(find.text('types.ts'), buttons: 2);
    await app.settle();
    await tester.tap(find.text('Compare with selected'));
    await app.settle();
    expect(find.text('client.ts ↔ types.ts'), findsWidgets);
    await app.shot('files-compare');

    final g = await tester.startGesture(tester.getCenter(find.text('wave-1.md')));
    await g.moveBy(const Offset(12, 12));
    await g.moveTo(tester.getCenter(find.text('api').first));
    await app.settle();
    await app.shot('files-drag');
    await g.up();
    await app.settle();
    expect(files(app).exists('src/api/wave-1.md'), isTrue);
  });

  testWindow('search in files, open at the line, replace', (tester) async {
    final app = await pumpWindow(tester);
    app.run('edit.findInFiles');
    await app.settle();
    await tester.enterText(find.byType(EditableText).first, 'cursor');
    await app.settle();
    await app.shot('files-search');
    expect(find.textContaining('matches in'), findsOneWidget);
    await tester.tap(find.textContaining('setCursor] = useState', findRichText: true).first);
    await app.settle();
    expect(app.window.state.tab, const FileTab('src/hooks/useCursor.ts'));
    expect(app.window.state.fileView('src/hooks/useCursor.ts').line, 2);
    await tester.enterText(find.byType(EditableText).at(1), 'token');
    await app.settle();
    await tester.tap(find.text('Replace all'));
    await app.settle();
    await tester.tap(find.text('Replace all').last);
    await app.settle();
    expect(files(app).text('src/hooks/useCursor.ts'), contains('settoken] = useState<token>'));
    expect(files(app).isUnsaved('src/hooks/useCursor.ts'), isFalse);
    // It was not saved before, so it is not saved now.
    expect(files(app).isUnsaved(paging), isTrue);
  });

  testWindow('find and replace in a file, outline, caret', (tester) async {
    final app = await pumpWindow(tester);
    app.window.openFile(paging);
    app
      ..run('edit.find')
      ..run('file.outline');
    await app.settle();
    await tester.enterText(
      find.byWidgetPredicate((w) => w is EditableText && w.controller.text.isEmpty && w.focusNode.hasFocus),
      'cursor',
    );
    await colours(tester, app);
    await app.shot('files-find');
    expect(find.textContaining(' of 10'), findsOneWidget);
    await tester.tap(find.bySemanticsLabel('Next match'));
    await app.settle();
    await tester.tap(find.text('allOrders'));
    await app.settle();
    expect(app.window.state.fileView(paging).line, 22);
    await tester.tap(find.bySemanticsLabel('Whole word'));
    await app.settle();
    await tester.tap(find.bySemanticsLabel('Close find'));
    await app.settle();
    expect(app.window.state.fileView(paging).find, isFalse);
  });

  testWindow('typing, saving, undo, and the same file in two panes', (tester) async {
    final app = await pumpWindow(tester);
    app.window.openFile('README.md', line: 3);
    await app.settle();
    final doc = FilesDesk.from(app.read<FilesCubit>()).doc(webApp, 'README.md');
    expect(doc.text.selection.extentIndex, 2);
    doc.text.replaceSelection('New. ');
    await app.settle();
    expect(files(app).isUnsaved('README.md'), isTrue);
    doc.goTo(3, 6);
    await app.settle();
    expect(app.window.state.fileView('README.md').column, 6);
    app.run('file.save');
    await app.settle();
    expect(files(app).saved['README.md'], contains('New. The orders screen.'));
    doc.text.undo();
    await app.settle();
    expect(files(app).text('README.md'), isNot(contains('New.')));
  });

  testWindow('Markdown preview with notes, sent to a session', (tester) async {
    final app = await pumpWindow(tester);
    app.window.openSession(fixPaging);
    app.window.openFile('docs/plan.md');
    app
      ..run('file.preview')
      ..run('file.annotate');
    await app.settle();
    await tester.tapAt(tester.getCenter(find.textContaining('Sorting resets the cursor', findRichText: true).last));
    await app.settle();
    await tester.enterText(field('Note'), 'Also reset the scroll');
    await app.settle();
    await app.shot('files-notes');
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await app.settle();
    final desk = FilesDesk.from(app.read<FilesCubit>());
    expect(desk.notes(webApp, 'docs/plan.md').single.line, 11);
    await tester.tap(find.text('Send to Fix paging'));
    await app.settle();
    expect(desk.notes(webApp, 'docs/plan.md'), isEmpty);
    expect(find.textContaining('Also reset the scroll', findRichText: true), findsWidgets);
    app.run('edit.find');
    await app.settle();
    await tester.enterText(find.byType(EditableText).last, 'cursor');
    await app.settle();
    expect(app.window.state.fileView('docs/plan.md').preview, isTrue);
    await app.shot('files-preview');
  });

  testWindow('pictures, JSON, and a change on disk', (tester) async {
    final app = await pumpWindow(tester);
    app.window.openFile('public/diagram.png');
    await app.settle();
    await tester.runAsync(() async {
      final c = tester.element(find.byType(Image));
      await precacheImage((c.widget as Image).image, c);
    });
    await app.settle();
    await app.shot('files-image');
    app.window.openFile('package.json');
    app.run('edit.minifyJson');
    await app.settle();
    expect(files(app).text('package.json'), startsWith('{"name":"web-app"'));
    final desk = FilesDesk.from(app.read<FilesCubit>());
    app.window.openFile(paging);
    desk.changedOutside(webApp, paging, '${files(app).saved[paging]}\n// new');
    await app.settle();
    expect(find.text('Keep mine'), findsOneWidget);
    await app.shot('files-disk');
    await tester.tap(find.text('Compare'));
    await app.settle();
    expect(find.text('paging.ts (disk) ↔ paging.ts'), findsWidgets);
    app.window.openFile(paging);
    await app.settle();
    await tester.tap(find.text('Reload'));
    await app.settle();
    expect(files(app).text(paging), endsWith('// new'));
    expect(files(app).isUnsaved(paging), isFalse);
  });

  testWindow('in light', (tester) async {
    final app = await pumpWindow(tester, theme: ThemePick.light);
    app.window.openFile('docs/plan.md');
    app
      ..run('file.preview')
      ..run('file.outline');
    await app.settle();
    await app.shot('files-light');
    app.window.openFile(paging);
    app.run('edit.find');
    await app.settle();
    await tester.enterText(
      find.byWidgetPredicate((w) => w is EditableText && w.controller.text.isEmpty && w.focusNode.hasFocus),
      'cursor',
    );
    await colours(tester, app);
    await app.shot('files-light-code');
  });

  testWindow('no folder', (tester) async {
    await pumpPiece(tester, const SizedBox(width: 236, height: 300, child: FilesColumn()), place: null);
    expect(find.text('Open folder'), findsOneWidget);
    expect(find.text('Session'), findsNothing);
  });
}
