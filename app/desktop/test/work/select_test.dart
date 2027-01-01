// Selecting words far up in a long chat, at every zoom; the caret among long
// pasted text; "Latest"; carets that blink.

import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:playdown_desktop/chat/copy_text.dart';
import 'package:playdown_desktop/data/sample/engine.dart';
import 'package:playdown_desktop/shell/caret.dart';
import 'package:playdown_desktop/state/panes.dart';
import 'package:playdown_desktop/state/touch.dart';
import 'package:playdown_desktop/state/work.dart';
import 'package:playdown_mobile/ui/chat/chat.dart' show Composer, LiveChatBody, LiveChatList;
import 'package:re_editor/re_editor.dart' show CodeCaret;

import '../support/harness.dart';

const _pasted =
    'an opening line that is so long that it goes on in the next line of the narrow message field of this chat\n'
    '- one point, with words that are just as long, so that it breaks inside of the point as well, does it not\n'
    '- two\n\t- a child\n\n1. number one `code`\r\n2. number two → arrow 👍 emoji\n3. three\n\n'
    'a last line that is so long that it goes on in the next line of the narrow message field of this chat\n• a\nend';

Future<(TestApp, ScrollableState)> _far(WidgetTester t, double zoom) async {
  final app = await pumpWindow(t);
  app.read<SettingsCubit>().set(Settings.zoom, zoom);
  final ref = app.read<SampleEngine>().begin(
    place: webApp,
    name: 'Far',
    turns: [
      for (var i = 0; i < 48; i++)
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
  for (var k = 0; k < 24; k++) {
    list.position.jumpTo(list.position.pixels - 600);
    await t.pump();
    await t.pump();
  }
  await app.settle();
  return (app, list);
}

String _selected(WidgetTester t) => selectedText(t.renderObject(find.byType(LiveChatBody)));

void main() {
  for (final zoom in [1.0, .9, 1.1, 1.2]) {
    testWindow('far up at $zoom: what is under the mouse is selected, and nothing moves', (t) async {
      final (_, list) = await _far(t, zoom);
      final was = list.position.pixels;
      final parts = find.textContaining('with enough words', findRichText: true);
      final part = parts.evaluate().firstWhere((e) => t.getRect(find.byWidget(e.widget)).center.dy > 350);
      final at = t.getRect(find.byWidget(part.widget)).topLeft + Offset(4, 9 * zoom);
      final words = (part.widget as RichText).text.toPlainText();
      Future<void> wait() async {
        for (var k = 0; k < 20; k++) {
          await t.pump(const Duration(milliseconds: 40));
        }
      }

      var time = Duration.zero;
      Future<void> click(int times) async {
        time += const Duration(seconds: 2);
        for (var i = 0; i < times; i++) {
          final m = await t.createGesture(kind: PointerDeviceKind.mouse);
          await m.down(at, timeStamp: time);
          await t.pump(const Duration(milliseconds: 30));
          await m.up(timeStamp: time += const Duration(milliseconds: 30));
          await t.pump(const Duration(milliseconds: 60));
          time += const Duration(milliseconds: 60);
        }
        await wait();
        expect(list.position.pixels, was);
      }

      await click(1);
      expect(_selected(t), '');
      final m = await t.startGesture(at - const Offset(2, 0), kind: PointerDeviceKind.mouse);
      for (var k = 0; k < 5; k++) {
        await m.moveBy(Offset(20 * zoom, 0));
        await t.pump(const Duration(milliseconds: 16));
      }
      await m.up();
      await wait();
      expect(list.position.pixels, was);
      expect(_selected(t), isNotEmpty);
      expect(words, startsWith(_selected(t)));
      await click(2);
      expect(_selected(t), 'Answer');
      await click(3);
      expect(_selected(t).trim(), words);
    });
  }

  testWindow('Latest: scrolls to the end, also from far', (t) async {
    final (_, list) = await _far(t, 1);
    await t.tap(find.text('Latest'));
    final seen = <double>[];
    for (var k = 0; k < 60; k++) {
      await t.pump(const Duration(milliseconds: 16));
      seen.add(list.position.maxScrollExtent - list.position.pixels);
    }
    final between = seen.where((x) => x > 1 && x <= 2 * list.position.viewportDimension + 1).toList();
    expect(between.length, greaterThan(8), reason: '$seen');
    for (var i = 1; i < between.length; i++) {
      expect(between[i], lessThanOrEqualTo(between[i - 1] + 1));
    }
    expect(seen.last, lessThanOrEqualTo(1));
    expect(find.text('Latest'), findsNothing);
  });

  testWindow('Latest: who scrolls up meanwhile stays there', (t) async {
    final (app, list) = await _far(t, 1);
    await t.tap(find.text('Latest'));
    for (var k = 0; k < 6; k++) {
      await t.pump(const Duration(milliseconds: 16));
    }
    final mouse = TestPointer(9, PointerDeviceKind.mouse)..hover(t.getCenter(find.byType(LiveChatList)));
    await t.sendEventToBinding(mouse.scroll(const Offset(0, -400)));
    await app.settle();
    expect(list.position.maxScrollExtent - list.position.pixels, greaterThan(200));
    expect(find.text('Latest'), findsOneWidget);
  });

  for (final zoom in [1.0, 1.1]) {
    testWindow('the caret goes through long pasted text, in sight all the time ($zoom)', (t) async {
      final app = await pumpWindow(t);
      app.read<SettingsCubit>().set(Settings.zoom, zoom);
      final ref = await app.read<SessionsCubit>().start(place: webApp, name: 'Try it');
      app.window.openTab(ChatTab(ref));
      await app.settle();
      final field = find.descendant(of: find.byType(Composer), matching: find.byType(EditableText));
      await t.tap(field);
      await app.settle();
      final e = t.state<EditableTextState>(field);
      t.binding.defaultBinaryMessenger.setMockMethodCallHandler(
        SystemChannels.platform,
        (c) async => switch (c.method) {
          'Clipboard.getData' => {'text': _pasted},
          'Clipboard.hasStrings' => {'value': true},
          _ => null,
        },
      );
      TextSelection sel() => e.textEditingValue.selection;
      Future<void> keys(LogicalKeyboardKey key, [List<LogicalKeyboardKey> held = const []]) async {
        for (final h in held) {
          await t.sendKeyDownEvent(h);
        }
        await t.sendKeyEvent(key);
        for (final h in held) {
          await t.sendKeyUpEvent(h);
        }
        await app.settle();
        final caret = e.renderEditable.getLocalRectForCaret(sel().extent);
        expect((Offset.zero & e.renderEditable.size).inflate(3).contains(caret.center), isTrue, reason: '$key $caret');
      }

      const meta = LogicalKeyboardKey.metaLeft, shift = LogicalKeyboardKey.shiftLeft, alt = LogicalKeyboardKey.altLeft;
      const up = LogicalKeyboardKey.arrowUp, down = LogicalKeyboardKey.arrowDown;
      const left = LogicalKeyboardKey.arrowLeft, right = LogicalKeyboardKey.arrowRight;
      await keys(LogicalKeyboardKey.keyV, [meta]);
      final end = e.textEditingValue.text.length;
      expect(sel(), TextSelection.collapsed(offset: end));
      double y() => e.renderEditable.getLocalRectForCaret(sel().extent).center.dy;
      // Each line once, and no line twice.
      var steps = 0;
      for (var was = -1; was != sel().extentOffset && sel().extentOffset > 0 && steps < 40; steps++) {
        was = sel().extentOffset;
        await keys(up);
        expect(sel().extentOffset, lessThan(was));
      }
      expect(sel().extentOffset, 0);
      expect(steps, greaterThan(12));
      for (var i = 1; i < steps; i++) {
        final was = sel().extentOffset;
        await keys(down);
        expect(sel().extentOffset, greaterThan(was));
      }
      expect(sel().extentOffset, end);
      await keys(left);
      expect(sel().extentOffset, end - 1);
      await keys(right);
      await keys(up, [meta]);
      expect(sel().extentOffset, 0);
      await keys(right, [alt]);
      expect(sel().extentOffset, 2);
      final line = y();
      await keys(right, [meta]);
      expect(y(), closeTo(line, 1));
      await keys(down, [meta]);
      expect(sel().extentOffset, end);
      await keys(up, [shift]);
      expect((sel().baseOffset, sel().isCollapsed), (end, false));
      await keys(right);
      expect(sel(), TextSelection.collapsed(offset: end));
      // In the middle a new line: the caret goes with it.
      await keys(up);
      await keys(up);
      final at = sel().extentOffset;
      await keys(LogicalKeyboardKey.enter, [shift]);
      expect(sel().extentOffset, greaterThan(at));
      expect(e.textEditingValue.text.length, greaterThan(end));
    });
  }

  testWindow('carets blink while someone is there', (t) async {
    final focus = FocusNode(), text = TextEditingController(text: 'a');
    addTearDown(focus.dispose);
    addTearDown(text.dispose);
    addTearDown(() => EditableText.debugDeterministicCursor = false);
    await pumpPiece(
      t,
      CaretBlink(
        child: EditableText(
          controller: text,
          focusNode: focus,
          autofocus: true,
          style: const TextStyle(),
          cursorColor: const Color(0xffffffff),
          backgroundCursorColor: const Color(0xff000000),
        ),
      ),
    );
    final show = t.state<EditableTextState>(find.byType(EditableText));
    Future<Set<bool>> seen() async {
      final all = <bool>{};
      for (var i = 0; i < 8; i++) {
        await t.pump(const Duration(milliseconds: 250));
        all.add(show.cursorCurrentlyVisible);
      }
      return all;
    }

    expect(await seen(), {true, false});
    expect(CodeCaret.blinks.value, isTrue);
    await t.pump(Awake.rest);
    await t.pump();
    await t.pump();
    expect(await seen(), {true});
    expect(CodeCaret.blinks.value, isFalse);
    await t.sendKeyEvent(LogicalKeyboardKey.shiftLeft);
    await t.pump();
    expect(await seen(), {true, false});
  });
}
