// Mode, model and "add" are small boxes at their buttons, never the phone's
// sheet from the bottom. And: menus as wide as their words, live meters.

import 'dart:async';
import 'dart:convert';

import 'package:flutter/gestures.dart' show PointerDeviceKind;
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:playdown_desktop/data/models.dart';
import 'package:playdown_desktop/kit/kit.dart';
import 'package:playdown_desktop/shell/pace.dart';
import 'package:playdown_desktop/state/panes.dart';
import 'package:playdown_desktop/state/windows.dart';
import 'package:playdown_desktop/state/touch.dart';
import 'package:playdown_desktop/state/work.dart';
import 'package:playdown_mobile/features/composer/drafts.dart' show draftKey;
import 'package:playdown_mobile/features/composer/unsent_files.dart' show UnsentFiles;
import 'package:playdown_mobile/ui/chat/chat_status.dart' show BackgroundPill;
import 'package:playdown_mobile/ui/chat/composer.dart' show Composer, ComposerIconButton, ComposerPill;

import '../support/harness.dart';

class _Mac extends NativeWindows {
  Pasted? picked;
  int asked = 0;

  @override
  Future<Pasted?> pickFiles(int limit) async {
    asked++;
    return picked;
  }
}

final _png = base64Decode(
  'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==',
);

Finder _in(Type t) => find.descendant(of: find.byType(Composer), matching: find.byType(t));
final _add = _in(ComposerIconButton).first;
final _mode = find.byKey(const ValueKey('composer-mode')), _model = _in(ComposerPill);

Future<void> _open(TestApp app, Finder button) async {
  await app.tester.tap(button);
  await app.settle();
}

/// The box of [words]: next to [button], and small.
void _isAt(WidgetTester t, Finder words, Rect button) {
  final box = t.getRect(find.ancestor(of: words, matching: find.byType(FocusScope)).first);
  expect(box.width, lessThan(420));
  expect(button.top - box.bottom, inInclusiveRange(0, 16));
  expect((box.left - button.left).abs(), lessThan(300));
}

