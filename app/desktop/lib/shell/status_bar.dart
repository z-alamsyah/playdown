// The status bar: the open file at the left, the work and the app at the right.

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../activity/activity.dart' show LoadPopover;
import '../data/caps.dart';
import '../data/models.dart';
import '../files/compare.dart' show comparisonOf;
import '../kit/kit.dart';
import '../settings/general.dart' show GeneralSettings;
import '../settings/tools.dart' show ToolSettings;
import '../state/commands.dart';
import '../state/files.dart';
import '../state/settings.dart';
import '../state/window.dart';
import '../state/work.dart';

class StatusBar extends StatelessWidget {
  const StatusBar({super.key});

  @override
  Widget build(BuildContext context) => Container(
    height: Sz.statusBar,
    padding: const EdgeInsets.symmetric(horizontal: 4),
    decoration: BoxDecoration(
      color: PdColors.elev,
      border: Border(top: BorderSide(color: Ink.line)),
    ),
    child: LayoutBuilder(
      builder: (context, box) => Row(
        children: [
          Expanded(child: _OpenFile(room: box.maxWidth - 560)),
          _Right(narrow: box.maxWidth < 860),
        ],
      ),
    ),
  );
}

/// What is wide enough: the path, then the caret, then the counts.
class _OpenFile extends StatelessWidget {
  const _OpenFile({required this.room});

  final double room;

  @override
  Widget build(BuildContext context) {
    final file = context.win((w) => w.view == MainView.work ? w.file : null);
    if (file == null) return const SizedBox.shrink();
    final place = context.win((w) => w.place), view = context.win((w) => w.fileView(file));
    final text = context.select((FilesCubit f) => f.of(place).text(file)) ?? '';
    final unsaved = context.select((FilesCubit f) => f.of(place).isUnsaved(file));
    // A picture has no lines; a comparison is not a file.
    final closed = context.select((FilesCubit f) => f.of(place).facts[file]?.closed ?? false);
    final counts = comparisonOf(file) == null && fileType(file) != FileType.image && !closed;
    final words = RegExp(r'\S+').allMatches(text).length;
    return Row(
      children: [
        Flexible(
          child: _Item(
            children: [
              FileIcon(file, size: 14),
              Flexible(
                child: Text(file, style: mono(11), maxLines: 1, overflow: TextOverflow.ellipsis),
              ),
              if (unsaved) ...[const UnsavedDot(size: 6), Text('Unsaved', style: ui(11.5))],
            ],
          ),
        ),
        if (counts && room > 330) _Item(children: [Text('Ln ${view.line}, Col ${view.column}')]),
        if (counts && room > 560) ...[
          const _Line(),
          _Item(children: [Text('${'\n'.allMatches(text).length + 1} lines · $words words · ${text.length} chars')]),
        ],
      ],
    );
  }
}

class _Right extends StatelessWidget {
  const _Right({required this.narrow});

  final bool narrow;

