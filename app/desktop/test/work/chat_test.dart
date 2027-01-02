import 'dart:async' show unawaited;
import 'dart:convert' show base64Encode;
import 'dart:ui' show ImageByteFormat, PictureRecorder, PointerDeviceKind;

import 'package:flutter/rendering.dart' show RenderParagraph, RenderTable;
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:playdown_desktop/chat/chat_probe.dart';
import 'package:playdown_desktop/chat/copy_text.dart' show selectedText;
import 'package:playdown_desktop/chat/find.dart';
import 'package:playdown_desktop/chat/list_lines.dart';
import 'package:playdown_desktop/chat/phone_chat.dart';
import 'package:playdown_desktop/data/models.dart';
import 'package:playdown_desktop/data/sample/chats.dart' show Json;
import 'package:playdown_desktop/data/sample/engine.dart';
import 'package:playdown_desktop/files/path_drag.dart';
import 'package:playdown_desktop/kit/kit.dart';
import 'package:playdown_desktop/state/files.dart';
import 'package:playdown_desktop/state/panes.dart';
import 'package:playdown_desktop/state/windows.dart';
import 'package:playdown_desktop/state/work.dart';
import 'package:playdown_mobile/ui/chat/chat.dart' show Composer, LiveChatBody;
import 'package:playdown_mobile/ui/chat/live_list.dart' show LiveChatList;
import 'package:playdown_mobile/ui/chat/pictures.dart' show BubbleAttachments, showPictureViewer;
import 'package:playdown_mobile/ui/chat/tool_card.dart' show LiveToolRow;

import '../support/harness.dart';

final _composer = find.byType(Composer).first;

Future<void> _keys(WidgetTester t, LogicalKeyboardKey key, {LogicalKeyboardKey? held}) async {
  if (held != null) await t.sendKeyDownEvent(held);
  await t.sendKeyEvent(key);
  if (held != null) await t.sendKeyUpEvent(held);
}

Future<void> _type(TestApp app, String text) async {
  await app.tester.tap(find.descendant(of: _composer, matching: find.byType(EditableText)));
  await app.tester.pump();
  await app.tester.enterText(find.descendant(of: _composer, matching: find.byType(EditableText)), text);
  await app.settle();
}

Future<void> _say(TestApp app, String text) async {
  await _type(app, text);
  await _keys(app.tester, LogicalKeyboardKey.enter);
  await app.settle();
  await app.settle(SampleEngine.thinking);
}

/// A chat on the whole middle, idle and ready.
Future<(TestApp, SessionRef)> _fresh(WidgetTester t, {ThemePick theme = ThemePick.dark}) async {
  final app = await pumpWindow(t, theme: theme);
  final ref = await app.read<SessionsCubit>().start(place: webApp, name: 'Try it');
  app.window
    ..openTab(ChatTab(ref))
    ..toggleDock();
  await app.settle();
  return (app, ref);
}

class _Finder extends NativeWindows {
  final shown = <String>[];

  @override
  Future<bool> reveal(String path) async {
    shown.add(path);
    return true;
  }
}

