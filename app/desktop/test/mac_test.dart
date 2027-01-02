// What the app asks of the Mac: Finder, pasted pictures, notifications. And
// the files that cannot be shown or saved.

import 'dart:convert';

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:playdown_desktop/data/models.dart' show Device, DeviceKind, DeviceState;
import 'package:playdown_desktop/data/sample/engine.dart';
import 'package:playdown_desktop/devices/device_state.dart' show DeviceSettings;
import 'package:playdown_desktop/dialogs/dialogs.dart' show requestQuit;
import 'package:playdown_desktop/kit/kit.dart';
import 'package:playdown_desktop/settings/general.dart';
import 'package:playdown_desktop/shell/notices.dart';
import 'package:playdown_desktop/state/commands.dart';
import 'package:playdown_desktop/state/files.dart';
import 'package:playdown_desktop/state/panes.dart';
import 'package:playdown_desktop/state/terminals.dart';
import 'package:playdown_desktop/state/windows.dart';
import 'package:playdown_desktop/state/work.dart' show DevicesCubit;
import 'package:playdown_desktop/terminal/terminal.dart' show TerminalPane;
import 'package:playdown_mobile/app/di/di.dart';
import 'package:playdown_mobile/features/composer/drafts.dart' show draftKey;
import 'package:playdown_mobile/features/composer/unsent_files.dart' show UnsentFiles;
import 'package:playdown_mobile/ui/chat/chat.dart' show Composer;

import 'support/harness.dart';

class _Mac extends NativeWindows {
  final shown = <String>[], opened = <String>[], said = <(String, String, String, bool)>[];
  bool onDisk = true, hasQuit = false;
  Pasted? board;

  @override
  Future<bool> reveal(String path) async {
    shown.add(path);
    return onDisk;
  }

  @override
  Future<bool> openFile(String path) async {
    opened.add(path);
    return onDisk;
  }

  @override
  Future<Pasted?> pasted() async => board;
  @override
  void notify(String id, String title, String body, {bool front = false}) => said.add((id, title, body, front));
  @override
  void quit() => hasQuit = true;
}

/// A picture of one pixel.
final _png = base64Decode(
  'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==',
);

