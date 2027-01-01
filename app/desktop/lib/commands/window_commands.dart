// What the menus have besides the commands of the areas: about, help, and the
// windows themselves.

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../dialogs/dialogs.dart';
import '../kit/kit.dart';
import '../state/commands.dart';
import '../state/panes.dart';
import '../state/window.dart';
import '../state/work.dart';
import '../state/windows.dart';
import 'commands.dart';

void registerWindowCommands(Commands all) {
  void add(
    String id,
    String title,
    String group,
    void Function(CommandContext c) run, {
    SingleActivator? keys,
    bool Function(CommandContext c)? on,
  }) => all.add(Command(id, title, group: group, run: run, shortcut: keys, enabled: on));
  NativeWindows native(CommandContext c) => c.deps.read<NativeWindows>();

  add(
    'app.about',
    'About Playdown',
    'Playdown',
    (c) => c.window.open(Popup('about', dim: true, (_) => const _About())),
  );
  add('app.updates', 'Check for updates…', 'Playdown', (c) => c.windows.openSettings('Updates'));

  add(
    'window.minimize',
    'Minimize',
    'Window',
    (c) => native(c).minimize(c.windowId),
    keys: const SingleActivator(LogicalKeyboardKey.keyM, meta: true),
  );
  add('window.zoom', 'Zoom', 'Window', (c) => native(c).zoom(c.windowId));
  add(
    'window.moveTab',
    'Move tab to new window',
    'Window',
    moveTab,
    on: (c) => c.state.view == MainView.work && c.state.place != null && c.state.tab != null,
  );
  add('window.front', 'Bring all to front', 'Window', (c) {
    // The active one last, so that it stays in front.
    for (final w in c.windows.state.all) {
      if (w.id != c.windowId) native(c).focus(w.id);
    }
    c.windows.focus(c.windowId);
  });

  add('agent.skills', 'Skills, agents, commands…', 'Session', (c) => openPalette(c.window, PaletteMode.skills));
  add('help.playdown', 'Playdown help', 'Help', (c) => c.window.open(Popup('help', dim: true, (_) => const _Help())));
  add('help.log', 'Show engine log', 'Help', (c) => showEngineLog(c.window, c.deps.read<EngineCubit>()));
}

/// The tab in front goes to a window of its own, on the same folder.
void moveTab(CommandContext c) {
  final tab = c.state.tab, place = c.state.place, pane = c.state.panes.focusedLeaf.id;
  if (tab == null || place == null) return;
  final id = c.windows.openWork(place), to = c.deps.read<WindowCubit>(id);
  // A new window opens the sessions of the folder; this one has one thing.
  to.panes((_) => Panes.of([tab]));
  c.window.closeTab(pane, tab);
}

class _About extends StatelessWidget {
  const _About();

  @override
  Widget build(BuildContext context) {
    final engine = context.watch<EngineCubit>().version;
    return DialogFrame(
      title: 'Playdown',
      width: 320,
      actions: [
        Btn(
          'Copy',
          small: true,
          onTap: () => copyWords(context.window, 'Playdown $appVersionAndBuild, engine $engine'),
        ),
        Btn('OK', small: true, kind: BtnKind.primary, autofocus: true, onTap: context.window.closePopup),
      ],
      child: Text('Version $appVersionAndBuild\nEngine ${engine.isEmpty ? 'not running' : engine}'),
    );
  }
}

class _Help extends StatelessWidget {
  const _Help();

  static const _rows = [
    ('⌘K', 'Search'),
    ('⌘N', 'Start an agent'),
    ('⌘O', 'Open a folder'),
    ('⌘T', 'New terminal'),
    ('⇧⌘N', 'New window'),
  ];

  @override
  Widget build(BuildContext context) => DialogFrame(
    title: 'Playdown help',
    width: 380,
    actions: [
      Btn(
        'All shortcuts',
        small: true,
        onTap: () {
          context.window.closePopup();
          context.run('help.shortcuts');
        },
      ),
      Btn('Close', small: true, kind: BtnKind.primary, autofocus: true, onTap: context.window.closePopup),
    ],
    child: Column(
      mainAxisSize: MainAxisSize.min,
      children: [
        for (final (keys, words) in _rows)
          SizedBox(
            height: 28,
            child: Row(
              children: [
                SizedBox(
                  width: 64,
                  child: Align(alignment: Alignment.centerLeft, child: Kbd(keys)),
                ),
                Text(words, style: Tx.row),
              ],
            ),
          ),
      ],
    ),
  );
}
