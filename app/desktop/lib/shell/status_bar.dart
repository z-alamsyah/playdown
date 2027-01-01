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
import 'status_popups.dart';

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
          Expanded(child: _OpenFile(room: box.maxWidth - 680)),
          _Right(narrow: box.maxWidth < 980),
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
                child: Text(file, style: mono(11.5), maxLines: 1, overflow: TextOverflow.ellipsis),
              ),
              if (unsaved) ...[const UnsavedDot(size: 6), Text('Unsaved', style: ui(12))],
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
    final limits = context.watch<LimitsCubit>().state;
    Widget meter(String name, int used) => Text('$name $used%', style: ui(12, color: fullColor(used / 100)));
    return Row(
      children: [
        _Fresh(node, key: ValueKey(node)),
        if ((!work || !right || settings.get(ToolSettings.meters)) && load != null && !narrow) ...[
          _Item(
            opens: ('load', const LoadPopover()),
            children: [
              meter('CPU', load.cpu),
              const SizedBox(width: 2),
              meter('RAM', load.memPercent),
              if (limits.isNotEmpty) ...[const SizedBox(width: 2), const Text('Limit')],
              for (final l in limits) meter(l.short, l.used),
            ],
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
                style: ui(12, w: FontWeight.w600, color: Ink.warn),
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
          opens: ('devices', const DevicesPopover()),
          children: [
            PdIcon(Ic.devices, size: 15, color: Ink.muted),
            Text(near == 1 ? '1 device' : '$near devices'),
          ],
        ),
        if (context.can(Cap.awake))
          _Item(
            opens: ('awake', const AwakePopover()),
            children: [
              PdIcon(awake ? Ic.coffee : Ic.sleep, size: 15, color: awake ? PdColors.text : Ink.muted),
              Text(awake ? 'Awake' : 'May sleep', style: awake ? ui(12) : null),
            ],
          ),
        _Item(
          opens: ('theme', const ThemePopover()),
          children: [
            PdIcon(themeIcon(theme), size: 15, color: Ink.muted),
            Text(theme.short),
          ],
        ),
        _Item(
          opens: ('zoom', const ZoomPopover()),
          tip: 'Zoom',
          children: [
            PdIcon(Ic.zoomin, size: 15, color: Ink.muted),
            Text(zoomWords(settings.get(Settings.zoom))),
          ],
        ),
        // They are of the Work view only.
        if (work) ...[
          const _Line(),
          _ColumnButton(
            'Left column',
            Ic.sidebar,
            command: swap ? 'view.right' : 'view.left',
            on: swap ? right : left,
            flip: true,
          ),
          _ColumnButton('Dock', Ic.dockb, command: 'view.dock', on: dock),
          _ColumnButton(
            'Right column',
            Ic.sidebar,
            command: swap ? 'view.left' : 'view.right',
            on: swap ? left : right,
          ),
        ],
        const SizedBox(width: 4),
      ],
    );
  }
}

/// The load of a computer is read from the moment its window is there: whatever
/// shows it, here or in a column, has it at once.
class _Fresh extends StatefulWidget {
  const _Fresh(this.node, {super.key});

  final String node;

  @override
  State<_Fresh> createState() => _FreshState();
}

class _FreshState extends State<_Fresh> {
  late final void Function() _stop;

  @override
  void initState() {
    super.initState();
    _stop = context.read<LoadsCubit>().watch(widget.node);
  }

  @override
  void dispose() {
    _stop();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => const SizedBox.shrink();
}

class _ColumnButton extends StatelessWidget {
  const _ColumnButton(this.name, this.icon, {required this.command, required this.on, this.flip = false});

  final String name, icon, command;
  final bool on, flip;

  /// No files, no column for them.
  bool _offered(BuildContext context) =>
      command != 'view.left' || context.can(Cap.files, context.win((w) => w.place?.node));

  @override
  Widget build(BuildContext context) => !_offered(context)
      ? const SizedBox.shrink()
      : Padding(
          padding: const EdgeInsets.symmetric(horizontal: 1),
          child: Tap(
            onTap: () => context.run(command),
            label: name,
            tip: name,
            keys: keysLabel(context.read<Commands>().find(command)?.shortcut),
            selected: on,
            radius: 4,
            builder: (context, s) => Container(
              width: 26,
              height: 22,
              alignment: Alignment.center,
              decoration: BoxDecoration(
                color: on ? PdColors.highest : (s.hovered ? Ink.hover : null),
                borderRadius: BorderRadius.circular(4),
              ),
              child: PdIcon(icon, size: 15, flip: flip, color: on ? PdColors.text : Ink.muted),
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
  const _Item({required this.children, this.onTap, this.opens, this.tip});

  final List<Widget> children;
  final VoidCallback? onTap;

  /// What is shown above it, and its name.
  final (String, Widget)? opens;
  final String? tip;

  @override
  Widget build(BuildContext context) {
    Widget body(bool hovered) => Container(
      height: 29,
      padding: const EdgeInsets.symmetric(horizontal: 6),
      color: hovered ? Ink.hover : null,
      child: DefaultTextStyle(
        style: ui(12, color: Ink.muted),
        maxLines: 1,
        child: Row(mainAxisSize: MainAxisSize.min, spacing: 5, children: children),
      ),
    );
    if (onTap == null && opens == null) return body(false);
    return Tap(
      onTap: onTap ?? () => openAbove(context, opens!.$1, opens!.$2),
      tip: tip,
      radius: 3,
      builder: (_, s) => body(s.hovered),
    );
  }
}
