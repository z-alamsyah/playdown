// The status bar: the open file at the left, the work and the app at the right.
// In the colour of the window; words and icons on it are black or white, and
// what needs a look has a ground of its own, to be seen on any colour.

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

/// Words and icons on the bar.
Color _inkOf(BuildContext context) => readableOn(context.accent.main);

TextStyle _words(Color color, {FontWeight w = FontWeight.w500}) => ui(12, w: w, color: color);

/// 'RAM 82%', or '2 need you', on a ground that is seen on every colour.
class _Alert extends StatelessWidget {
  const _Alert({required this.child, this.bad = false});

  final Widget child;
  final bool bad;

  static const warnGround = Color(0xFFFFD33D), badGround = Color(0xFFFFFFFF);
  static const warnInk = Color(0xFF000000), badInk = Color(0xFFB3141D);

  @override
  Widget build(BuildContext context) => Container(
    padding: const EdgeInsets.symmetric(horizontal: 5),
    decoration: BoxDecoration(color: bad ? badGround : warnGround, borderRadius: BorderRadius.circular(4)),
    child: child,
  );
}

class StatusBar extends StatelessWidget {
  const StatusBar({super.key});

  @override
  Widget build(BuildContext context) => Container(
    height: Sz.statusBar,
    padding: const EdgeInsets.symmetric(horizontal: 4),
    decoration: BoxDecoration(
      color: context.accent.main,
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
    final ink = _inkOf(context);
    return Row(
      children: [
        Flexible(
          child: _Item(
            children: [
              PdIcon(Ic.file, size: 14, color: ink),
              Flexible(
                child: Text(
                  file,
                  style: mono(11.5, w: FontWeight.w500, color: ink),
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                ),
              ),
              if (unsaved) ...[UnsavedDot(size: 6, color: ink), const Text('Unsaved')],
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
    final ink = _inkOf(context);
    // At the same shares as the colours of the meters.
    Widget meter(String name, int used) => used < 70
        ? Text('$name $used%')
        : _Alert(
            bad: used >= 90,
            child: Text('$name $used%', style: _words(used >= 90 ? _Alert.badInk : _Alert.warnInk, w: FontWeight.w600)),
          );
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
              _Alert(
                child: Row(
                  mainAxisSize: MainAxisSize.min,
                  spacing: 5,
                  children: [
                    const StateGlyph(SessionState.ask, size: 10, color: _Alert.warnInk),
                    Text(
                      asks == 1 ? '1 needs you' : '$asks need you',
                      style: _words(_Alert.warnInk, w: FontWeight.w600),
                    ),
                  ],
                ),
              ),
            ],
          ),
        if (busy > 0)
          _Item(
            tip: 'Show sessions',
            onTap: () => window.show(MainView.sessions),
            children: [
              StateGlyph(SessionState.work, size: 10, color: ink),
              Text('$busy working'),
            ],
          ),
        const _Line(),
        _Item(
          opens: ('devices', const DevicesPopover()),
          children: [
            PdIcon(Ic.devices, size: 15, color: ink),
            Text(near == 1 ? '1 device' : '$near devices'),
          ],
        ),
        if (context.can(Cap.awake))
          _Item(
            opens: ('awake', const AwakePopover()),
            children: [
              PdIcon(awake ? Ic.coffee : Ic.sleep, size: 15, color: ink),
              Text(awake ? 'Awake' : 'May sleep'),
            ],
          ),
        _Item(
          opens: ('theme', const ThemePopover()),
          children: [
            PdIcon(themeIcon(theme), size: 15, color: ink),
            Text(theme.short),
          ],
        ),
        _Item(
          opens: ('zoom', const ZoomPopover()),
          tip: 'Zoom',
          children: [
            PdIcon(Ic.zoomin, size: 15, color: ink),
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
                color: on || s.hovered ? _inkOf(context).withValues(alpha: on ? .2 : .1) : null,
                borderRadius: BorderRadius.circular(4),
              ),
              child: PdIcon(icon, size: 15, flip: flip, color: _inkOf(context)),
            ),
          ),
        );
}

class _Line extends StatelessWidget {
  const _Line();

  @override
  Widget build(BuildContext context) => Container(
    width: 1,
    height: 12,
    margin: const EdgeInsets.symmetric(horizontal: 5),
    color: _inkOf(context).withValues(alpha: .3),
  );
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
      color: hovered ? _inkOf(context).withValues(alpha: .1) : null,
      child: DefaultTextStyle(
        style: _words(_inkOf(context)),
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
