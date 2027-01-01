// Commands over windows, columns, panes and tabs.

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../data/models.dart';
import '../dialogs/dialogs.dart';
import '../settings/general.dart' show GeneralSettings;
import '../state/commands.dart';
import '../state/panes.dart';
import '../state/settings.dart';
import '../state/window.dart';
import '../state/windows.dart';
import '../state/work.dart';

SingleActivator _k(LogicalKeyboardKey k, {bool shift = false, bool alt = false}) =>
    SingleActivator(k, meta: true, shift: shift, alt: alt);

void registerShellCommands(Commands all) {
  bool work(CommandContext c) => c.state.view == MainView.work && c.state.place != null;
  bool hasTab(CommandContext c) => work(c) && c.state.tab != null;

  void add(
    String id,
    String title,
    String group,
    void Function(CommandContext c) run, {
    SingleActivator? keys,
    bool Function(CommandContext c)? on,
    bool Function(CommandContext c)? checked,
    bool hidden = false,
  }) => all.add(
    Command(id, title, group: group, run: run, shortcut: keys, enabled: on, checked: checked, hidden: hidden),
  );

  // ---- windows
  add(
    'window.new',
    'New window',
    'File',
    (c) => c.windows.openWork(_newPlace(c.deps)),
    keys: _k(LogicalKeyboardKey.keyN, shift: true),
  );
  add('window.close', 'Close window', 'File', (c) => requestClose(c.deps, c.windowId));

  // ---- tabs
  add(
    'tab.close',
    'Close tab',
    'File',
    // With no tab left, the window.
    (c) => hasTab(c) ? closeTabs(c, c.state.panes.focusedLeaf.id, [c.state.tab!]) : requestClose(c.deps, c.windowId),
    keys: _k(LogicalKeyboardKey.keyW),
  );
  add(
    'tab.closeOthers',
    'Close other tabs',
    'File',
    (c) {
      final l = c.state.panes.focusedLeaf;
      closeTabs(c, l.id, [
        for (final t in l.tabs)
          if (t != l.active) t,
      ]);
    },
    keys: _k(LogicalKeyboardKey.keyW, alt: true),
    on: (c) => work(c) && c.state.panes.focusedLeaf.tabs.length > 1,
  );
  add(
    'tab.closeAll',
    'Close all tabs',
    'File',
    (c) {
      final l = c.state.panes.focusedLeaf;
      closeTabs(c, l.id, l.tabs);
    },
    keys: _k(LogicalKeyboardKey.keyW, shift: true),
    on: hasTab,
  );
  add(
    'tab.next',
    'Next tab',
    'Go',
    (c) => c.window.nextTab(1),
    keys: const SingleActivator(LogicalKeyboardKey.tab, control: true),
    on: hasTab,
  );
  add(
    'tab.previous',
    'Previous tab',
    'Go',
    (c) => c.window.nextTab(-1),
    keys: const SingleActivator(LogicalKeyboardKey.tab, control: true, shift: true),
    on: hasTab,
  );
  const digits = [
    LogicalKeyboardKey.digit1, LogicalKeyboardKey.digit2, LogicalKeyboardKey.digit3, //
    LogicalKeyboardKey.digit4, LogicalKeyboardKey.digit5, LogicalKeyboardKey.digit6,
    LogicalKeyboardKey.digit7, LogicalKeyboardKey.digit8, LogicalKeyboardKey.digit9,
  ];
  for (final (i, d) in digits.indexed) {
    add(
      'tab.${i + 1}',
      'Tab ${i + 1}',
      'Go',
      (c) {
        final l = c.state.panes.focusedLeaf;
        c.window.panes((p) => p.activate(l.id, l.tabs[i]));
      },
      keys: _k(d),
      on: (c) => work(c) && c.state.panes.focusedLeaf.tabs.length > i,
      hidden: true,
    );
  }

  // ---- panes
  add(
    'pane.splitRight',
    'Split right',
    'View',
    (c) => c.window.split(DropSide.right),
    keys: _k(LogicalKeyboardKey.backslash),
    on: hasTab,
  );
  add('pane.splitDown', 'Split down', 'View', (c) => c.window.split(DropSide.down), on: hasTab);
  bool many(CommandContext c) => work(c) && c.state.panes.leaves.length > 1;
  add(
    'pane.next',
    'Next group',
    'Go',
    (c) => c.window.nextPane(1),
    keys: _k(LogicalKeyboardKey.arrowRight, alt: true),
    on: many,
  );
  add(
    'pane.previous',
    'Previous group',
    'Go',
    (c) => c.window.nextPane(-1),
    keys: _k(LogicalKeyboardKey.arrowLeft, alt: true),
    on: many,
  );

  // ---- views and columns
  for (final (v, title) in const [
    (MainView.work, 'Work'),
    (MainView.sessions, 'Sessions'),
    (MainView.devices, 'Devices'),
  ]) {
    add('view.${v.name}', title, 'View', (c) => c.window.show(v), checked: (c) => c.state.view == v);
  }
  bool inWork(CommandContext c) => c.state.view == MainView.work;
  add(
    'view.left',
    'Left column',
    'View',
    (c) => c.window.toggleLeft(),
    keys: _k(LogicalKeyboardKey.keyB),
    on: inWork,
    checked: (c) => c.state.left,
  );
  add('view.right', 'Right column', 'View', (c) => c.window.toggleRight(), on: inWork, checked: (c) => c.state.right);
  add(
    'view.dock',
    'Dock',
    'View',
    (c) => c.window.toggleDock(),
    keys: const SingleActivator(LogicalKeyboardKey.backquote, control: true),
    on: work,
    checked: (c) => c.state.dock,
  );
  add('zoom.in', 'Zoom in', 'View', (c) => c.settings.zoomBy(.1), keys: _k(LogicalKeyboardKey.equal));
  add('zoom.out', 'Zoom out', 'View', (c) => c.settings.zoomBy(-.1), keys: _k(LogicalKeyboardKey.minus));
  add(
    'zoom.reset',
    'Actual size',
    'View',
    (c) => c.settings.set(Settings.zoom, 1),
    keys: _k(LogicalKeyboardKey.digit0),
  );

  // ---- theme and sleep
  for (final t in ThemePick.values) {
    add(
      'theme.${t.name}',
      'Theme: ${t.label}',
      'Theme',
      (c) => c.settings.set(Settings.theme, t),
      checked: (c) => c.settings.get(Settings.theme) == t,
    );
  }
  add(
    'app.awake',
    'Keep awake',
    'Session',
    (c) => c.settings.set(
      Settings.awake,
      c.settings.get(Settings.awake) == AwakePick.off ? AwakePick.always : AwakePick.off,
    ),
    checked: (c) => c.settings.get(Settings.awake) != AwakePick.off,
  );
}

/// What a new window shows: the folder picker, or by Settings the last folder
/// that no window has.
Place? _newPlace(Deps deps) => deps.read<SettingsCubit>().get(GeneralSettings.newWindow) != 'last'
    ? null
    : deps.read<PlacesCubit>().state.where((p) => deps.read<WindowsCubit>().windowOf(p) == null).firstOrNull;
