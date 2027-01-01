import 'dart:async';
import 'dart:ui' show PointerDeviceKind;

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:playdown_desktop/data/models.dart' show Place;
import 'package:playdown_desktop/dialogs/folder_dialog.dart';
import 'package:playdown_desktop/devices/device_state.dart';
import 'package:playdown_desktop/devices/load_chart.dart';
import 'package:playdown_desktop/devices/own_usage.dart' show closedWords;
import 'package:playdown_desktop/devices/parts.dart' show DeviceLine;
import 'package:playdown_desktop/kit/kit.dart' show IconBtn, Ring, Switcher;
import 'package:playdown_desktop/state/access.dart';
import 'package:playdown_desktop/state/accounts.dart';
import 'package:playdown_desktop/state/commands.dart';
import 'package:playdown_desktop/state/files.dart';
import 'package:playdown_desktop/state/setup.dart';
import 'package:playdown_desktop/state/tools.dart';
import 'package:playdown_desktop/state/windows.dart';
import 'package:playdown_desktop/state/work.dart';
import 'package:playdown_mobile/app/di/di.dart' show put;

import '../support/harness.dart';

class _Picks extends NativeWindows {
  String? path;
  @override
  bool get picksFolders => true;
  @override
  Future<String?> pickFolder() async => path;
}

class _Native extends NativeWindows {
  int quits = 0;
  @override
  void quit() => quits++;
}

/// As the engine's: the app ends, and is opened again.
class _Quits extends UpdatesCubit {
  @override
  bool get quits => true;
}

