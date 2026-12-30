import 'dart:ui' show PointerDeviceKind;

import 'package:flutter/rendering.dart' show RenderParagraph;
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:playdown_desktop/chat/chat_probe.dart';
import 'package:playdown_desktop/chat/find.dart';
import 'package:playdown_desktop/chat/phone_chat.dart';
import 'package:playdown_desktop/data/models.dart';
import 'package:playdown_desktop/data/sample/engine.dart';
import 'package:playdown_desktop/files/path_drag.dart';
import 'package:playdown_desktop/kit/kit.dart';
import 'package:playdown_desktop/state/files.dart';
import 'package:playdown_desktop/state/panes.dart';
import 'package:playdown_desktop/state/windows.dart';
import 'package:playdown_desktop/state/work.dart';
import 'package:playdown_mobile/ui/chat/chat.dart' show Composer, LiveChatBody;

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
