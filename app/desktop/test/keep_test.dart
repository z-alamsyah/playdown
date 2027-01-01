// What is still there after the app was closed and opened again.

import 'dart:io';

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:playdown_desktop/dialogs/quit.dart';
import 'package:playdown_desktop/settings/general.dart';
import 'package:playdown_desktop/shell/app.dart';
import 'package:playdown_desktop/state/commands.dart';
import 'package:playdown_desktop/state/keep.dart';
import 'package:playdown_desktop/state/panes.dart';
import 'package:playdown_desktop/state/terminals.dart';
import 'package:playdown_desktop/state/windows.dart';
import 'package:playdown_mobile/app/di/di.dart';

import 'support/harness.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();
  late Directory folder;
  late File file;
  setUp(() {
    folder = Directory.systemTemp.createTempSync('keep');
    file = File('${folder.path}/a/desktop.json');
  });
  tearDown(() => folder.deleteSync(recursive: true));

  /// Runs [use] in an app of its own, then closes it as quitting does.
  Future<void> app(void Function(Deps deps, WindowsCubit windows) use) async {
    final deps = desktopDeps([make<Keep>((_) => Keep(file))]);
    use(deps, deps.read<WindowsCubit>());
    await Future<void>.delayed(Duration.zero);
    deps.read<Keep>().write();
    await deps.close();
  }

  test('settings and shortcuts', () async {
    const own = SingleActivator(LogicalKeyboardKey.keyP, meta: true, alt: true);
    await app((d, _) {
      d.read<SettingsCubit>()
        ..set(Settings.theme, ThemePick.light)
        ..set(Settings.zoom, 1)
        ..zoomBy(.2)
        ..set(Settings.editorSize, 14.0)
        ..set(GeneralSettings.notifyDone, false)
        ..set(QuitSettings.pick, QuitPick.keep)
        ..set(const Setting('not.kept', 1), 2);
      d.read<ShortcutsCubit>()
        ..set('file.save', own)
        ..set('edit.find', null);
    });
    await app((d, _) {
      final s = d.read<SettingsCubit>();
      expect(s.get(Settings.theme), ThemePick.light);
      expect(s.get(Settings.zoom), 1.2);
      expect(s.get(Settings.editorSize), 14.0);
      expect(s.get(GeneralSettings.notifyDone), isFalse);
      expect(s.get(QuitSettings.pick), QuitPick.keep);
      expect(s.get(const Setting('not.kept', 1)), 1);
      final keys = d.read<ShortcutsCubit>().state;
      expect(keysLabel(keys['file.save']), '⌥⌘P');
      expect(keys['file.save']!.trigger, LogicalKeyboardKey.keyP);
      expect(keys.containsKey('edit.find'), isTrue);
      expect(keys['edit.find'], isNull);
    });
  });

  test('windows with their panes, tabs, dock and colour', () async {
    await app((d, windows) async {
      expect(windows.openKept(), isFalse);
      final a = windows.openWork(webApp), b = windows.openWork(apiMac);
      d.read<WindowCubit>(a)
        ..openTab(const FileTab('docs/plan.md'))
        ..split(DropSide.down)
        ..changeFile('docs/plan.md', (v) => v.copyWith(line: 5, preview: true, find: true))
        ..splitDock(term: 'zsh')
        ..resizeLeft(30)
        ..dockAt(DockSide.right);
      // This terminal is gone after a restart.
      await d.read<WindowCubit>(b).newTerminal();
      d.read<WindowCubit>(b).show(MainView.sessions);
      // As it was kept until 2.0.0 (3).
      d.read<SettingsCubit>().set(Setting<int>('window.colour.$b', 0, keep: true), 3);
      windows.openSettings();
    });
    await app((d, windows) {
      expect(windows.openKept(), isTrue);
      expect([for (final w in windows.state.all) w.id], ['w1', 'w2']);
      expect(windows.state.active, 'w2');
      final a = d.read<WindowCubit>('w1').state, b = d.read<WindowCubit>('w2').state;
      expect(a.place, webApp);
      expect(a.panes.leaves, hasLength(3));
      expect(a.tab, const FileTab('docs/plan.md'));
      expect(a.fileView('docs/plan.md').line, 5);
      expect(a.fileView('docs/plan.md').preview, isTrue);
      expect(a.fileView('docs/plan.md').find, isFalse);
      expect(a.bench.dockSplit, ['dev', 'zsh']);
      expect(a.dockSide, DockSide.right);
      expect(a.leftWidth, const WindowState().leftWidth + 30);
      expect(b.view, MainView.sessions);
      expect(b.bench.dock, ['api']);
      expect(b.bench.dockActive, 'api');
      expect(d.read<SettingsCubit>().get(GeneralSettings.colour), 3, reason: 'now of all windows');
      windows.closeWindow('w2');
      expect(windows.openWork(), 'w3');
      expect(d.read<TerminalsCubit>().find('t1'), isNull);
    });
    await app((d, windows) {
      expect(windows.openKept(), isTrue);
      expect([for (final w in windows.state.all) w.id], ['w1', 'w3']);
      expect(d.read<WindowCubit>('w3').state.place, isNull);
      expect(d.read<SettingsCubit>().get(GeneralSettings.colour), 3);
    });
  });

  test('a broken file or a broken part of it does no harm', () async {
    file.parent.createSync(recursive: true);
    for (final text in const [
      '',
      '{"wind',
      '[]',
      '{"set.zoom":"big","set.theme":"pink","shortcuts":{"file.save":7},"windows":3}',
      '{"windows":["x",{"id":"../w"},{"id":7}]}',
    ]) {
      file.writeAsStringSync(text);
      final d = desktopDeps([make<Keep>((_) => Keep(file))]);
      expect(d.read<WindowsCubit>().openKept(), isFalse, reason: text);
      expect(d.read<SettingsCubit>().get(Settings.zoom), 1.0);
      expect(d.read<SettingsCubit>().get(Settings.theme), ThemePick.dark);
      expect(d.read<ShortcutsCubit>().state, isEmpty);
      await d.close();
    }
    file.writeAsStringSync(
      '{"windows":[{"id":"w4","place":{"node":"mac","path":"~/code/web-app"},"leftWidth":99999,"view":"none",'
      '"benches":[{"place":{"node":"mac","path":"~/code/web-app"},"focused":9,"dock":[],"active":"x","split":["x"],'
      '"panes":{"id":1,"axis":"horizontal","weights":[1],"parts":[]}}]}]}',
    );
    final e = desktopDeps([make<Keep>((_) => Keep(file))]);
    expect(e.read<WindowsCubit>().openKept(), isTrue);
    final w = e.read<WindowCubit>('w4').state;
    expect(w.place, isNull);
    expect(w.leftWidth, lessThan(1000));
    // A change just before the end does not write after it.
    final text = file.readAsStringSync();
    await e.close();
    await Future<void>.delayed(const Duration(milliseconds: 600));
    expect(file.readAsStringSync(), text);
  });

  testWindow('it writes by itself a moment after a change', (t) async {
    final app = await pumpWindow(t, setups: [make<Keep>((_) => Keep(file))]);
    app.window.toggleLeft();
    await app.settle(const Duration(seconds: 1));
    expect(file.readAsStringSync(), contains('"left":false'));
  });
}