void main() {
  late _Mac mac;
  setUp(() => mac = _Mac());

  Future<(TestApp, SessionRef)> fresh(WidgetTester t, {ThemePick theme = ThemePick.dark}) async {
    final app = await pumpWindow(t, theme: theme, setups: [(d) => d.lazy<NativeWindows>((_) => mac)]);
    final ref = await app.read<SessionsCubit>().start(place: webApp, name: 'Try it');
    app.window
      ..openTab(ChatTab(ref))
      ..toggleDock();
    await app.settle();
    return (app, ref);
  }

  for (final theme in [ThemePick.dark, ThemePick.light]) {
    testWindow('mode and model at their buttons, ${theme.name}', (t) async {
      final (app, _) = await fresh(t, theme: theme);
      for (final (name, button) in [('mode', _mode), ('model', _model)]) {
        final at = t.getRect(button);
        await _open(app, button);
        await app.shot('composer-$name-${theme.name}');
        _isAt(t, find.byType(SingleChildScrollView).last, at);
        // The signs of the button.
        final signs = find.descendant(of: find.byType(SingleChildScrollView).last, matching: find.byType(Icon));
        expect(signs, name == 'mode' ? findsNWidgets(4) : findsNothing);
        await t.sendKeyEvent(LogicalKeyboardKey.escape);
        await app.settle();
      }
    });
  }

  testWindow('a mode is picked; Bypass asks first', (t) async {
    final (app, _) = await fresh(t);
    await _open(app, _mode);
    await t.tap(find.text('Plan').last);
    await app.settle();
    expect(t.widget<ComposerIconButton>(_mode).tooltip, contains('Plan'));
    final at = t.getRect(_mode);
    await _open(app, _mode);
    await t.tap(find.textContaining('Bypass').last);
    await app.settle();
    await app.shot('composer-bypass');
    final box = t.getRect(find.byType(Popover)), said = t.getRect(find.text('Cancel'));
    expect(box.contains(said.center), isTrue);
    expect(at.top - said.bottom, inInclusiveRange(0, 40), reason: 'at its button');
    expect((said.center.dx - at.center.dx).abs(), lessThan(320));
    await t.tap(find.text('Cancel'));
    await app.settle();
    expect(t.widget<ComposerIconButton>(_mode).tooltip, contains('Plan'));
  });

  testWindow('what runs in the background is said right above its button', (t) async {
    final (app, ref) = await fresh(t);
    app.window.panes((p) => p.split(p.focused, ChatTab(ref), DropSide.right));
    app.read<SessionsCubit>().send(ref, 'agents');
    await app.settle(const Duration(seconds: 3));
    // Another button before it: the box is not at that one.
    await _open(app, _mode.last);
    await t.sendKeyEvent(LogicalKeyboardKey.escape);
    await app.settle();
    final pills = find.byType(BackgroundPill);
    expect(pills, findsWidgets);
    for (final e in pills.evaluate().toList()) {
      final button = t.getRect(find.descendant(of: find.byWidget(e.widget), matching: find.byType(Container)).first);
      await t.tapAt(button.center);
      await app.settle();
      await app.shot('composer-background');
      _isAt(t, find.text('Running in the background'), button);
      await t.sendKeyEvent(LogicalKeyboardKey.escape);
      await app.settle();
      expect(find.text('Running in the background'), findsNothing);
    }
  });

  testWindow('a model is picked, and earlier ones are folded', (t) async {
    final (app, _) = await fresh(t);
    await _open(app, _model);
    expect(find.text('Opus 4.6'), findsNothing);
    await t.tap(find.text('Earlier versions'));
    await app.settle();
    await t.tap(find.text('Opus 4.6'));
    await app.settle();
    expect(t.widget<ComposerPill>(_model).label, contains('Opus 4.6'));
    await _open(app, _model);
    expect(find.text('Opus 4.6'), findsOneWidget);
    await t.tap(find.text('Max'));
    await app.settle();
    expect(t.widget<ComposerPill>(_model).label, contains('Max'));
    // A click outside closes it.
    await t.tapAt(const Offset(470, 300));
    await app.settle();
    expect(find.text('Earlier versions'), findsNothing);
  });

  testWindow('add: files of this Mac, files of the project', (t) async {
    final (app, ref) = await fresh(t);
    final at = t.getRect(_add);
    await _open(app, _add);
    _isAt(t, find.text('Photos or files…'), at);
    expect(find.textContaining('Camera'), findsNothing);
    await app.shot('composer-add');
    mac.picked = Pasted(pictures: [('shot.png', _png)]);
    await t.tap(find.text('Photos or files…'));
    await app.settle();
    expect(mac.asked, 1);
    expect(app.read<UnsentFiles>().peek(draftKey(ref.chat))!.single.name, 'shot.png');

    await _open(app, _add);
    await t.tap(find.text('File in this project…'));
    await app.settle();
    _isAt(t, find.text('Find a file'), t.getRect(_add));
    await app.shot('composer-files');
    await t.enterText(find.byType(EditableText).last, 'paging.ts');
    await app.settle();
    await t.testTextInput.receiveAction(TextInputAction.done);
    await app.settle();
    expect(find.text('Find a file'), findsNothing);
    final text = t.widget<EditableText>(_in(EditableText).first).controller.text;
    expect(text, contains('src/api/paging.ts'));
  });

  testWindow('a menu is as wide as its words', (t) async {
    final app = await pumpWindow(t);
    app.run('agent.new');
    await app.settle();
    await app.shot('new-agent');
    await t.tap(find.bySemanticsLabel(RegExp('^Folder')).last);
    await app.settle();
    await app.shot('new-agent-menu');
  });

  testWindow('a window nobody touches rests, and wakes at a touch', (t) async {
    final app = await pumpWindow(t);
    final mark = find.descendant(
      of: find.byWidgetPredicate((w) => w is StateGlyph && w.state == SessionState.work),
      matching: find.byType(CustomPaint),
    );
    var steps = 0, news = 0;
    void step() => steps++;
    final painter = t.widget<CustomPaint>(mark.first).painter!..addListener(step);
    final sub = app.read<LoadsCubit>().stream.listen((_) => news++);
    addTearDown(sub.cancel);
    Future<(int, int)> during(int seconds) async {
      steps = news = 0;
      for (var i = 0; i < seconds * 10; i++) {
        await t.pump(const Duration(milliseconds: 100));
      }
      return (steps, news);
    }

    expect((await during(8)).$1, inInclusiveRange(78, 81));
    await during(40);
    expect(await during(60), (0, 2));
    final mouse = await t.createGesture(kind: PointerDeviceKind.mouse);
    await mouse.addPointer(location: const Offset(700, 300));
    await mouse.moveTo(const Offset(720, 320));
    final (turned, loads) = await during(10);
    expect(turned, inInclusiveRange(97, 101));
    expect(loads, 2);
    painter.removeListener(step);
    await mouse.removePointer();
    await app.settle();
  });

  testWindow('a ring slides to its value with every picture', (t) async {
    final value = ValueNotifier(.2);
    final app = await pumpPiece(
      t,
      ValueListenableBuilder(
        valueListenable: value,
        builder: (_, v, _) => Ring(v, words: '', name: 'CPU now'),
      ),
    );
    value.value = .8;
    final seen = <Object>{};
    for (var i = 0; i < 100; i++) {
      await t.pump(const Duration(milliseconds: 10));
      seen.add(
        t.widget<CustomPaint>(find.descendant(of: find.byType(Ring), matching: find.byType(CustomPaint))).painter!,
      );
    }
    expect(seen.length, inInclusiveRange(69, 72));
    await app.settle();
  });

  testWindow('a menu fades and grows out of where it was asked for', (t) async {
    final app = await pumpWindow(t);
    final context = t.element(find.byType(StateGlyph).first), at = const Offset(500, 300);
    unawaited(showMenuAt(context, at, [MenuItem('Open', onTap: () {})]));
    await t.pump();
    await t.pump(const Duration(milliseconds: 50));
    double shown() =>
        t.widget<Opacity>(find.ancestor(of: find.byType(MenuPanel), matching: find.byType(Opacity)).first).opacity;
    expect(shown(), inExclusiveRange(.1, .95));
    expect((t.getTopLeft(find.byType(MenuPanel)) - at).distance, lessThan(1));
    await t.pump(const Duration(milliseconds: 120));
    expect(shown(), 1);
    await t.sendKeyEvent(LogicalKeyboardKey.escape);
    await app.settle();
    expect(find.byType(MenuPanel), findsNothing);
  });

  test('pictures come 60 to 100 times a second on any screen', () {
    for (final (hertz, fps) in [(0, 60), (60, 60), (100, 100), (120, 60), (144, 72), (180, 90), (240, 80)]) {
      final refresh = 1e6 / (hertz == 0 ? 60 : hertz);
      final each = PacedBinding.pause(hertz.toDouble()).inMicroseconds ~/ refresh + 1;
      expect(1e6 / refresh / each, closeTo(fps, .01), reason: '$hertz Hz');
    }
  });

  testWindow('the rings and the status bar follow the load', (t) async {
    final app = await pumpWindow(t);
    final loads = app.read<LoadsCubit>(), seen = <int>[];
    final sub = loads.stream.listen((s) => seen.add(s[webApp.node]!.cpu));
    addTearDown(sub.cancel);
    expect(find.byType(Ring), findsNWidgets(2));
    await app.shot('rings');
    await t.pump(LoadsCubit.every);
    await app.settle(const Duration(milliseconds: 500));
    expect(seen, hasLength(1));
    expect(t.widget<Ring>(find.byType(Ring).first).words, '${seen.single}%');
    // Nobody there: the next one is drawn at once, and nothing goes on moving.
    await t.pump(Awake.rest);
    await t.pump(LoadsCubit.every);
    await t.pump();
    expect(t.binding.transientCallbackCount, 0);
    seen.removeRange(1, seen.length);
    app.run('view.right');
    await app.settle();
    seen.clear();
    await t.pump(LoadsCubit.every);
    await app.settle();
    expect(find.text('CPU ${seen.last}%'), findsOneWidget, reason: 'without the column too');
  });
}
