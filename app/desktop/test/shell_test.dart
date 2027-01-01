// The whole window against the design (O2-Main, O2-Layout, O2-Light).

import 'package:flutter/gestures.dart' show kSecondaryButton;
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:playdown_desktop/chat/phone_chat.dart';
import 'package:playdown_desktop/devices/devices.dart';
import 'package:playdown_desktop/devices/load_chart.dart';
import 'package:playdown_desktop/kit/kit.dart';
import 'package:playdown_desktop/sessions/sessions.dart';
import 'package:playdown_desktop/shell/title_bar.dart';
import 'package:playdown_desktop/data/models.dart';
import 'package:playdown_desktop/state/panes.dart';
import 'package:playdown_desktop/state/windows.dart';
import 'package:playdown_desktop/state/work.dart';
import 'package:playdown_mobile/ui/chat/composer.dart' show Composer;

import 'support/harness.dart';

class _Mac extends NativeWindows {
  int zoomed = 0;

  @override
  void zoom(String id) => zoomed++;
}

void main() {
  testWindow('the main window', (tester) async {
    final app = await pumpWindow(tester, secondWindow: true);
    await app.shot('shell-main');
    expect(find.text('Wave 2 build'), findsWidgets);
    expect(find.text('29 lines · 96 words · 635 chars'), findsOneWidget);
    expect(find.text('Ln 17, Col 31'), findsOneWidget);
    expect(find.text('2 Need you'), findsOneWidget);
    expect(find.text('4 Working'), findsOneWidget);
    expect(find.text('2 Devices'), findsOneWidget);
  });

  for (final t in [ThemePick.light, ThemePick.dimmed]) {
    testWindow('in ${t.name}', (tester) async {
      final app = await pumpWindow(tester, theme: t);
      await app.shot('shell-${t.name}');
    });
  }

  testWindow('a tab dragged to the edge splits the pane', (tester) async {
    final app = await pumpWindow(tester);
    final g = await tester.startGesture(tester.getCenter(find.text('Fix paging')));
    await g.moveBy(const Offset(10, 10));
    await g.moveTo(const Offset(1100, 400));
    await app.settle();
    expect(find.text('Split right'), findsOneWidget);
    await app.shot('shell-drag');
    await g.up();
    await app.settle();
    expect(app.window.state.panes.leaves.length, 3);
    await app.shot('shell-three');
  });

  testWindow('columns and dock hide, move and resize', (tester) async {
    final app = await pumpWindow(tester);
    await tester.dragFrom(const Offset(235, 400), const Offset(60, 0));
    await app.settle();
    expect(app.window.state.leftWidth, closeTo(296, 21));
    await tester.tap(find.text('Right'));
    await app.settle();
    await app.shot('shell-dock-right');
    expect(app.window.state.dockSide, DockSide.right);
    await tester.sendKeyDownEvent(LogicalKeyboardKey.metaLeft);
    await tester.sendKeyEvent(LogicalKeyboardKey.keyB);
    await tester.sendKeyUpEvent(LogicalKeyboardKey.metaLeft);
    app.run('view.dock');
    app.run('view.right');
    await app.settle();
    expect(app.window.state.left, isFalse);
    // Used, in the colour of how full it is, whatever the colour of the app is.
    Color? colorOf(String words) => tester.widget<Text>(find.text(words)).style!.color;
    app.read<SettingsCubit>().set(WindowsCubit.colour, 1);
    await app.settle();
    expect((colorOf('CPU 34%'), colorOf('5H 38%'), colorOf('W 19%')), (PdColors.ok, PdColors.ok, PdColors.ok));
    expect(colorOf('RAM 70%'), Ink.warn);
    expect((fullColor(.69), fullColor(.7), fullColor(.89), fullColor(.9)), (PdColors.ok, Ink.warn, Ink.warn, Ink.bad));
    await app.shot('shell-bare');
    await tester.tap(find.text('CPU 34%'));
    await app.settle();
    expect(find.text('MacBook load'), findsOneWidget);
    expect(find.text('Weekly'), findsOneWidget);
    await app.shot('shell-meters');
    await tester.tap(find.text('Show details'));
    await app.settle();
    expect(app.window.state.popup, isNull);
    expect(app.window.state.view, MainView.devices);
    expect(find.byType(LoadChart), findsNWidgets(2));
  });

  testWindow('menus and popups', (tester) async {
    final app = await pumpWindow(tester);
    await tester.tap(find.text('Awake'));
    await app.settle();
    await app.shot('shell-awake');
    await tester.tap(find.text('Off'));
    await app.settle();
    expect(find.text('May sleep'), findsOneWidget);
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await app.settle();
    await tester.tap(find.text('2 Devices'));
    await app.settle();
    await app.shot('shell-devices');
    expect(find.text('Pair a device'), findsOneWidget);
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await app.settle();
    await tester.tap(find.text('Dark'));
    await app.settle();
    await app.shot('shell-theme');
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await app.settle();
    await tester.tap(find.text('Fix paging'), buttons: kSecondaryButton);
    await app.settle();
    await app.shot('shell-tab-menu');
    await tester.tap(find.text('Split down'));
    await app.settle();
    expect(app.window.state.panes.leaves.length, 3);
    app.run('place.open');
    await app.settle();
    await app.shot('shell-place');
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await app.settle();
    expect(app.window.state.popup, isNull);
    app.run('agent.new');
    await app.settle();
    await app.shot('shell-new-agent');
  });

  testWindow('⌥⌘↓ goes through all sessions, and one can type there', (tester) async {
    final app = await pumpWindow(tester);
    String typed() {
      final at = FocusManager.instance.primaryFocus;
      if (at?.debugLabel == 'Terminal') return 'terminal';
      return at?.context?.findAncestorWidgetOfExactType<Composer>() != null ? 'message' : '$at';
    }

    Future<void> step(LogicalKeyboardKey key) async {
      await press(tester, key, meta: true, alt: true);
      await app.settle();
    }

    final seen = <(String, String)>[];
    final count = app.read<SessionsCubit>().state.where((s) => s.kind == SessionKind.chat).length + 3;
    for (var i = 0; i < count; i++) {
      await step(LogicalKeyboardKey.arrowDown);
      seen.add((app.window.state.place!.name, typed()));
    }
    expect(seen, [
      ('web-app', 'message'),
      ('web-app', 'terminal'),
      ('web-app', 'terminal'),
      ('api', 'message'),
      ('api', 'message'),
      ('api', 'terminal'),
      ('docs-site', 'message'),
      ('api', 'message'),
      ('api', 'message'),
      ('web-app', 'message'),
    ]);
    expect(app.window.state.tab, const ChatTab(wave));
    for (var i = 0; i < 3; i++) {
      await step(LogicalKeyboardKey.arrowUp);
    }
    expect((app.window.state.place, app.window.state.tab), (docsSite, const ChatTab(intro)));
    await app.shot('shell-next-session');
  });

  testWindow('zoom in the status bar: its buttons stay under the mouse', (tester) async {
    final app = await pumpWindow(tester);
    await tester.tap(find.text('100%'));
    await app.settle();
    final more = find.bySemanticsLabel('Zoom in'), at = tester.getCenter(more);
    for (var i = 0; i < 3; i++) {
      await tester.tapAt(at);
      await app.settle();
      expect((tester.getCenter(more) - at).distance, lessThan(1));
    }
    expect(find.text('130%'), findsNWidgets(2));
    await app.shot('shell-zoom');
    await tester.tap(find.text('Reset to 100%'));
    await app.settle();
    expect(app.read<SettingsCubit>().get(Settings.zoom), 1);
  });

  testWindow('a view is there with the first picture after the click, and Work as it was', (tester) async {
    final mac = _Mac();
    final app = await pumpWindow(tester, setups: [(d) => d.lazy<NativeWindows>((_) => mac)]);
    await tester.tap(find.byType(EditableText).last);
    await app.settle();
    final focus = FocusManager.instance.primaryFocus, chat = tester.state(find.byType(PhoneChat).first);
    expect(focus!.context!.findAncestorWidgetOfExactType<EditableText>(), isNotNull);
    for (final (name, page) in [('Sessions', SessionsPage), ('Devices', DevicesPage)]) {
      await tester.tap(find.descendant(of: find.byType(TitleBar), matching: find.text(name)));
      await tester.pump();
      expect(find.byType(page), findsOneWidget, reason: name);
      expect(find.byType(PhoneChat), findsNothing);
      await app.settle();
      expect(focus.hasFocus, isFalse);
    }
    // The shortcuts work here too.
    await tester.sendKeyDownEvent(LogicalKeyboardKey.metaLeft);
    await tester.sendKeyEvent(LogicalKeyboardKey.keyK);
    await tester.sendKeyUpEvent(LogicalKeyboardKey.metaLeft);
    await app.settle();
    expect(app.window.state.popup, isNotNull);
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await app.settle();
    await tester.tap(find.descendant(of: find.byType(TitleBar), matching: find.text('Work')));
    await tester.pump();
    expect(tester.state(find.byType(PhoneChat).first), same(chat));
    await app.settle();
    expect(focus.hasFocus, isTrue);
    // Two clicks on a button of the title bar are not a double click on the bar.
    expect(mac.zoomed, 0);
    final bar = tester.getRect(find.byType(TitleBar));
    await tester.tapAt(bar.centerLeft + const Offset(4, 0));
    await tester.tapAt(bar.centerLeft + const Offset(4, 0));
    await tester.pump();
    expect(mac.zoomed, 1);
  });

  testWindow('the buttons of the columns are there in Work only', (tester) async {
    final app = await pumpWindow(tester);
    expect(find.bySemanticsLabel('Dock'), findsWidgets);
    for (final v in [MainView.sessions, MainView.devices]) {
      app.window.show(v);
      await app.settle();
      for (final name in ['Left column', 'Dock', 'Right column']) {
        expect(find.bySemanticsLabel(name), findsNothing);
      }
    }
  });

  testWindow('the chat answers a permission, and the bar follows', (tester) async {
    final app = await pumpWindow(tester);
    await tester.tap(find.text('Yes'));
    await app.settle();
    expect(find.text('1 Needs you'), findsOneWidget);
    await app.settle(const Duration(seconds: 3));
    expect(app.read<SessionsCubit>().find(wave)!.state, SessionState.done);
    await app.settle();
    await app.shot('shell-answered');
    expect(find.textContaining('ready to look at', findRichText: true), findsWidgets);
  });

  testWindow('sending a message in the chat', (tester) async {
    final app = await pumpWindow(tester);
    await tester.tap(find.text('Fix paging'));
    await app.settle();
    app.read<SessionsCubit>().stop(fixPaging);
    await app.settle();
    await tester.enterText(find.byType(EditableText).last, 'Please choose for me');
    await app.settle();
    await tester.tap(find.bySemanticsLabel('Send'));
    await app.settle(const Duration(seconds: 3));
    await app.shot('shell-question');
    final field = tester.widgetList<EditableText>(find.byType(EditableText)).last;
    expect(field.controller.text, isEmpty, reason: 'the message is in the chat now');
    expect(app.read<SessionsCubit>().find(fixPaging)!.state, SessionState.ask);
  });

  for (final (name, size) in const [('small', Size(720, 460)), ('large', Size(2200, 1200))]) {
    testWindow('a $name window', (tester) async {
      final app = await pumpWindow(tester, size: size);
      await app.shot('shell-$name');
    });
  }

  testWindow('no folder, other views, settings, zoom', (tester) async {
    var app = await pumpWindow(tester, place: null);
    await app.shot('shell-start');
    app.run('view.sessions');
    await app.settle();
    await app.shot('shell-sessions');
    app.read<SettingsCubit>().set(Settings.zoom, 1.3);
    app.window.openPlace(apiMac);
    app.read<EngineCubit>().show(EngineState.reconnecting);
    await app.settle();
    await app.shot('shell-zoomed');
  });

  testWindow('the settings window', (tester) async {
    final app = await pumpWindow(tester, kind: WindowKind.settings, section: 'Voice', size: const Size(900, 816));
    expect(find.textContaining('Voice'), findsWidgets);
    await app.shot('settings');
  });
}