  @override
  Widget build(BuildContext context) {
    final window = context.window;
    final view = context.win((w) => w.view), work = view == MainView.work;
    final left = context.win((w) => w.left), dock = context.win((w) => w.dock), right = context.win((w) => w.right);
    final sessions = context.watch<SessionsCubit>().state;
    final asks = sessions.count(SessionState.ask), busy = sessions.count(SessionState.work);
    final devices = context.watch<DevicesCubit>().state;
    final near = devices.where((d) => d.isUp && !d.isThis).length;
    final settings = context.watch<SettingsCubit>();
    final awake = settings.get(Settings.awake) != AwakePick.off;
    final theme = settings.get(Settings.theme), swap = settings.get(GeneralSettings.filesRight);
    final node = context.win((w) => w.place?.node) ?? devices.first.id;
    final load = context.select((LoadsCubit c) => c.state[node]);
    final plan = context.select((LimitsCubit c) => c.state.firstOrNull?.left);
    return Row(
      children: [
        if ((!work || !right || settings.get(ToolSettings.meters)) && load != null && !narrow) ...[
          Builder(
            builder: (context) => _Item(
              onTap: () => LoadPopover.open(context),
              children: [
                Text('CPU ${load.cpu}%'),
                const SizedBox(width: 2),
                Text('RAM ${load.memPercent}%'),
                if (plan != null) ...[const SizedBox(width: 2), Text('Plan $plan% left')],
              ],
            ),
          ),
          const _Line(),
        ],
        if (asks > 0)
          _Item(
            tip: 'Show sessions',
            onTap: () => window.show(MainView.sessions),
            children: [
              const StateGlyph(SessionState.ask, size: 10),
              Text(
                asks == 1 ? '1 needs you' : '$asks need you',
                style: ui(11.5, w: FontWeight.w600, color: Ink.warn),
              ),
            ],
          ),
        if (busy > 0)
          _Item(
            tip: 'Show sessions',
            onTap: () => window.show(MainView.sessions),
            children: [const StateGlyph(SessionState.work, size: 10), Text('$busy working')],
          ),
        const _Line(),
        _Item(
          menu: (context) => [
            for (final d in devices)
              if (d.isComputer && !d.isThis)
                MenuItem(d.name, note: d.status.toLowerCase(), onTap: () => window.show(MainView.devices)),
            const MenuLine(),
            for (final d in devices)
              if (!d.isComputer)
                MenuItem(d.name, note: d.status.toLowerCase(), onTap: () => window.show(MainView.devices)),
            const MenuLine(),
            MenuItem.command(context, 'devices.pair'),
            MenuItem.command(context, 'view.devices', text: 'Show devices'),
          ],
          children: [
            PdIcon(Ic.devices, size: 14, color: Ink.muted),
            Text(near == 1 ? '1 device' : '$near devices'),
          ],
        ),
        if (context.can(Cap.awake))
          _Item(
            menu: (context) => [
              const MenuHead('Closing the lid still sleeps'),
              for (final a in AwakePick.values)
                MenuItem(
                  a.label,
                  checked: a == settings.get(Settings.awake),
                  onTap: () => settings.set(Settings.awake, a),
                ),
              const MenuLine(),
              MenuItem(
                'Keep the screen on too',
                checked: settings.get(Settings.awakeScreen),
                onTap: () => settings.set(Settings.awakeScreen, !settings.get(Settings.awakeScreen)),
              ),
            ],
            children: [
              PdIcon(awake ? Ic.coffee : Ic.sleep, size: 14, color: awake ? PdColors.text : Ink.muted),
              Text(awake ? 'Awake' : 'May sleep', style: awake ? ui(11.5) : null),
            ],
          ),
        _Item(
          menu: (context) => [
            for (final t in ThemePick.values)
              MenuItem(t.label, checked: t == theme, onTap: () => settings.set(Settings.theme, t)),
          ],
          children: [
            PdIcon(
              switch (theme) {
                ThemePick.light => Ic.light,
                ThemePick.auto => Ic.auto,
                _ => Ic.dark,
              },
              size: 14,
              color: Ink.muted,
            ),
            Text(theme.short),
          ],
        ),
        const _Line(),
        _ColumnButton(
          'Left column',
          Ic.sidebar,
          command: swap ? 'view.right' : 'view.left',
          on: work && (swap ? right : left),
          enabled: work,
          flip: true,
        ),
        _ColumnButton('Dock', Ic.dockb, command: 'view.dock', on: work && dock, enabled: work),
        _ColumnButton(
          'Right column',
          Ic.sidebar,
          command: swap ? 'view.left' : 'view.right',
          on: work && (swap ? left : right),
          enabled: work,
        ),
        const SizedBox(width: 4),
      ],
    );
  }
}

class _ColumnButton extends StatelessWidget {
  const _ColumnButton(
    this.name,
    this.icon, {
    required this.command,
    required this.on,
    required this.enabled,
    this.flip = false,
  });

  final String name, icon, command;
  final bool on, enabled, flip;

  /// No files, no column for them.
  bool _offered(BuildContext context) =>
      command != 'view.left' || context.can(Cap.files, context.win((w) => w.place?.node));

  @override
  Widget build(BuildContext context) => !_offered(context)
      ? const SizedBox.shrink()
      : Padding(
          padding: const EdgeInsets.symmetric(horizontal: 1),
          child: Tap(
            onTap: enabled ? () => context.run(command) : null,
            label: name,
            tip: name,
            keys: keysLabel(context.read<Commands>().find(command)?.shortcut),
            selected: on,
            radius: 4,
            builder: (context, s) => Container(
              width: 24,
              height: 20,
              alignment: Alignment.center,
              decoration: BoxDecoration(
                color: on ? PdColors.highest : (s.hovered ? Ink.hover : null),
                borderRadius: BorderRadius.circular(4),
              ),
              child: PdIcon(icon, size: 15, flip: flip, color: on ? PdColors.text : (s.enabled ? Ink.muted : Ink.dim)),
            ),
          ),
        );
}

class _Line extends StatelessWidget {
  const _Line();

  @override
  Widget build(BuildContext context) =>
      Container(width: 1, height: 12, margin: const EdgeInsets.symmetric(horizontal: 5), color: PdColors.border);
}

class _Item extends StatelessWidget {
  const _Item({required this.children, this.onTap, this.menu, this.tip});

  final List<Widget> children;
  final VoidCallback? onTap;
  final List<MenuEntry> Function(BuildContext context)? menu;
  final String? tip;

  @override
  Widget build(BuildContext context) {
    Widget body(bool hovered) => Container(
      height: 25,
      padding: const EdgeInsets.symmetric(horizontal: 6),
      color: hovered ? Ink.hover : null,
      child: DefaultTextStyle(
        style: ui(11.5, color: Ink.muted),
        maxLines: 1,
        child: Row(mainAxisSize: MainAxisSize.min, spacing: 5, children: children),
      ),
    );
    if (onTap == null && menu == null) return body(false);
    return Tap(
      onTap: onTap ?? () => showMenuUnder(context, menu!(context), up: true, end: true),
      tip: tip,
      radius: 3,
      builder: (_, s) => body(s.hovered),
    );
  }
}
