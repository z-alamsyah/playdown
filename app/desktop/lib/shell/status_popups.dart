// What the items of the status bar open above them. All look like the one of
// the meters (LoadPopover): a title, what there is, and a button for the rest.

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../devices/device_list.dart' show DeviceStatus;
import '../devices/devices.dart' show showDevice;
import '../dialogs/pointed.dart';
import '../kit/kit.dart';
import '../state/commands.dart';
import '../state/settings.dart';
import '../state/window.dart';
import '../state/work.dart';

void openAbove(BuildContext context, String id, Widget content) =>
    context.window.open(Popup(id, anchor: context.anchor, (_) => content));

/// One of a few to choose from, or a device: words, and a mark at the end.
class _Row extends StatelessWidget {
  const _Row(this.text, {required this.onTap, this.icon, this.picked, this.end});

  final String text;
  final VoidCallback onTap;
  final String? icon;

  /// Null: nothing is chosen here.
  final bool? picked;
  final Widget? end;

  @override
  Widget build(BuildContext context) {
    final on = picked ?? false;
    return Tap(
      onTap: onTap,
      selected: on,
      radius: 6,
      builder: (_, s) => Container(
        height: 32,
        padding: const EdgeInsets.symmetric(horizontal: 9),
        decoration: BoxDecoration(
          color: on ? context.accent.soft : (s.hovered ? Ink.hover : null),
          borderRadius: BorderRadius.circular(6),
        ),
        child: Row(
          spacing: 9,
          children: [
            if (icon != null) PdIcon(icon!, size: 16, color: on ? PdColors.text : Ink.muted),
            Expanded(
              child: Text(text, style: Tx.body, maxLines: 1, overflow: TextOverflow.ellipsis),
            ),
            ?end,
            if (on) PdIcon(Ic.check, size: 14, color: context.accent.main),
          ],
        ),
      ),
    );
  }
}

class _Box extends StatelessWidget {
  const _Box(this.title, {required this.children, this.width = 280});

  final String title;
  final double width;
  final List<Widget> children;

  @override
  Widget build(BuildContext context) => PointedBox(
    side: PointSide.above,
    width: width,
    title: title,
    child: Column(mainAxisSize: MainAxisSize.min, crossAxisAlignment: CrossAxisAlignment.stretch, children: children),
  );
}

class DevicesPopover extends StatelessWidget {
  const DevicesPopover({super.key});

  @override
  Widget build(BuildContext context) {
    final window = context.window, deps = context.deps, all = context.watch<DevicesCubit>().state;
    final others = [
      for (final d in all)
        if (!d.isThis && d.isComputer) d,
      for (final d in all)
        if (!d.isThis && !d.isComputer) d,
    ];
    void go(String id) {
      window.closePopup();
      showDevice(window, deps, id);
    }

    return _Box(
      'Devices',
      width: 312,
      children: [
        if (others.isEmpty) Text('No other devices.', style: Tx.rowMuted),
        for (final d in others) _Row(d.name, icon: deviceIcon(d.kind), end: DeviceStatus(d), onTap: () => go(d.id)),
        const SizedBox(height: 14),
        Row(
          spacing: 8,
          children: [
            Expanded(
              child: Btn(
                'Pair a device',
                wide: true,
                onTap: () {
                  window.closePopup();
                  context.run('devices.pair');
                },
              ),
            ),
            Expanded(child: Btn('Show details', wide: true, onTap: () => go(all.firstWhere((d) => d.isThis).id))),
          ],
        ),
      ],
    );
  }
}

class AwakePopover extends StatelessWidget {
  const AwakePopover({super.key});

  @override
  Widget build(BuildContext context) {
    final settings = context.watch<SettingsCubit>(), screen = settings.get(Settings.awakeScreen);
    return _Box(
      'Keep this Mac awake',
      children: [
        for (final a in AwakePick.values)
          _Row(a.label, picked: a == settings.get(Settings.awake), onTap: () => settings.set(Settings.awake, a)),
        const SizedBox(height: 10),
        Padding(
          padding: const EdgeInsets.symmetric(horizontal: 9),
          child: Row(
            children: [
              Expanded(child: Text('Keep the screen on too', style: Tx.body)),
              Switcher(
                on: screen,
                name: 'Keep the screen on too',
                onChanged: (on) => settings.set(Settings.awakeScreen, on),
              ),
            ],
          ),
        ),
        const SizedBox(height: 10),
        Padding(
          padding: const EdgeInsets.symmetric(horizontal: 9),
          child: Text('Closing the lid still sleeps', style: Tx.small),
        ),
      ],
    );
  }
}

String themeIcon(ThemePick t) => switch (t) {
  ThemePick.light => Ic.light,
  ThemePick.auto => Ic.auto,
  _ => Ic.dark,
};

class ThemePopover extends StatelessWidget {
  const ThemePopover({super.key});

  @override
  Widget build(BuildContext context) {
    final settings = context.watch<SettingsCubit>();
    return _Box(
      'Theme',
      children: [
        for (final t in ThemePick.values)
          _Row(
            t.label,
            icon: themeIcon(t),
            picked: t == settings.get(Settings.theme),
            onTap: () => settings.set(Settings.theme, t),
          ),
      ],
    );
  }
}

/// It stays where it is and as large as it is while everything else changes,
/// so that its buttons do not run away from the mouse.
class ZoomPopover extends StatefulWidget {
  const ZoomPopover({super.key});

  @override
  State<ZoomPopover> createState() => _ZoomPopoverState();
}

class _ZoomPopoverState extends State<ZoomPopover> {
  late final double _was = context.read<SettingsCubit>().get(Settings.zoom);

  @override
  Widget build(BuildContext context) {
    final settings = context.watch<SettingsCubit>(), zoom = settings.get(Settings.zoom);
    return LayoutBuilder(
      builder: (context, box) => FittedBox(
        fit: BoxFit.fill,
        child: SizedBox.fromSize(
          size: box.biggest * (zoom / _was),
          child: _Box(
            'Zoom',
            width: 232,
            children: [
              Row(
                spacing: 8,
                children: [
                  _Step(Ic.minus, 'Zoom out', zoom <= .7 ? null : () => settings.zoomBy(-.1)),
                  Expanded(
                    child: Text(zoomWords(zoom), style: Tx.number, textAlign: TextAlign.center),
                  ),
                  _Step(Ic.plus, 'Zoom in', zoom >= 1.6 ? null : () => settings.zoomBy(.1)),
                ],
              ),
              const SizedBox(height: 14),
              Btn('Reset to 100%', wide: true, onTap: zoom == 1 ? null : () => settings.set(Settings.zoom, 1)),
            ],
          ),
        ),
      ),
    );
  }
}

String zoomWords(double zoom) => '${(zoom * 100).round()}%';

class _Step extends StatelessWidget {
  const _Step(this.icon, this.name, this.onTap);

  final String icon, name;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) => Tap(
    onTap: onTap,
    label: name,
    radius: 7,
    builder: (_, s) => Container(
      width: 44,
      height: 36,
      alignment: Alignment.center,
      decoration: BoxDecoration(
        color: s.hovered ? PdColors.highest : PdColors.elev,
        border: Border.all(color: PdColors.outline),
        borderRadius: BorderRadius.circular(7),
      ),
      child: PdIcon(icon, size: 16, color: s.enabled ? PdColors.text : Ink.dim),
    ),
  );
}
