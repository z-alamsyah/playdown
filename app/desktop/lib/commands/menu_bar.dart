// The Mac's menu bar. It acts on the active window.

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';
import 'package:re_editor/re_editor.dart';

import '../data/caps.dart';
import '../data/models.dart';
import '../dialogs/dialogs.dart';
import '../state/commands.dart';
import '../state/settings.dart';
import '../state/window.dart';
import '../state/windows.dart';
import '../state/work.dart';
import 'menu_layout.dart';
import 'run_at.dart';

/// Above all windows, once.
class AppMenus extends StatelessWidget {
  const AppMenus({super.key, required this.child});

  final Widget child;

  @override
  Widget build(BuildContext context) => PlatformMenuBar(menus: buildMenus(context), child: child);
}

/// The menus for the window in front. A menu item has no tick of its own in
/// Flutter, so what is on begins with one.
List<PlatformMenuItem> buildMenus(BuildContext context) {
  final windows = context.watch<WindowsCubit>().state, deps = context.deps;
  final all = context.read<Commands>(), own = context.watch<ShortcutsCubit>();
  context.watch<SettingsCubit>();
  context.watch<Caps>();
  final active = windows.all.any((w) => w.id == windows.active) ? windows.active : null;
  final at = active == null ? null : CommandContext(deps, active);
  // What is on and off changes with nearly everything a window does; the
  // menus are built again only when one of them looks different.
  if (at != null) {
    context.select(
      (WindowCubit _) => [
        for (final c in all.all) ...[
          all.isOn(c, at),
          all.offers(c.id, at),
          c.checked?.call(at) ?? false,
          mayRun(at, c.id),
        ],
      ].map((b) => b ? '1' : '0').join(),
      active,
    );
  }

  final used = <String>{};
  PlatformMenuItem? item(String id, {String? label}) {
    final c = all.find(id);
    if (c == null || !all.offers(id, at)) return null;
    used.add(id);
    final on = at?.window.state != null && (c.checked?.call(at!) ?? false);
    final enabled = at == null ? _alone.contains(id) : all.isOn(c, at) && mayRun(at, id);
    return PlatformMenuItem(
      label: '${on ? '✓ ' : ''}${label ?? c.title}',
      shortcut: own.of(c),
      onSelected: !enabled
          ? null
          : () {
              // With every window closed, quitting still has to ask somewhere.
              final id = deps.read<WindowsCubit>().state.active ?? (c.id == 'window.new' ? null : _open(deps));
              id == null ? _open(deps) : all.run(c.id, CommandContext(deps, id));
            },
    );
  }

  List<PlatformMenuItem> group(List<String> ids) => [
    for (final id in ids)
      ...switch (id) {
        '>recent' => [_recent(context, at)],
        '>theme' => [
          PlatformMenu(
            label: 'Theme',
            menus: [for (final t in ThemePick.values) ?item('theme.${t.name}', label: t.label)],
          ),
        ],
        '>tabs' => [
          PlatformMenu(label: 'Tab 1 to 9', menus: [for (var i = 1; i < 10; i++) ?item('tab.$i')]),
        ],
        '>edit' => const <PlatformMenuItem>[],
        '>windows' => _windowList(context, windows),
        _ => [?item(id)],
      },
  ];

  PlatformMenu menu(String name) {
    final groups = [
      if (name == 'Edit') ..._edit,
      for (final ids in menuLayout[name]!) group(ids),
      [
        // From areas that added a command after this list was written.
        for (final c in all.all)
          if (c.group == name && !c.hidden && !used.contains(c.id) && !_placed.contains(c.id)) ?item(c.id),
      ],
    ];
    return PlatformMenu(
      label: name,
      menus: [
        for (final g in groups)
          if (g.isNotEmpty) PlatformMenuItemGroup(members: g),
      ],
    );
  }

  List<PlatformMenuItem> provided(List<PlatformProvidedMenuItemType> types) => [
    for (final t in types)
      if (PlatformProvidedMenuItem.hasMenu(t)) PlatformProvidedMenuItem(type: t),
  ];
  return [
    PlatformMenu(
      label: 'Playdown',
      menus: [
        for (final g in [
          [?item('app.about'), ?item('app.updates')],
          [?item('app.settings')],
          provided(const [PlatformProvidedMenuItemType.servicesSubmenu]),
          provided(const [
            PlatformProvidedMenuItemType.hide,
            PlatformProvidedMenuItemType.hideOtherApplications,
            PlatformProvidedMenuItemType.showAllApplications,
          ]),
          [?item('app.quit')],
        ])
          if (g.isNotEmpty) PlatformMenuItemGroup(members: g),
      ],
    ),
    for (final name in menuNames) menu(name),
  ];
}