void main() {
  late _Mac mac;
  setUp(() => mac = _Mac());
  List<Setup> setups() => [(d) => d.lazy<NativeWindows>((_) => mac)];

  testWindow('Reveal in Finder', (t) async {
    final app = await pumpWindow(t, setups: setups());
    Future<void> reveal() async {
      await t.tap(find.text('plan.md').first, buttons: 2);
      await app.settle();
      await t.tap(find.text('Reveal in Finder'));
      await app.settle();
    }

    await reveal();
    expect(mac.shown, ['~/code/web-app/docs/plan.md']);
    expect(find.textContaining('not on this disk'), findsNothing);
    mac.onDisk = false;
    await reveal();
    expect(find.textContaining('not on this disk'), findsOneWidget);
  });

  testWindow('files that cannot be shown', (t) async {
    final app = await pumpWindow(t, place: apiMac, setups: setups());
    app.window.openFile('db/dump.sql');
    await app.settle();
    expect(find.text('Too large to open'), findsOneWidget);
    expect(find.textContaining('0 words'), findsNothing);
    await app.shot('file-too-large');
    await t.tap(find.text('Reveal in Finder'));
    expect(mac.shown, ['~/code/api/db/dump.sql']);

    app.window.openFile('bin/api.bin');
    await app.settle();
    expect(find.text('Not a text file'), findsOneWidget);
    await t.tap(find.text('Open in default app'));
    expect(mac.opened, ['~/code/api/bin/api.bin']);
    await app.shot('file-binary');

    app.window
      ..openFile('reports/load.html')
      ..changeFile('reports/load.html', (v) => v.copyWith(preview: true));
    await app.settle();
    expect(find.text('No preview'), findsOneWidget);
    await app.shot('file-no-preview');
    await t.tap(find.text('Edit source'));
    await app.settle();
    expect(find.text('No preview'), findsNothing);

    app.window.openFile('LICENSE');
    await app.settle();
    expect(find.text('Read only'), findsOneWidget);
    await app.shot('file-read-only');
    app.read<FilesCubit>().edit(apiMac, 'LICENSE', 'x');
    expect(app.read<FilesCubit>().of(apiMac).isUnsaved('LICENSE'), isFalse);
  });

  testWindow('a file on another computer is not on this disk', (t) async {
    final app = await pumpWindow(t, place: apiMini, setups: setups());
    app.window.openFile('db/dump.sql');
    await app.settle();
    await t.tap(find.text('Reveal in Finder'));
    await app.settle();
    expect(mac.shown, isEmpty);
    expect(find.text('This file is on Mac mini'), findsOneWidget);
  });

  testWindow('a save that fails keeps the text, and nothing closes', (t) async {
    final app = await pumpWindow(t, place: apiMac, setups: setups());
    const path = 'deploy/prod.env.example';
    final files = app.read<FilesCubit>();
    app.window.openFile(path);
    files.edit(apiMac, path, 'PORT=9090');
    await app.settle();
    app.run('file.save');
    await app.settle();
    expect(find.text('Couldn’t save prod.env.example: permission denied'), findsOneWidget);
    expect(files.of(apiMac).isUnsaved(path), isTrue);
    await app.shot('file-save-failed');

    app.run('tab.close');
    await app.settle();
    await t.tap(find.text('Save'));
    await app.settle();
    expect(app.window.state.panes.allTabs, contains(const FileTab(path)));

    requestQuit(CommandContext(app.deps, app.windowId));
    await app.settle();
    await t.tap(find.text('Save all'));
    await app.settle();
    expect(mac.hasQuit, isFalse);
    expect(files.of(apiMac).isUnsaved(path), isTrue);
  });

  testWindow('paste in a chat: a picture, a file, text', (t) async {
    final app = await pumpWindow(t, setups: setups());
    app.window.openSession(fixPaging);
    await app.settle();
    final field = find.descendant(of: find.byType(Composer), matching: find.byType(EditableText)).first;
    await t.tap(field);
    await app.settle();
    Future<void> paste() async {
      await t.sendKeyDownEvent(LogicalKeyboardKey.metaLeft);
      await t.sendKeyEvent(LogicalKeyboardKey.keyV);
      await t.sendKeyUpEvent(LogicalKeyboardKey.metaLeft);
      await app.settle();
    }

    mac.board = Pasted(pictures: [('picture.png', _png)]);
    await paste();
    expect(app.read<UnsentFiles>().peek(draftKey(fixPaging.chat))!.single.name, 'picture.png');
    expect(t.widget<Composer>(find.byType(Composer).first).attachments.single.label, 'picture.png');
    await app.shot('chat-pasted-picture');

    mac.board = const Pasted(paths: ['/tmp/notes.txt']);
    await paste();
    expect(t.widget<EditableText>(field).controller.text, contains('/tmp/notes.txt'));

    mac.board = null;
    t.binding.defaultBinaryMessenger.setMockMethodCallHandler(
      SystemChannels.platform,
      (call) async => call.method == 'Clipboard.getData' ? {'text': 'only words'} : null,
    );
    await paste();
    expect(t.widget<EditableText>(field).controller.text, contains('only words'));
    expect(app.read<UnsentFiles>().peek(draftKey(fixPaging.chat)), hasLength(1));

    mac.board = Pasted(pictures: [for (var i = 0; i < 8; i++) ('p$i.png', _png)]);
    await paste();
    expect(app.read<UnsentFiles>().peek(draftKey(fixPaging.chat)), hasLength(6));
  });

  testWindow('notifications, and a click on one', (t) async {
    final app = await pumpWindow(t, setups: setups());
    final notices = app.read<Notices>(), engine = app.read<SampleEngine>();
    expect(mac.said, isEmpty);
    engine.send(seed, 'permission');
    await app.settle(const Duration(seconds: 3));
    final name = engine.find(seed)!.name;
    expect(mac.said.single, ('session:$seed', 'Agent needs input', name, false));
    engine.answer(seed, allow: true);
    await app.settle(const Duration(seconds: 3));
    expect(mac.said.last.$2, 'Agent finished');

    // The one in front says so, and the switch turns it off.
    app.window.openSession(seed);
    engine.send(seed, 'permission');
    await app.settle(const Duration(seconds: 3));
    expect(mac.said.last.$4, isTrue);
    final n = mac.said.length;
    app.read<SettingsCubit>().set(GeneralSettings.notifyDone, false);
    engine.answer(seed, allow: true);
    await app.settle(const Duration(seconds: 3));
    expect(mac.said, hasLength(n));

    // Terminals: off at first.
    app.read<TerminalsCubit>().interrupt('dev');
    await app.settle();
    expect(mac.said, hasLength(n));
    app.read<SettingsCubit>().set(GeneralSettings.notifyTerminal, true);
    app.window.showTerminal('zsh');
    await app.settle();
    app.read<TerminalsCubit>().screen('zsh')!.textInput('pnpm build\r');
    await app.settle();
    expect(mac.said.last, ('terminal:zsh', 'Command failed (exit 1)', 'zsh', true));

    notices.open('session:$intro');
    await app.settle();
    expect(app.window.state.place, docsSite);
    expect(app.window.state.session, intro);
    notices.open('terminal:zsh');
    await app.settle();
    expect(app.window.state.place, webApp);
    // A device in the menu of the icon, also before it is known.
    final devices = app.read<DevicesCubit>(), one = devices.state.last.id;
    notices.open('device:$one');
    await app.settle();
    expect(app.window.state.view, MainView.devices);
    expect(app.read<SettingsCubit>().get(DeviceSettings.selected), one);
    app.window.show(MainView.work);
    notices.openSoon('device:mac');
    await app.settle();
    expect(app.window.state.view, MainView.devices);
    expect(app.read<SettingsCubit>().get(DeviceSettings.selected), 'mac');
    app.window.show(MainView.work);
    notices.openSoon('device:later');
    await app.settle();
    expect(app.window.state.view, MainView.work);
    devices.add(
      const Device(id: 'later', name: 'Later', kind: DeviceKind.phone, state: DeviceState.on, status: 'Online'),
    );
    await app.settle();
    expect(app.window.state.view, MainView.devices);
    expect(app.read<SettingsCubit>().get(DeviceSettings.selected), 'later');
    app.window.show(MainView.work);
    notices.openSoon('session:$intro');
    await app.settle();
    expect(app.window.state.view, MainView.work);
    expect(app.window.state.place, docsSite);
    notices.open('session:mac/gone');
    notices.open('nonsense');
  });

  testWindow('four terminals side by side, then in rows', (t) async {
    final app = await pumpWindow(t);
    app.window.splitDock(term: 'zsh');
    app.run('terminal.split');
    app.run('terminal.split');
    await app.settle();
    expect(app.window.state.bench.dockSplit, hasLength(4));
    expect(find.byType(TerminalPane), findsNWidgets(4));
    await app.shot('term-four');
    // A tab that is shown already only gets the focus.
    app.window.showTerminal('zsh');
    expect(app.window.state.bench.dockSplit, hasLength(4));
    app.window.dockAt(DockSide.right);
    await app.settle();
    await app.shot('term-four-right');
    final third = app.window.state.bench.dockSplit[2];
    app.read<TerminalsCubit>().end(third);
    await app.settle();
    expect(app.window.state.bench.dockSplit, hasLength(3));
    app.run('terminal.unsplit');
    await app.settle();
    expect(find.byType(TerminalPane), findsOneWidget);
    expect(app.window.state.bench.dock, hasLength(3));
    expect(app.window.state.bench.dockActive, 'zsh');
    expect(Sz.dockMin, greaterThan(0));
  });
}
