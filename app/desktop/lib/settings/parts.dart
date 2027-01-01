// The rows every section of Settings is made of.

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../kit/kit.dart';
import '../state/settings.dart';

/// 'EXTRA ACCOUNTS'
class SetGroup extends StatelessWidget {
  const SetGroup(this.text, {super.key, this.first = false});

  final String text;

  /// Right under the title of the section.
  final bool first;

  @override
  Widget build(BuildContext context) => SectionLabel(text, padding: EdgeInsets.fromLTRB(0, first ? 3 : 18, 0, 6));
}

/// A name, maybe a line under it, and its control at the end.
class SetRow extends StatelessWidget {
  const SetRow(
    this.name, {
    super.key,
    this.note,
    this.noteIsCode = false,
    this.bad = false,
    this.value,
    this.children = const [],
  });

  final String name;
  final String? note;
  final bool noteIsCode;

  /// The note says that something went wrong.
  final bool bad;

  /// Grey words before the control: 'Installed'.
  final String? value;
  final List<Widget> children;

  @override
  Widget build(BuildContext context) => Container(
    constraints: const BoxConstraints(minHeight: 40),
    padding: const EdgeInsets.symmetric(vertical: 6),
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
              Text(name, style: Tx.body),
              if (note != null)
                Text(
                  note!,
                  style: noteIsCode ? mono(11.5, line: 16) : ui(12, line: 16, color: bad ? Ink.bad : Ink.muted),
                ),
            ],
          ),
        ),
        if (value != null) Text(value!, style: ui(12, color: Ink.muted)),
        ...children,
      ],
    ),
  );
}

/// A row that turns one setting on or off.
class SetSwitch extends StatelessWidget {
  const SetSwitch(this.name, this.setting, {super.key, this.note});

  final String name;
  final Setting<bool> setting;
  final String? note;

  @override
  Widget build(BuildContext context) => SetRow(
    name,
    note: note,
    children: [
      Switcher(
        name: name,
        on: context.select((SettingsCubit s) => s.get(setting)),
        onChanged: (on) => context.read<SettingsCubit>().set(setting, on),
      ),
    ],
  );
}

/// A size with − and +.
class SetSize extends StatelessWidget {
  const SetSize(this.name, this.setting, {super.key, this.low = 9, this.high = 24});

  final String name;
  final Setting<double> setting;
  final double low, high;

  @override
  Widget build(BuildContext context) {
    final settings = context.watch<SettingsCubit>(), v = settings.get(setting);
    return SetRow(
      name,
      children: [
        StepperBox(
          name: name,
          text: '${v.round()}',
          onLess: v <= low ? null : () => settings.set(setting, v - 1),
          onMore: v >= high ? null : () => settings.set(setting, v + 1),
        ),
      ],
    );
  }
}
