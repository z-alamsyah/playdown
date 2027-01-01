// Rows the pages of the devices are made of.

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../kit/kit.dart';
import '../state/settings.dart';
import 'device_state.dart';

/// 'Access', with a link at the end, over its rows.
class DeviceBlock extends StatelessWidget {
  const DeviceBlock(this.title, {super.key, this.count, this.link, this.button, this.onLink, required this.children});

  final String title;
  final int? count;
  final String? link;

  /// The same as a button.
  final String? button;
  final VoidCallback? onLink;
  final List<Widget> children;

  @override
  Widget build(BuildContext context) => Column(
    crossAxisAlignment: CrossAxisAlignment.stretch,
    children: [
      Row(
        children: [
          Expanded(
            child: BlockTitle(title, note: count == null ? null : '$count', link: link, onLink: onLink),
          ),
          if (button != null) Btn(button!, small: true, onTap: onLink),
        ],
      ),
      const SizedBox(height: 4),
      ...children,
      const SizedBox(height: 22),
    ],
  );
}

/// A name, maybe a line under it, and a value or a control at the end.
class DeviceLine extends StatelessWidget {
  const DeviceLine(this.name, {super.key, this.note, this.value, this.children = const []});

  final String name;
  final String? note, value;
  final List<Widget> children;

  @override
  Widget build(BuildContext context) => Container(
    constraints: const BoxConstraints(minHeight: 34),
    padding: const EdgeInsets.symmetric(vertical: 5),
    decoration: BoxDecoration(
      border: Border(bottom: BorderSide(color: Ink.line)),
    ),
    child: Row(
      spacing: 10,
      children: [
        Expanded(
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Text(name, style: note == null ? Tx.rowMuted : Tx.body),
              if (note != null) Text(note!, style: Tx.small),
            ],
          ),
        ),
        if (value != null) Text(value!, style: Tx.row),
        ...children,
      ],
    ),
  );
}

/// How far back the charts go, the same for all pages.
class RangePick extends StatelessWidget {
  const RangePick({super.key});

  @override
  Widget build(BuildContext context) => Seg(
    small: true,
    name: 'Time',
    items: const [SegItem('1 h'), SegItem('24 h'), SegItem('7 d')],
    index: context.select((SettingsCubit s) => s.get(DeviceSettings.range)),
    onPick: (i) => context.read<SettingsCubit>().set(DeviceSettings.range, i),
  );
}

/// The icon of the app.
class PlaydownMark extends StatelessWidget {
  const PlaydownMark({super.key, required this.size});

  final double size;

  @override
  Widget build(BuildContext context) => Image.asset(
    'lib/kit/assets/playdown.png',
    width: size,
    height: size,
    filterQuality: FilterQuality.medium,
    excludeFromSemantics: true,
  );
}