void main() {
  Future<TestApp> page(WidgetTester tester, String id) async {
    final app = await pumpWindow(tester);
    showDevice(app.window, app.deps, id);
    await app.settle();
    return app;
  }

  Future<void> seconds(WidgetTester tester, TestApp app, int n) async {
    for (var i = 0; i < n; i++) {
      await tester.pump(const Duration(seconds: 1));
    }
    await app.settle();
  }

  testWindow('pairs a tablet', (tester) async {
    final app = await page(tester, 'mac');
    await tester.tap(find.text('Pair a device'));
    await app.settle();
    expect(find.text(samplePairCode), findsOneWidget);
    expect(find.text('Open for 10:00'), findsOneWidget);
    await seconds(tester, app, 5);
    expect(find.text('Let “Galaxy Tab” connect?'), findsOneWidget);
    await tester.tap(find.text('View only').last);
    await tester.tap(find.text('Approve'));
    await app.settle();
    expect(app.read<DevicesCubit>().find('galaxy')!.viewOnly, isTrue);
    expect(find.text('Paired Galaxy Tab'), findsOneWidget);
    await tester.pump(const Duration(seconds: 3));
  });

  testWindow('the code runs out', (tester) async {
    final app = await page(tester, 'mac');
    app.read<DevicesCubit>().add(sampleNewDevice);
    app.run('devices.pair');
    await seconds(tester, app, 602);
    expect(find.text('The code expired.'), findsOneWidget);
    await tester.tap(find.text('New code'));
    await app.settle();
    expect(find.text('M4TR-8HWP'), findsOneWidget);
  });

  testWindow('a browser has a code of its own, and comes in without a question', (tester) async {
    String? copied;
    tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, (call) async {
      if (call.method == 'Clipboard.setData') copied = (call.arguments as Map)['text'] as String;
      return null;
    });
    final app = await page(tester, 'mac');
    app.read<DevicesCubit>().add(sampleNewDevice);
    app.run('devices.pair');
    await app.settle();
    expect(find.text(sampleBrowserCode), findsNothing, reason: 'only with HTTPS');
    await tester.tap(find.text('Turn on…'));
    await app.settle();
    await tester.tap(find.text('Turn on'));
    await app.settle();
    expect(app.read<SettingsCubit>().get(DeviceSettings.https), isTrue);
    expect(find.text(sampleBrowserCode), findsOneWidget);
    await app.shot('devices-pair');
    await tester.tap(find.text('Copy link').last);
    await app.settle();
    expect(Uri.parse(copied!).queryParameters, containsPair('c', 'K7Q29XMF'));
    expect(Uri.parse(copied!).queryParameters['f'], isNotEmpty);
    await tester.tap(find.text('Copy link').first);
    await seconds(tester, app, 4);
    expect(copied, contains('481207'));
    expect(app.read<DevicesCubit>().find('safari'), isNotNull);
    expect(find.text(samplePairCode), findsOneWidget, reason: 'still open for the next one');
    await tester.pump(const Duration(seconds: 3));
  });

  testWindow('without computers this Mac can join one, and leave it', (tester) async {
    final app = await page(tester, 'studio');
    for (final name in ['Studio', 'Mac mini']) {
      await tester.tap(find.text(name).first);
      await app.settle();
      await tester.tap(find.text('Remove'));
      await app.settle();
      expect(find.text('Remove “$name”?'), findsOneWidget);
      await tester.tap(find.text('Remove').last);
      await app.settle();
    }
    expect(app.read<PlacesCubit>().state.any((p) => p.node == 'mini'), isFalse);
    expect(app.read<SessionsCubit>().state.any((s) => s.ref.node == 'mini'), isFalse);

    app.run('devices.pair');
    await app.settle();
    final fields = find.byType(EditableText);
    await tester.enterText(fields.first, 'mini.tail1234.ts.net');
    await tester.enterText(fields.last, '12');
    await tester.tap(find.text('Join'));
    await app.settle();
    expect(find.text('That code is wrong or has expired. Check it on the other computer.'), findsOneWidget);
    await app.shot('devices-join');
    // How it can end without a yes; this Mac stays as it is.
    for (final (code, said) in [
      ('DENYDENY', 'Mac mini said no'),
      ('WAITWAIT', 'Nobody answered on Mac mini'),
      ('FAKEFAKE', 'This is another computer'),
      ('BUSYBUSY', 'Mac mini is busy'),
      ('SELFSELF', 'That is this Mac'),
      ('OLDFOLKS', 'Update Playdown on Mac mini'),
      ('PASTPAST', 'That code is wrong or has expired. Check it on the other computer.'),
    ]) {
      await tester.enterText(fields.last, code);
      await tester.tap(find.text('Join'));
      await app.settle();
      await tester.tap(find.text('Join'));
      await seconds(tester, app, 3);
      expect(find.text(said), findsOneWidget);
      expect(app.read<DevicesCubit>().master, '');
      if (code == 'FAKEFAKE') await app.shot('devices-join-ended');
      if (code != 'PASTPAST') await tester.tap(find.text('Try again'));
      await app.settle();
    }
    // A link has the code in it.
    await tester.enterText(fields.last, '');
    await tester.enterText(fields.first, 'playdown://pair?c=K7Q29XMF&a=mini.tail1234.ts.net&n=Mac%20mini&f=3b9c');
    await tester.tap(find.text('Join'));
    await app.settle();
    expect(find.textContaining('Dina’s iPhone, Work tablet and Office PC lose access'), findsOneWidget);
    await app.shot('devices-join-ask');
    await tester.tap(find.text('Join'));
    await app.settle();
    expect(find.text('Approve on Mac mini'), findsOneWidget);
    await seconds(tester, app, 3);
    expect(app.read<DevicesCubit>().master, 'mini');
    expect(find.text('Pair a device'), findsNothing);
    expect(app.read<DevicesCubit>().find('iphone'), isNull);
    // The master is shown in Devices, and nothing on it opens from here.
    expect(app.read<PlacesCubit>().state.any((p) => p.node == 'mini'), isFalse);
    expect(app.read<SessionsCubit>().state.any((s) => s.ref.node == 'mini'), isFalse);
    showDevice(app.window, app.deps, 'mini');
    await app.settle();
    expect(find.text('Master'), findsOneWidget);
    expect(find.text('Only on Mac mini'), findsOneWidget);
    for (final gone in ['Open in new window', 'Rename', 'Remove', 'Folders', 'Load', 'Top processes']) {
      expect(find.text(gone), findsNothing, reason: gone);
    }
    await app.shot('devices-master');
    openFolderDialog(app.window, app.deps);
    await app.settle();
    expect(find.text('Mac mini'), findsNWidgets(2), reason: 'the list and the page, not the dialog');
    app.window.closePopup();
    showDevice(app.window, app.deps, 'mac');
    await app.settle();
    expect(find.text('Remote access'), findsNothing);
    await app.shot('devices-joined');
    app.run('devices.pair');
    await app.settle();
    expect(find.text('This Mac has joined Mac mini. Pair devices there.'), findsOneWidget);
    expect(find.text(samplePairCode), findsNothing);
    app.window.closePopup();
    await app.settle();
    await tester.tap(find.text('Leave'));
    await app.settle();
    await tester.tap(find.text('Leave').last);
    await app.settle();
    expect(app.read<DevicesCubit>().find('mini'), isNull);
    expect(app.read<DevicesCubit>().find('iphone'), isNotNull, reason: 'back without pairing again');
    expect(app.read<SettingsCubit>().get(DeviceSettings.remote), isFalse);
    await tester.pump(const Duration(seconds: 3));
  });

  testWindow('Telegram: set up, how it is, and off', (tester) async {
    final app = await page(tester, 'mac');
    final settings = app.read<SettingsCubit>(), access = app.read<AccessCubit>();
    Future<void> press(String words) async {
      await tester.ensureVisible(find.text(words).last);
      await tester.tap(find.text(words).last);
      await app.settle();
    }

    await press('Set up…');
    final fields = find.byType(EditableText);
    await tester.enterText(fields.at(fields.evaluate().length - 2), '123:made-up');
    await app.settle();
    await app.shot('telegram-dialog');
    // Without a chat: the bot tells which one it is.
    await press('Turn on');
    expect(settings.get(DeviceSettings.telegramToken), '123:made-up');
    access.emit(access.state.copyWith(botTrouble: 'There is no chat yet. Send the bot a message.'));
    await app.settle();
    expect(find.textContaining('There is no chat yet'), findsOneWidget);
    await app.shot('telegram-no-chat');
    await press('Change…');
    await tester.enterText(find.byType(EditableText).last, '42');
    await app.settle();
    await press('Save');
    expect(settings.get(DeviceSettings.telegram), '42');
    expect(settings.get(DeviceSettings.telegramToken), '123:made-up', reason: 'as it was');
    access.emit(access.state.copyWith(botTrouble: '', bot: 'my_bot'));
    await app.settle();
    expect(find.text('From @my_bot to chat 42'), findsOneWidget);
    expect(find.text('Change…'), findsNothing);
    await tester.tap(
      find.descendant(
        of: find.ancestor(of: find.text('Telegram messages'), matching: find.byType(DeviceLine)),
        matching: find.text('Turn off'),
      ),
    );
    await app.settle();
    expect(settings.get(DeviceSettings.telegramToken), '');
    expect(find.text('Set up…'), findsOneWidget);
  });

  test('how long only the menu bar was there', () {
    expect(closedWords(const [], 1), 'none in these 24 hours');
    expect(closedWords(const [(0, .5)], 0), '30 min');
    expect(closedWords(const [(0, .25), (.5, .75)], 1), '12 h');
  });

  testWindow('Playdown itself is the first of the list, with a page of its own', (tester) async {
    final app = await page(tester, 'mac');
    expect(find.text('58 MB'), findsNothing);
    expect(find.text('CPU 3.0%'), findsOneWidget);
    final row = find.text('RAM 58 MB');
    expect(tester.getTopLeft(row).dy, lessThan(tester.getTopLeft(find.text('THIS MAC')).dy));
    await tester.tap(row);
    await app.settle();
    expect(find.byType(Ring), findsNWidgets(4), reason: 'CPU and memory, of the engine and of the app');
    expect(find.text('58 MB'), findsOneWidget);
    expect(find.textContaining('Menu bar only: 7 h 19 min'), findsOneWidget);
    expect(find.text('Rename'), findsNothing);
    await tester.tap(find.text('7 d'));
    await app.settle();
    await tester.runAsync(() async {
      final c = find.byType(Image).evaluate().first;
      await precacheImage((c.widget as Image).image, c);
    });
    await app.settle();
    await app.shot('own-usage');
    showDevice(app.window, app.deps, 'mac');
    await app.settle();
    expect(find.text('Rename'), findsOneWidget);
  });

  testWindow('the charts tell the value under the mouse', (tester) async {
    final app = await page(tester, 'mac');
    final mark = find.byWidgetPredicate((w) => w is CustomPaint && w.painter is ChartMark);
    ChartMark of(int i) => tester.widgetList<CustomPaint>(mark).elementAt(i).painter! as ChartMark;
    expect(of(0).at.value, isNull);
    final mouse = await tester.createGesture(kind: PointerDeviceKind.mouse);
    await mouse.addPointer(location: Offset.zero);
    await mouse.moveTo(tester.getCenter(mark.first));
    await app.settle();
    final i = of(0).at.value!;
    expect(i, closeTo(of(0).points.length / 2, 1));
    expect(of(0).say(i).$1, '${(of(0).points[i] * 100).round()}%');
    expect(of(0).say(i).$2, matches(r'^\d\d:\d\d$'));
    await app.shot('chart-value');
    await mouse.moveTo(tester.getTopRight(mark.last) + const Offset(-2, 20));
    await app.settle();
    expect(of(0).at.value, isNull);
    expect(of(1).say(of(1).at.value!).$1, matches(r'^\d+% · [\d.]+ GB$'));
    await app.shot('chart-value-end');
  });

  testWindow('this Mac: rings, a new name', (tester) async {
    final app = await page(tester, 'mac');
    expect(find.byType(Ring), findsNWidgets(2));
    await tester.tap(find.text('Rename'));
    await app.settle();
    await tester.enterText(find.byType(EditableText).last, 'Studio');
    await tester.testTextInput.receiveAction(TextInputAction.done);
    await app.settle();
    expect(app.read<DevicesCubit>().find('mac')!.name, 'Studio');
  });

  testWindow('ends a process, copies a file, switches access', (tester) async {
    final app = await page(tester, 'mini');
    expect(find.byWidgetPredicate((w) => w is IconBtn && w.name.startsWith('End ')), findsWidgets);
    await tester.tap(find.byWidgetPredicate((w) => w is IconBtn && w.name == 'End psql'));
    await app.settle();
    expect(find.text('psql'), findsOneWidget, reason: 'it asks first');
    await app.shot('end-process');
    await tester.tap(find.text('End'));
    await app.settle();
    expect(find.text('psql'), findsNothing);
    await tester.tap(find.text('Copy a file there'));
    await app.settle();
    await tester.tap(find.text('Copy'));
    await app.settle();
    expect(find.textContaining('Copied '), findsOneWidget);
    await tester.tap(find.text('7 d'));
    await app.settle();
    expect(app.read<SettingsCubit>().get(DeviceSettings.range), 2);
    showDevice(app.window, app.deps, 'iphone');
    await app.settle();
    await tester.tap(find.text('View only').last);
    await app.settle();
    expect(app.read<DevicesCubit>().find('iphone')!.viewOnly, isTrue);
    await tester.pump(const Duration(seconds: 3));
  });

  Future<TestApp> settings(WidgetTester tester, String section) =>
      pumpWindow(tester, kind: WindowKind.settings, section: section, size: const Size(900, 816));

  testWindow('settings change the app', (tester) async {
    final app = await settings(tester, 'General');
    await tester.tap(find.text('Light'));
    await app.settle();
    expect(app.read<SettingsCubit>().get(Settings.theme), ThemePick.light);
    await tester.tap(find.text('Right').last);
    await app.settle();
    final work = app.read<WindowsCubit>().state.work.first.id;
    expect(app.read<WindowCubit>(work).state.dockSide, DockSide.right);

    await tester.enterText(find.byType(EditableText).first, 'wrap');
    await app.settle();
    await tester.tap(find.text('Wrap long lines'));
    await app.settle();
    expect(app.read<WindowsCubit>().state.settings, 'Editor');
    await tester.tap(find.byType(Switcher).first);
    await app.settle();
    expect(app.read<SettingsCubit>().get(Settings.wordWrap), isTrue);
  });

  testWindow('records a shortcut and asks about a taken one', (tester) async {
    final app = await settings(tester, 'Shortcuts');
    await tester.enterText(find.byType(EditableText).last, 'rename');
    await app.settle();
    Future<void> record(LogicalKeyboardKey key) async {
      await tester.tap(find.bySemanticsLabel(RegExp('^Shortcut of Rename')).first);
      await app.settle();
      expect(find.text('Press keys…'), findsOneWidget);
      await tester.sendKeyDownEvent(LogicalKeyboardKey.metaLeft);
      await tester.sendKeyEvent(key);
      await tester.sendKeyUpEvent(LogicalKeyboardKey.metaLeft);
      await app.settle();
    }

    await record(LogicalKeyboardKey.keyP);
    expect(find.text('⌘P is used by Go to file'), findsOneWidget);
    await app.shot('settings-Shortcuts-conflict');
    await tester.tap(find.text('Cancel'));
    await app.settle();
    await record(LogicalKeyboardKey.keyU);
    final own = app.read<ShortcutsCubit>();
    expect(app.read<Commands>().all.where((c) => keysLabel(own.of(c)) == '⌘U'), hasLength(1));
    await tester.tap(find.text('Reset'));
    await app.settle();
    expect(own.state, isEmpty);
  });

  testWindow('records a shortcut right after Settings opens; Esc and a click elsewhere cancel', (tester) async {
    final app = await settings(tester, 'Shortcuts'), own = app.read<ShortcutsCubit>();
    final keys = find.bySemanticsLabel(RegExp('^Shortcut of New window'));
    Future<void> record() async {
      await tester.tap(keys.first);
      await app.settle();
      expect(find.text('Press keys…'), findsOneWidget);
    }

    await record();
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await app.settle();
    expect(find.text('Press keys…'), findsNothing);
    await record();
    await tester.tap(find.text('General').last);
    await app.settle();
    expect(find.text('Press keys…'), findsNothing);
    await tester.tap(find.text('Shortcuts').first);
    await app.settle();
    // From one to the other.
    await tester.tap(find.bySemanticsLabel(RegExp('^Shortcut of Close window')).first);
    await app.settle();
    await record();
    expect(own.state, isEmpty);
    await tester.sendKeyDownEvent(LogicalKeyboardKey.metaLeft);
    await tester.sendKeyEvent(LogicalKeyboardKey.keyU);
    await tester.sendKeyUpEvent(LogicalKeyboardKey.metaLeft);
    await app.settle();
    expect(find.text('Press keys…'), findsNothing);
    expect(keysLabel(own.state['window.new']), '⌘U');
    expect(own.state, hasLength(1));
  });

  testWindow('updates to the new version', (tester) async {
    final app = await settings(tester, 'Updates');
    await tester.tap(find.text('Check for update'));
    await app.settle(const Duration(seconds: 1));
    await tester.tap(find.text('Update to 2.1.0'));
    await app.settle(const Duration(seconds: 2));
    await tester.tap(find.text('Restart to finish'));
    await app.settle();
    await tester.tap(find.text('Restart'));
    await app.settle();
    expect(find.text('Playdown 2.1.0'), findsOneWidget);
    expect(find.text('Restart engine'), findsOneWidget);
  });

  testWindow('an update with an engine: typed text is asked about, then the app quits', (tester) async {
    final native = _Native();
    final app = await pumpWindow(
      tester,
      kind: WindowKind.settings,
      setups: [put<UpdatesCubit>(_Quits()), put<NativeWindows>(native)],
    );
    app.read<WindowsCubit>().openSettings('Updates');
    app.read<FilesCubit>().edit(webApp, 'package.json', 'typed');
    await app.settle();
    await tester.tap(find.text('Check for update'));
    await app.settle(const Duration(seconds: 1));
    await tester.tap(find.text('Update to 2.1.0'));
    await app.settle(const Duration(seconds: 2));
    Future<void> restart() async {
      await tester.tap(find.text('Restart to finish'));
      await app.settle();
      await tester.tap(find.text('Restart'));
      await app.settle();
      expect(find.text('Save changes before restarting?'), findsOneWidget);
    }

    await restart();
    await tester.tap(find.text('Cancel'));
    await app.settle();
    expect(native.quits, 0);
    await restart();
    await app.shot('settings-Updates-unsaved');
    await tester.tap(find.text('Save all'));
    await app.settle();
    expect((native.quits, app.read<FilesCubit>().of(webApp).drafts.length), (1, 0));
  });

  testWindow('an engine of before an update: asked before it is replaced', (tester) async {
    final app = await pumpWindow(tester), engine = app.read<EngineCubit>()..newer();
    await app.settle();
    await app.shot('engine-old');
    await tester.tap(find.text('Restart now'));
    await app.settle();
    expect(find.text('Restart the engine?'), findsOneWidget);
    await tester.tap(find.text('Cancel'));
    await app.settle();
    expect(engine.state, EngineState.updateWaiting);
    await tester.tap(find.bySemanticsLabel('Close').first);
    await app.settle();
    expect(engine.state, EngineState.ready);
  });

  testWindow('agent setup: take, give back, add and restore', (tester) async {
    final app = await settings(tester, 'Agent setup');
    SetupMark? codex() => app.read<SetupCubit>().state.rows.first.marks['codex'];
    await tester.tap(find.bySemanticsLabel('Codex reads it: release-notes'));
    await app.settle();
    expect(find.text('Remove release-notes from Codex?'), findsOneWidget);
    await tester.tap(find.text('Remove'));
    await app.settle();
    expect(codex(), SetupMark.off);
    await tester.tap(find.text('Backups…'));
    await app.settle();
    await tester.tap(find.text('Restore'));
    await app.settle();
    await tester.tap(find.text('Restore').last);
    await app.settle();
    expect(codex(), SetupMark.on);
    await tester.tap(find.text('Add a rule'));
    await app.settle();
    await tester.enterText(find.byType(EditableText).at(1), 'Small files');
    await tester.enterText(find.byType(EditableText).at(2), 'Keep files small.');
    await app.settle();
    await tester.tap(find.text('Save'));
    await app.settle();
    expect(find.text('Small files'), findsOneWidget);
    await tester.pump(const Duration(seconds: 3));
  });

  testWindow('accounts: a bad name, a good one, a provider', (tester) async {
    final app = await settings(tester, 'Accounts and limits');
    await tester.tap(find.text('Add account'));
    await app.settle();
    await tester.enterText(find.byType(EditableText).last, 'a b');
    await tester.tap(find.text('Add').first);
    await app.settle();
    expect(find.textContaining('Use a short name'), findsOneWidget);
    await tester.enterText(find.byType(EditableText).last, 'home');
    await tester.tap(find.text('Add').first);
    await app.settle();
    expect(find.text('~/.claude-home'), findsOneWidget);
    final codex = find.byWidgetPredicate((w) => w is Switcher && !w.on).first;
    await tester.ensureVisible(codex);
    await app.settle();
    await tester.tap(codex);
    await app.settle();
    expect(find.text('Connected'), findsOneWidget);
    // Those without a login only when asked for.
    expect(find.text('No login on this computer'), findsNothing);
    await tester.ensureVisible(find.textContaining('Show all'));
    await app.settle();
    await tester.tap(find.textContaining('Show all'));
    await app.settle();
    expect(find.text('No login on this computer'), findsWidgets);
  });

  testWindow('accounts: Node.js is missing, a login is in the Keychain', (tester) async {
    Future<TestApp> of(Accounts now) => pumpWindow(
      tester,
      kind: WindowKind.settings,
      section: 'Accounts and limits',
      size: const Size(900, 816),
      setups: [put<AccountsCubit>(AccountsCubit.of(now))],
    );
    const work = ExtraAccount('work', '~/.claude-work', signedIn: true, locked: true);
    final app = await of(const Accounts(needsNode: true, brew: true, extra: [work]));
    await app.shot('accounts-node');
    expect(find.text('Login is in the Keychain'), findsOneWidget);
    expect(find.text('Allow…'), findsOneWidget);
    // Choosing the reader asks for both, one after the other.
    final accounts = app.read<AccountsCubit>();
    await tester.tap(find.text('quota-axi'));
    await app.settle();
    expect(find.text('Install Node.js?'), findsOneWidget);
    await tester.tap(find.text('Install'));
    await app.settle();
    expect(find.text('Install quota-axi?'), findsOneWidget);
    expect((accounts.state.needsNode, accounts.state.reader), (false, false));
    await tester.tap(find.text('Cancel'));
    await app.settle();
    expect(accounts.state.reader, isFalse);
    await tester.tap(find.text('quota-axi'));
    await app.settle();
    await tester.tap(find.text('Install'));
    await app.settle();
    expect((accounts.state.reader, accounts.state.quota?.on, accounts.state.statusLine), (true, true, false));
    await tester.tap(find.text('Status line'));
    await app.settle();
    expect((accounts.state.quota?.on, accounts.state.statusLine), (false, true));
    await tester.tap(find.text('Off'));
    await app.settle();
    expect((accounts.state.quota?.on, accounts.state.statusLine), (false, false));
  });

  testWindow('the engine stops and starts from settings', (tester) async {
    final app = await settings(tester, 'General');
    await tester.ensureVisible(find.text('Stop'));
    await app.settle();
    await tester.tap(find.text('Stop'));
    await app.settle();
    await tester.tap(find.text('Stop anyway'));
    await app.settle();
    expect(app.read<EngineCubit>().state, EngineState.stopped);
    await tester.tap(find.text('Start'));
    await app.settle(const Duration(seconds: 2));
    expect(app.read<EngineCubit>().state, EngineState.ready);
  });

  testWindow("open folder on this Mac: the Mac's own panel", (tester) async {
    final mac = _Picks();
    final app = await pumpWindow(tester, place: null, setups: [put<NativeWindows>(mac)]);
    unawaited(openFolderDialog(app.window, app.deps));
    await app.settle();
    expect(app.window.state.place, isNull, reason: 'cancelled');
    mac.path = '~/code/scripts';
    unawaited(openFolderDialog(app.window, app.deps));
    await app.settle();
    expect(find.byType(FolderDialog), findsNothing);
    expect(app.window.state.place, const Place('mac', '~/code/scripts'));
    // Another computer has no such panel.
    unawaited(openFolderDialog(app.window, app.deps, node: 'mini'));
    await app.settle();
    expect(find.byType(FolderDialog), findsOneWidget);
  });

  testWindow('open folder: types into folders, picks, looks inside', (tester) async {
    final app = await pumpWindow(tester);
    openFolderDialog(app.window, app.deps);
    await app.settle();
    expect(find.text('~/code/design-kit'), findsOneWidget);
    final field = find.descendant(of: find.byType(FolderDialog), matching: find.byType(EditableText));
    await tester.enterText(field, '~/code/de');
    await app.settle();
    expect(find.text('~/code/design-kit'), findsOneWidget);
    expect(find.text('~/code/scripts'), findsNothing);
    await tester.tap(find.text('~/code/design-kit'));
    await app.settle();
    await app.shot('folder-dialog');
    await tester.tap(find.text('Open'));
    await app.settle();
    // paging.ts has unsaved changes.
    await tester.tap(find.text('Discard and open'));
    await app.settle();
    expect(app.window.state.place!.path, '~/code/design-kit');
  });
}