/// Work with no window open.
const _alone = {'window.new', 'app.settings', 'app.quit', 'app.about', 'app.updates', 'help.shortcuts'};

final _placed = {for (final groups in menuLayout.values) ...groups.expand((g) => g)};

String _open(Deps deps) => deps.read<WindowsCubit>().openWork();

PlatformMenuItem _recent(BuildContext context, CommandContext? at) {
  final places = context.watch<PlacesCubit>().state, deps = context.deps;
  final names = context.watch<DevicesCubit>();
  void open(Place p) =>
      at == null || at.windowId == 'settings' ? deps.read<WindowsCubit>().openWork(p) : openPlace(at.window, p, deps);
  return PlatformMenu(
    label: 'Open recent',
    menus: [for (final p in places.take(9)) PlatformMenuItem(label: names.placeName(p), onSelected: () => open(p))],
  );
}

List<PlatformMenuItem> _windowList(BuildContext context, WindowsState windows) => [
  for (final w in windows.work)
    PlatformMenuItem(
      label:
          '${w.id == windows.active ? '✓ ' : ''}'
          '${context.select((WindowCubit c) => c.state.place?.name, w.id) ?? 'New window'}',
      onSelected: () => context.read<WindowsCubit>().focus(w.id),
    ),
  if (windows.all.any((w) => w.kind == WindowKind.settings))
    PlatformMenuItem(
      label: '${windows.active == 'settings' ? '✓ ' : ''}Settings',
      onSelected: () => context.read<WindowsCubit>().focus('settings'),
    ),
];

/// Cut, copy and paste go to whatever has the keyboard: a text field, the
/// phone's chat and the terminal know Flutter's intents, the code editor its
/// own.
final _edit = <List<PlatformMenuItem>>[
  [
    _act(
      'Undo',
      const UndoTextIntent(SelectionChangedCause.toolbar),
      const CodeShortcutUndoIntent(),
      _k(LogicalKeyboardKey.keyZ),
    ),
    _act(
      'Redo',
      const RedoTextIntent(SelectionChangedCause.toolbar),
      const CodeShortcutRedoIntent(),
      _k(LogicalKeyboardKey.keyZ, shift: true),
    ),
  ],
  [
    _act(
      'Cut',
      const CopySelectionTextIntent.cut(SelectionChangedCause.toolbar),
      const CodeShortcutCutIntent(),
      _k(LogicalKeyboardKey.keyX),
    ),
    _act('Copy', CopySelectionTextIntent.copy, const CodeShortcutCopyIntent(), _k(LogicalKeyboardKey.keyC)),
    _act(
      'Paste',
      const PasteTextIntent(SelectionChangedCause.toolbar),
      const CodeShortcutPasteIntent(),
      _k(LogicalKeyboardKey.keyV),
    ),
    _act(
      'Select all',
      const SelectAllTextIntent(SelectionChangedCause.toolbar),
      const CodeShortcutSelectAllIntent(),
      _k(LogicalKeyboardKey.keyA),
    ),
  ],
];

SingleActivator _k(LogicalKeyboardKey k, {bool shift = false}) => SingleActivator(k, meta: true, shift: shift);

PlatformMenuItem _act(String label, Intent text, Intent code, SingleActivator keys) => PlatformMenuItem(
  label: label,
  shortcut: keys,
  onSelected: () {
    final at = FocusManager.instance.primaryFocus?.context;
    if (at == null) return;
    for (final intent in [text, code]) {
      final action = Actions.maybeFind<Intent>(at, intent: intent);
      if (action != null && action.isEnabled(intent)) {
        Actions.of(at).invokeAction(action, intent, at);
        return;
      }
    }
  },
);