void main() {
  testWindow('the tool row, find with its count and the hit one is at', (t) async {
    final app = await pumpWindow(t);
    app.window.changeChat(wave, (v) => v.copyWith(find: true));
    await app.settle();
    expect(find.text('Find in chat'), findsOneWidget);
    await t.enterText(find.byType(EditableText).at(1), '');
    await t.enterText(_field('Find in chat'), 'paging');
    await app.settle();
    expect(find.textContaining(RegExp(r'^(\d+) of \1$')), findsOneWidget);
    await app.shot('chat-find');
    await t.tap(find.bySemanticsLabel('Previous match').first);
    await app.settle();
    expect(find.textContaining(RegExp(r'^\d+ of \d+$')), findsOneWidget);
    await app.shot('chat-find-up');
    await _keys(t, LogicalKeyboardKey.escape);
    await app.settle();
    expect(app.window.state.chatView(wave).find, isFalse);
  });

  test('what find counts reads as it is drawn', () {
    expect(plainText('## A `b` [the plan](docs/plan.md) **c**'), 'A b the plan c');
  });

  testWindow('as a terminal: refused while it works, else the same session', (t) async {
    final app = await pumpWindow(t);
    app.window.openTab(const ChatTab(fixPaging));
    await app.settle();
    app.run('chat.asTerminal');
    await app.settle();
    expect(find.text('Claude is working. Stop it first to switch to Terminal.'), findsOneWidget);
    await app.shot('chat-refused');
    app.read<SessionsCubit>().stop(fixPaging);
    await app.settle();
    app.run('chat.asTerminal');
    await app.settle();
    expect(app.window.state.chatView(fixPaging).asTerminal, isTrue);
    await app.shot('chat-as-terminal');
  });

  testWindow('Enter sends, Shift+Enter makes a line', (t) async {
    final (app, ref) = await _fresh(t);
    await _type(app, 'one');
    await _keys(t, LogicalKeyboardKey.enter, held: LogicalKeyboardKey.shiftLeft);
    await app.settle();
    final text = t.widget<Composer>(_composer).controller!;
    expect(text.text, 'one\n');
    expect(app.read<SessionsCubit>().find(ref)!.state, SessionState.idle);
    await _keys(t, LogicalKeyboardKey.enter);
    await app.settle();
    expect(app.read<SessionsCubit>().find(ref)!.state, SessionState.work);
    expect(text.text, '');
    await app.settle(SampleEngine.thinking);
    expect(find.textContaining('This is a sample answer'), findsWidgets);
  });

  test('a new line goes on with a list', () {
    String next(String text) {
      final v = withNewLine(
        TextEditingValue(
          text: text.replaceFirst('|', ''),
          selection: TextSelection.collapsed(offset: text.indexOf('|')),
        ),
      );
      return v.text.replaceRange(v.selection.end, v.selection.end, '|');
    }

    expect(next('one|'), 'one\n|');
    expect(next('- one|'), '- one\n- |');
    expect(next('a\n  * one| two'), 'a\n  * one\n  * | two');
    expect(next('9. nine|\nend'), '9. nine\n10. |\nend');
    expect(next('1) x|'), '1) x\n2) |');
    expect(next('- one\n- |'), '- one\n|');
    expect(next('-one|'), '-one\n|');
    expect(next('|- one'), '\n|- one');
    expect(next('3.5 x|'), '3.5 x\n|');
  });

  testWindow('many lines: the caret stays in sight, and the bubble keeps them', (t) async {
    final (app, _) = await _fresh(t);
    await _type(app, 'Three things:');
    final field = t.state<EditableTextState>(find.descendant(of: _composer, matching: find.byType(EditableText)));
    Future<void> line(String words) async {
      await _keys(t, LogicalKeyboardKey.enter, held: LogicalKeyboardKey.shiftLeft);
      await app.settle();
      final v = field.textEditingValue, at = v.selection.end;
      field.userUpdateTextEditingValue(
        TextEditingValue(
          text: v.text.replaceRange(at, at, words),
          selection: TextSelection.collapsed(offset: at + words.length),
        ),
        SelectionChangedCause.keyboard,
      );
      await app.settle();
      final r = field.renderEditable, caret = r.getLocalRectForCaret(field.textEditingValue.selection.extent);
      expect(caret.top, greaterThanOrEqualTo(-1), reason: words);
      expect(caret.bottom, lessThanOrEqualTo(r.size.height + 1), reason: words);
    }

    await line('- one');
    for (final w in ['two', 'three', 'four', 'five', 'six']) {
      await line(w);
    }
    await line('');
    await _keys(t, LogicalKeyboardKey.enter, held: LogicalKeyboardKey.shiftLeft);
    await line('1. first');
    await line('second');
    const all = 'Three things:\n- one\n- two\n- three\n- four\n- five\n- six\n\n1. first\n2. second';
    expect(field.textEditingValue.text, all);
    await app.shot('composer-list');
    await _keys(t, LogicalKeyboardKey.enter);
    await app.settle();
    expect(find.text(all, findRichText: true), findsWidgets);
    await app.shot('bubble-list');
  });

  testWindow('the chat has the fonts and the space of Playdown 1', (t) async {
    final app = await pumpWindow(t);
    final ref = app.read<SampleEngine>().begin(
      place: webApp,
      name: 'Look',
      turns: [
        {
          'd': true,
          'u': 'Careful ⚠️ with this',
          'rows': [
            {
              't': 'text',
              'x':
                  '**Biar nyambung lagi, urutannya:**\n\n1. Klik kanan session → **End session**. Menutup tab saja belum tentu cukup.\n'
                  '2. Tutup session ini setelah selesai.\n\n⚠️ **Lakukan sebelum 07:17**, dan jangan kirim chat dulu.\n\n'
                  '## Dua hal lain\n\n- **Commit baru:** `8735046`, belum kukerjakan.\n- **Berkas:** `lib/main.dart` di `main`.\n\n'
                  '| Nama | Isi |\n|---|---|\n| satu | dua |\n| tiga | empat |\n\n| Lebar | Kolom |\n|---|---|\n| ${'kata ' * 40} | ${'isi ' * 30} |\n\n```\nfinal a = 0O1lI;\n```\n\nSelesai.',
            },
          ],
        },
      ],
    );
    app.window.openTab(ChatTab(ref));
    await app.settle();
    TextStyle of(String words) {
      late TextStyle found;
      for (final p in t.renderObjectList<RenderParagraph>(find.byType(RichText))) {
        p.text.visitChildren((s) {
          if (s is TextSpan && s.text == words) found = s.style!;
          return true;
        });
      }
      return found;
    }

    final plain = of('Selesai.');
    expect((plain.fontSize, plain.height, plain.letterSpacing), (13.5, 1.55, -.111));
    expect(of('⚠️').fontFamily, 'Apple Color Emoji');
    expect(of('Careful ').fontSize, 13.5);
    final code = of('8735046'), path = of('lib/main.dart');
    // As wide as its words, and never wider than the chat.
    final tables = t.renderObjectList<RenderTable>(find.byType(Table)).map((r) => r.size.width).toList();
    expect(tables.first, lessThan(200));
    // Neither column is squeezed.
    final wide = t.renderObjectList<RenderTable>(find.byType(Table)).last;
    for (final x in [0, 1]) {
      expect(wide.column(x).first.size.width, greaterThan(wide.size.width * .3));
    }
    expect(tables.last, inInclusiveRange(300, t.getSize(find.byType(LiveChatBody)).width));
    expect(code.fontFamily, '.AppleSystemUIFontMonospaced');
    expect(code.color, isNot(path.color));
    expect(path.color, PdColors.primary);
    await app.shot('look', scale: 2);
    // What is selected is seen.
    final last = find.textContaining('Selesai.').last,
        mouse = await t.startGesture(t.getTopLeft(last) + const Offset(1, 8), kind: PointerDeviceKind.mouse);
    await mouse.moveBy(const Offset(20, 0));
    await mouse.moveBy(const Offset(25, 0));
    await mouse.up();
    await app.settle();
    final painted = t.renderObjectList<RenderParagraph>(find.byType(RichText)).map((p) => p.selectionColor);
    expect(painted.whereType<Color>().map((c) => c.a), everyElement(greaterThan(.4)));
    await app.shot('look-selected', scale: 2);
  });

  testWindow('held and then moved, the mouse selects', (t) async {
    final app = await pumpWindow(t);
    final ref = app.read<SampleEngine>().begin(
      place: webApp,
      name: 'Hold',
      turns: [
        {
          'd': true,
          'u': 'My own words here',
          'rows': [
            {'t': 'text', 'x': 'Words of the answer.'},
          ],
        },
      ],
    );
    app.window.openTab(ChatTab(ref));
    await app.settle();
    String selected() => selectedText(t.renderObject(find.byType(LiveChatBody)));
    for (final words in ['My own words here', 'Words of the answer.']) {
      for (final held in [0, 900]) {
        final at = t.getTopLeft(find.text(words, findRichText: true).last) + const Offset(1, 8);
        final mouse = await t.startGesture(at, kind: PointerDeviceKind.mouse);
        await t.pump(Duration(milliseconds: held));
        for (var i = 0; i < 5; i++) {
          await mouse.moveBy(const Offset(14, 0));
          await t.pump();
        }
        await mouse.up();
        await app.settle();
        expect(selected(), isNotEmpty, reason: '$words, held $held');
        expect(words, startsWith(selected()), reason: '$words, held $held');
        expect(find.text('Copy message'), findsNothing);
      }
    }
  });

  testWindow('a click stops a chat that was flung, and holding selects there', (t) async {
    final app = await pumpWindow(t);
    final ref = app.read<SampleEngine>().begin(
      place: webApp,
      name: 'Far',
      turns: [
        for (var i = 0; i < 40; i++)
          {
            'd': true,
            'u': 'Question $i',
            'rows': [
              for (var n = 0; n < 6; n++)
                {'t': 'text', 'x': 'Answer $i part $n, with enough words to fill more than one line of a narrow pane.'},
            ],
          },
      ],
    );
    app.window.openTab(ChatTab(ref));
    await app.settle();
    final list = t.state<ScrollableState>(
      find.descendant(of: find.byType(LiveChatList), matching: find.byType(Scrollable)).first,
    );
    final area = t.getRect(find.byType(LiveChatList));
    final pad = await t.createGesture(kind: PointerDeviceKind.trackpad);
    var clock = Duration.zero;
    await pad.panZoomStart(area.center, timeStamp: clock);
    for (var k = 1; k <= 6; k++) {
      clock += const Duration(milliseconds: 16);
      await pad.panZoomUpdate(area.center, pan: Offset(0, 80.0 * k), timeStamp: clock);
      await t.pump(const Duration(milliseconds: 16));
    }
    await pad.panZoomEnd(timeStamp: clock);
    final thrown = list.position.pixels;
    for (var k = 0; k < 6; k++) {
      await t.pump(const Duration(milliseconds: 16));
    }
    final from = list.position.pixels;
    expect(from, lessThan(thrown - 50), reason: 'it runs on by itself');

    final mouse = await t.startGesture(area.center, kind: PointerDeviceKind.mouse);
    await t.pump(const Duration(milliseconds: 16));
    await t.pump(const Duration(milliseconds: 700));
    expect(list.position.pixels, closeTo(from, 1));
    for (var k = 0; k < 5; k++) {
      await mouse.moveBy(const Offset(12, 9));
      await t.pump(const Duration(milliseconds: 16));
    }
    await mouse.up();
    await app.settle();
    expect(list.position.pixels, closeTo(from, 1));
    expect(selectedText(t.renderObject(find.byType(LiveChatBody))), contains('with enough words'));
  });

  testWindow('a long message is folded, a click opens and closes it', (t) async {
    final (app, _) = await _fresh(t);
    await _type(app, [for (var i = 1; i <= 50; i++) 'short $i'].join('\n'));
    await _keys(t, LogicalKeyboardKey.enter);
    await app.settle(SampleEngine.thinking);
    await app.settle();
    expect(find.text('…'), findsNothing);

    await _type(app, [for (var i = 1; i <= 120; i++) 'line $i.'].join('\n'));
    await _keys(t, LogicalKeyboardKey.enter);
    await app.settle(SampleEngine.thinking);
    await app.settle();
    var clock = Duration.zero;
    Future<void> click(Offset at, {int after = 1000}) async {
      final mouse = await t.createGesture(kind: PointerDeviceKind.mouse);
      await mouse.down(at, timeStamp: clock += Duration(milliseconds: after));
      await mouse.up(timeStamp: clock += const Duration(milliseconds: 50));
      await t.pump();
    }

    Finder has(String words) => find.textContaining(words, findRichText: true);
    expect(has('line 30.'), findsOneWidget);
    expect(has('line 31.'), findsNothing);
    final bubble = has('line 30.'), top = t.getTopLeft(bubble).dy;
    await app.shot('chat-folded');

    await click(t.getCenter(find.text('…')));
    await app.settle();
    expect(has('line 120.'), findsOneWidget);
    expect(find.text('…'), findsNothing);
    expect(t.getTopLeft(bubble).dy, closeTo(top, 1));

    // A drag selects, and a click then only lets go.
    final at = Offset(t.getTopLeft(bubble).dx + 20, 300);
    final mouse = await t.startGesture(at, kind: PointerDeviceKind.mouse);
    await mouse.moveBy(const Offset(10, 40));
    await t.pump();
    await mouse.moveBy(const Offset(10, 40));
    await t.pump();
    await mouse.up();
    await app.settle();
    expect(selectedText(t.renderObject(find.byType(LiveChatBody))), isNotEmpty);
    expect(has('line 120.'), findsOneWidget);
    await click(at);
    await app.settle();
    expect(selectedText(t.renderObject(find.byType(LiveChatBody))), isEmpty);
    expect(has('line 120.'), findsOneWidget);

    await click(at);
    await app.settle();
    expect(has('line 31.'), findsNothing);
    expect(find.text('…'), findsOneWidget);
    expect(t.getTopLeft(bubble).dy, inInclusiveRange(0, 400));

    // The second of two clicks does not take back the first.
    await click(at);
    await click(at, after: 100);
    await app.settle();
    expect(has('line 120.'), findsOneWidget);
    await click(at);
    await click(at);
    await app.settle();
    expect(has('line 31.'), findsNothing);

    // Words in the folded part are found.
    await _keys(t, LogicalKeyboardKey.keyF, held: LogicalKeyboardKey.metaLeft);
    await app.settle();
    await t.enterText(_field('Find in chat'), 'line 99');
    await app.settle();
    await app.settle();
    final all = t.renderObject<RenderParagraph>(has('line 99.'));
    final y = all
        .localToGlobal(
          all.getOffsetForCaret(TextPosition(offset: all.text.toPlainText().indexOf('line 99.')), Rect.zero),
        )
        .dy;
    expect(y, inInclusiveRange(0, 700));
  });

  testWindow('scrolled up a little, the chat stays there while an answer comes', (t) async {
    final (app, ref) = await _fresh(t);
    await _type(app, [for (var i = 1; i <= 80; i++) 'line $i'].join('\n'));
    await _keys(t, LogicalKeyboardKey.enter);
    await app.settle();
    final list = t.state<ScrollableState>(
      find.descendant(of: find.byType(LiveChatList), matching: find.byType(Scrollable)).first,
    );
    final mid = t.getCenter(find.byType(LiveChatList)), from = list.position.pixels;
    final pad = await t.createGesture(kind: PointerDeviceKind.trackpad);
    await pad.panZoomStart(mid);
    for (var i = 1; i <= 6; i++) {
      await pad.panZoomUpdate(mid, pan: Offset(0, 10.0 * i));
      await t.pump(const Duration(milliseconds: 60));
    }
    await pad.panZoomEnd();
    await app.settle();
    final up = list.position.pixels;
    expect(up, lessThan(from - 30));
    await app.settle(SampleEngine.thinking);
    await app.settle(const Duration(seconds: 2));
    expect(app.read<SessionsCubit>().find(ref)!.state, SessionState.done);
    expect(list.position.pixels, closeTo(up, 1));
  });

  testWindow('files and pictures in a bubble are the chips of the message field', (t) async {
    final app = await pumpWindow(t);
    final png = (await t.runAsync(() async {
      final to = PictureRecorder();
      Canvas(to).drawRect(const Rect.fromLTWH(0, 0, 80, 60), Paint()..color = const Color(0xFF3FB950));
      final image = await to.endRecording().toImage(80, 60);
      return (await image.toByteData(format: ImageByteFormat.png))!.buffer.asUint8List();
    }))!;
    final ref = app.read<SampleEngine>().begin(
      place: webApp,
      name: 'Sent',
      turns: [
        {
          'd': true,
          'u': 'Look at these',
          'i': 2,
          'ims': ['data:image/png;base64,${base64Encode(png)}', null],
          'fl': ['quarterly-report.pdf', 'a.csv'],
          'rows': <Object>[],
        },
      ],
    );
    app.window.openTab(ChatTab(ref));
    await app.settle();
    final all = find.byType(BubbleAttachments);
    Finder words(String w) => find.descendant(of: all, matching: find.text(w));
    expect(words('Picture'), findsNWidgets(2));
    expect(words('quarterl…'), findsOneWidget);
    expect(words('a.csv'), findsOneWidget);
    await t.runAsync(
      () =>
          precacheImage(t.widget<Image>(find.descendant(of: all, matching: find.byType(Image))).image, t.element(all)),
    );
    await app.settle();
    await app.shot('bubble-chips');
    await t.tap(words('Picture').first);
    await app.settle();
    expect(find.byType(InteractiveViewer), findsOneWidget);
  });

  testWindow('a picture lies over the chat; a click beside it closes it', (t) async {
    final (app, _) = await _fresh(t);
    final png = (await t.runAsync(() async {
      final to = PictureRecorder();
      Canvas(to).drawRect(const Rect.fromLTWH(0, 0, 400, 300), Paint()..color = const Color(0xFF3FB950));
      final image = await to.endRecording().toImage(400, 300);
      return (await image.toByteData(format: ImageByteFormat.png))!.buffer.asUint8List();
    }))!;
    Future<void> open() async {
      unawaited(showPictureViewer(t.element(_composer), thumb: png, load: () async => png));
      await app.settle();
      await t.runAsync(() => precacheImage(t.widget<Image>(find.byType(Image).last).image, t.element(_composer)));
      await app.settle();
    }

    await open();
    final image = find.byType(Image).last;
    expect(find.byType(InteractiveViewer), findsOneWidget);
    await app.shot('picture-over-chat');
    // On it: closer, and it stays.
    final small = t.getRect(image).width;
    await t.tapAt(t.getCenter(image));
    await app.settle();
    expect(t.getRect(image).width, greaterThan(small * 2));
    await t.tapAt(t.getCenter(image));
    await app.settle();
    await t.tapAt(t.getRect(image).centerLeft - const Offset(30, 0));
    await app.settle();
    expect(find.byType(InteractiveViewer), findsNothing);
    await open();
    await _keys(t, LogicalKeyboardKey.escape);
    await app.settle();
    expect(find.byType(InteractiveViewer), findsNothing);
  });

  testWindow('question, plan, permission, agents, error', (t) async {
    final (app, ref) = await _fresh(t);
    SessionState state() => app.read<SessionsCubit>().find(ref)!.state;
    for (final word in ['choose', 'plan', 'permission']) {
      await _say(app, word);
      expect(state(), SessionState.ask, reason: word);
      await app.shot('chat-$word');
      app.read<SessionsCubit>().answer(ref, allow: true);
      await app.settle(SampleEngine.thinking);
      expect(state(), SessionState.done, reason: word);
    }
    await _say(app, 'agents');
    await app.shot('chat-agents');
    await _say(app, 'error');
    expect(state(), SessionState.err);
    await app.shot('chat-error');
    await _say(app, 'workflow');
    expect(state(), SessionState.work);
    await app.shot('chat-workflow');
    app.read<SessionsCubit>().stop(ref);
    await app.settle();
    expect(state(), SessionState.done);
  });

  testWindow('copy keeps the lines of several messages', (t) async {
    final app = await pumpWindow(t);
    final clip = <String>[];
    t.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, (c) async {
      if (c.method == 'Clipboard.setData') clip.add((c.arguments as Map)['text'] as String);
      return null;
    });
    addTearDown(() => t.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, null));
    final from = t.getTopLeft(find.textContaining('Cursor paging is in', findRichText: true).first);
    final to = t.getCenter(find.text('src/routes/orders.tsx', findRichText: true).first);
    final g = await t.startGesture(from + const Offset(1, 10), kind: PointerDeviceKind.mouse);
    await t.pump();
    await g.moveTo(from + const Offset(40, 60));
    await t.pump();
    await g.moveTo(to);
    await t.pump();
    await g.up();
    await app.settle();
    await app.shot('chat-selection');
    await _keys(t, LogicalKeyboardKey.keyC, held: LogicalKeyboardKey.metaLeft);
    await app.settle();
    expect(clip, hasLength(1));
    expect(clip.single, startsWith('Cursor paging is in for listOrders. The table asks for the next page'));
    expect(clip.single, contains('scroll to the end.\nEdit src/api/paging.ts'));
  });

  testWindow('a link opens the file at its line; a missing one says so', (t) async {
    final app = await pumpWindow(t);
    final engine = app.read<SampleEngine>();
    final ref = engine.begin(
      place: webApp,
      name: 'Links',
      turns: [
        {'d': true, 'u': 'Where is it?', 'rows': <Object>[]},
        {
          'd': true,
          'rows': [
            {'t': 'text', 'x': 'Look at `src/api/paging.ts:17`, [the plan](docs/plan.md) and `src/gone.ts`.'},
          ],
        },
      ],
    );
    app.window.openTab(ChatTab(ref));
    await app.settle();
    final body = t.element(find.byType(LiveChatBody).first);
    final chip = t.getCenter(find.text('src/api/paging.ts:17', findRichText: true));
    expect(linkUnder(body, chip)?.text, 'src/api/paging.ts:17');
    await t.tapAt(chip, kind: PointerDeviceKind.mouse);
    await app.settle();
    expect(app.window.state.file, 'src/api/paging.ts');
    expect(app.window.state.fileView('src/api/paging.ts').line, 17);
    app.window.openTab(ChatTab(ref));
    await app.settle();
    await t.tapAt(t.getCenter(find.text('src/gone.ts', findRichText: true)), kind: PointerDeviceKind.mouse);
    await app.settle();
    expect(find.text('Not found on this computer: src/gone.ts'), findsOneWidget);

    await t.tapAt(
      t.getCenter(find.text('Where is it?', findRichText: true)),
      buttons: 2,
      kind: PointerDeviceKind.mouse,
    );
    await app.settle();
    await app.shot('chat-menu');
    await t.tap(find.text('Fork session from here'));
    await app.settle();
    final fork = app.window.state.session!;
    expect(app.read<SessionsCubit>().find(fork)!.name, 'Links (fork)');
    expect(t.widget<Composer>(_composer).controller!.text, 'Where is it?');
  });

  testWindow('"Show more" under what came cut: a command, its output, a diff, a row of a subagent', (t) async {
    final app = await pumpWindow(t);
    final engine = app.read<SampleEngine>();
    String cut(String all, int most) => '${all.substring(0, most)}…';
    final out = [for (var i = 0; i < 8500; i++) 'line $i of the build'].join('\n');
    final cmd = ['build', for (var i = 0; i < 90; i++) '--config env.RULE_$i=on'].join(' \\\n');
    final tests = [for (var i = 0; i < 300; i++) 'test rule_$i ... ok'].join('\n');
    final lines = [
      for (var i = 0; i < 90; i++) ...[
        ['-', 'twice($i);'],
        ['+', 'once($i);'],
      ],
    ];
    Json run(String detail, Json more) => {'t': 'tool', 'n': 'Bash', 'v': 'Ran', 'd': detail, 's': 'ok', ...more};
    final ref = engine.begin(
      place: webApp,
      name: 'Long texts',
      turns: [
        {
          'd': true,
          'rows': [
            run('build --release', {'cmd': cut(cmd, 1200), 'out': cut(out, 2500)}),
            {'t': 'tool', 'n': 'Edit', 'v': 'Edited', 'd': 'src/rules.rs', 's': 'ok', 'diff': lines.sublist(0, 60)},
            {
              't': 'tool',
              'n': 'Agent',
              'v': 'Agent',
              'd': 'Look at it',
              's': 'ok',
              'id': 'ag',
              'kids': [
                {'t': 'text', 'x': 'I run them.'},
                run('test rules', {'out': cut(tests, 2500)}),
              ],
            },
            run('git status', {'out': 'clean'}),
          ],
        },
      ],
    );
    engine.wholes.addAll({
      '0 0 cmd': cmd,
      '0 0 out': out,
      '0 1 diff': [for (final [sign, text] in lines) '$sign$text'].join('\n'),
      // Two rows of 140 are in the chat: its place is counted from the end.
      '0 2.139 out': tests,
    });
    app.window
      ..openTab(ChatTab(ref))
      ..toggleDock();
    await app.settle();

    Finder row(String detail) =>
        find.byWidgetPredicate((w) => w is LiveToolRow && w.row['d'] == detail && w.row['t'] == 'tool').first;
    Finder more(String detail) => find.descendant(of: row(detail), matching: find.text('Show more'));
    String shown(String detail) => [
      for (final p in t.renderObjectList<RenderParagraph>(
        find.descendant(of: row(detail), matching: find.byType(RichText)),
      ))
        p.text.toPlainText(),
    ].join('\n');
    Future<void> tap(Finder it) async {
      // Not at the edge: the message field lies over the end of the chat.
      unawaited(Scrollable.ensureVisible(t.element(it.first), alignment: 0.4));
      await app.settle();
      await t.tap(it, kind: PointerDeviceKind.mouse);
      await app.settle();
    }

    Future<void> fold(String detail) =>
        tap(find.descendant(of: row(detail), matching: find.textContaining(detail)).first);

    await fold('git status');
    expect(more('git status'), findsNothing);
    await fold('git status');

    await fold('build --release');
    expect(more('build --release'), findsNWidgets(2));
    expect(shown('build --release'), isNot(contains('RULE_89=on')));
    await tap(more('build --release').first);
    expect(shown('build --release'), contains('\$ build'));
    expect(shown('build --release'), contains('RULE_89=on'));
    expect(more('build --release'), findsOneWidget);
    await tap(more('build --release'));
    expect(shown('build --release'), contains('line 2000 of the build'));
    expect(shown('build --release'), isNot(contains('line 8499 of')));
    expect(find.text('66 KB of 195 KB'), findsOneWidget);
    await app.shot('chat-show-more');
    await tap(more('build --release'));
    await tap(more('build --release'));
    expect(more('build --release'), findsNothing);
    expect(shown('build --release'), contains(out.substring(out.length - 200)));
    // It stays while it is folded.
    await fold('build --release');
    await fold('build --release');
    expect(more('build --release'), findsNothing);
    await fold('build --release');

    await fold('src/rules.rs');
    expect(shown('src/rules.rs'), isNot(contains('once(89);')));
    await tap(more('src/rules.rs'));
    expect(shown('src/rules.rs'), contains('once(89);'));
    expect(more('src/rules.rs'), findsNothing);
    await app.shot('chat-show-more-diff');
    await fold('src/rules.rs');

    await fold('Look at it');
    await fold('test rules');
    await tap(more('test rules').last);
    expect(shown('test rules'), contains('test rule_299 ... ok'));
  });

  testWindow('"Copy message" has all of a message that came cut', (t) async {
    final app = await pumpWindow(t);
    final engine = app.read<SampleEngine>();
    final all = 'Go through all of it. ' * 400;
    final ref = engine.begin(
      place: webApp,
      name: 'A long message',
      turns: [
        {'d': true, 'u': '${all.substring(0, 6000)}…', 'rows': <Object>[]},
      ],
    );
    engine.wholes['0  u'] = all;
    app.window.openTab(ChatTab(ref));
    await app.settle();
    String? clip;
    t.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, (call) async {
      if (call.method == 'Clipboard.setData') clip = (call.arguments as Map)['text'] as String;
      return null;
    });
    await t.tapAt(
      t.getCenter(find.byType(LiveChatBody).first) + const Offset(80, -60),
      buttons: 2,
      kind: PointerDeviceKind.mouse,
    );
    await app.settle();
    await t.tap(find.text('Copy message'));
    await app.settle();
    expect(clip, all);
  });

  testWindow('"Show more" of a text that is no longer there says so', (t) async {
    final app = await pumpWindow(t);
    final engine = app.read<SampleEngine>();
    final out = [for (var i = 0; i < 900; i++) 'line $i'].join('\n');
    final ref = engine.begin(
      place: webApp,
      name: 'Changed',
      turns: [
        {
          'd': true,
          'u': 'Build it',
          'rows': [
            {'t': 'tool', 'n': 'Bash', 'v': 'Ran', 'd': 'make all', 's': 'ok', 'out': '${out.substring(0, 2500)}…'},
          ],
        },
      ],
    );
    engine.wholes['0 0 out'] = 'Something else';
    app.window.openTab(ChatTab(ref));
    await app.settle();
    await t.tap(find.textContaining('make all', findRichText: true).first, kind: PointerDeviceKind.mouse);
    await app.settle();
    await t.tap(find.text('Show more'));
    await app.settle();
    expect(find.textContaining('That part of the chat has changed'), findsOneWidget);
    expect(find.text('Show more'), findsOneWidget);
    expect(find.textContaining('Something else'), findsNothing);
  });

  testWindow('the right-click menu of every kind of link', (t) async {
    final mac = _Finder();
    final app = await pumpWindow(t, setups: [(d) => d.lazy<NativeWindows>((_) => mac)]);
    final ref = app.read<SampleEngine>().begin(
      place: webApp,
      name: 'Links',
      turns: [
        {
          'd': true,
          'u': 'Three things:\n- look at src/api/paging.ts:17\n- and/or this\n1. done',
          'rows': [
            {
              't': 'text',
              'x':
                  'See `docs/plan.md`, `src/api`, `src/gone.ts`, [the site](https://example.com/a) and '
                  '[mail](mailto:a@example.com).',
            },
          ],
        },
      ],
    );
    app.window.openTab(ChatTab(ref));
    await app.settle();
    Future<List<String>> menuAt(Offset at) async {
      await t.tapAt(at, buttons: 2, kind: PointerDeviceKind.mouse);
      await app.settle();
      return [
        for (final i in t.widget<MenuPanel>(find.byType(MenuPanel)).items)
          if (i is MenuItem) i.text,
      ];
    }

    Future<void> shut() async {
      await _keys(t, LogicalKeyboardKey.escape);
      await app.settle();
    }

    Offset on(String words) => t.getCenter(find.text(words, findRichText: true).last);

    expect(await menuAt(on('docs/plan.md')), ['Open in Playdown', 'Reveal in Finder', 'Copy path']);
    await app.shot('chat-link-menu');
    await t.tap(find.text('Reveal in Finder'));
    await app.settle();
    expect(mac.shown, ['~/code/web-app/docs/plan.md']);

    expect(await menuAt(on('src/api')), ['Show in file tree', 'Reveal in Finder', 'Copy path']);
    await t.tap(find.text('Show in file tree'));
    await app.settle();
    expect(app.window.state.leftTab, LeftTab.files);
    expect(await menuAt(on('src/gone.ts')), ['Copy']);
    await shut();

    // Words of a paragraph, by their place in it.
    Offset inside(String part) {
      for (final e in find.byType(RichText).evaluate()) {
        final o = e.renderObject! as RenderParagraph, i = o.text.toPlainText().indexOf(part);
        if (i < 0) continue;
        final box = o.getBoxesForSelection(TextSelection(baseOffset: i, extentOffset: i + part.length)).first;
        return o.localToGlobal(box.toRect().center);
      }
      throw StateError(part);
    }

    expect(await menuAt(inside('the site')), ['Open in browser', 'Copy link']);
    await shut();
    expect(await menuAt(inside('mail')), ['Copy link']);
    await shut();
    const own = ['Copy message', 'Fork session from here'];
    expect(await menuAt(inside('paging.ts:17')), ['Open in Playdown', 'Reveal in Finder', 'Copy path', ...own]);
    await t.tap(find.text('Open in Playdown'));
    await app.settle();
    expect(app.window.state.file, 'src/api/paging.ts');
    expect(app.window.state.fileView('src/api/paging.ts').line, 17);
    app.window.openTab(ChatTab(ref));
    await app.settle();
    expect(await menuAt(inside('and/or')), ['Copy', ...own]);
  });

  testWindow('a file dropped on the message field is named in it', (t) async {
    final app = await pumpWindow(t);
    final target = find.descendant(of: find.byType(PhoneChat).first, matching: find.byType(DragTarget<Object>));
    t.widget<DragTarget<Object>>(target).onAcceptWithDetails!(
      DragTargetDetails(data: FileDrag('docs/plan.md'), offset: Offset.zero),
    );
    await app.settle();
    expect(t.widget<Composer>(_composer).controller!.text, contains('@docs/plan.md'));
    expect(app.read<FilesCubit>().of(webApp).exists('docs/plan.md'), isTrue);
  });

  testWindow('light', (t) async {
    final app = await pumpWindow(t, theme: ThemePick.light);
    await app.shot('chat-light');
  });
}

Finder _field(String hint) => find.descendant(
  of: find.ancestor(of: find.text(hint), matching: find.byType(Field)),
  matching: find.byType(EditableText),
);
