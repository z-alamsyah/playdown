// Buttons, segmented control, switch, stepper, kbd, section label.

import 'package:flutter/widgets.dart';

import '../theme/theme.dart';
import 'icon.dart';
import 'tap.dart';

enum BtnKind {
  /// Grey with a border.
  plain,

  /// Blue: the one thing to do here.
  primary,

  /// Only blue words.
  flat,

  /// Grey with red words: ends or deletes something.
  danger,
}

/// A button with words. [small]: 22 high, in rows and dialogs; else 26.
class Btn extends StatelessWidget {
  const Btn(
    this.text, {
    super.key,
    required this.onTap,
    this.kind = BtnKind.plain,
    this.small = false,
    this.icon,
    this.keys,
    this.tip,
    this.autofocus = false,
    this.wide = false,
  });

  final String text;
  final VoidCallback? onTap;
  final BtnKind kind;
  final bool small;
  final String? icon;

  /// A shortcut written after the words.
  final String? keys;
  final String? tip;
  final bool autofocus;

  /// As wide as it can be.
  final bool wide;

  @override
  Widget build(BuildContext context) => Tap(
    onTap: onTap,
    tip: tip,
    autofocus: autofocus,
    radius: small ? 5 : 6,
    builder: (context, s) {
      final color = !s.enabled
          ? Ink.dim
          : switch (kind) {
              BtnKind.plain => PdColors.text,
              BtnKind.primary => context.accent.onMain,
              BtnKind.flat => context.accent.main,
              BtnKind.danger => Ink.bad,
            };
      final solid = kind == BtnKind.primary && s.enabled;
      final style = ui(
        small ? 12 : 12.5,
        w: kind == BtnKind.primary ? FontWeight.w600 : FontWeight.w500,
        color: color,
        line: 16,
      );
      return Container(
        height: small ? Sz.btnSm : Sz.btn,
        padding: EdgeInsets.symmetric(horizontal: kind == BtnKind.flat ? 6 : (small ? 10 : 12)),
        foregroundDecoration: s.hovered
            ? BoxDecoration(color: Ink.hover, borderRadius: BorderRadius.circular(small ? 5 : 6))
            : null,
        decoration: kind == BtnKind.flat
            ? null
            : BoxDecoration(
                color: solid ? context.accent.main : PdColors.highest,
                border: Border.all(color: solid ? context.accent.main : PdColors.border),
                borderRadius: BorderRadius.circular(small ? 5 : 6),
              ),
        child: Row(
          mainAxisSize: wide ? MainAxisSize.max : MainAxisSize.min,
          mainAxisAlignment: MainAxisAlignment.center,
          children: [
            if (icon != null) ...[PdIcon(icon!, size: 14, color: color), const SizedBox(width: 6)],
            Flexible(
              child: Text(text, style: style, maxLines: 1, overflow: TextOverflow.ellipsis),
            ),
            if (keys != null) ...[
              const SizedBox(width: 8),
              Text(
                keys!,
                style: style.copyWith(color: solid ? color : Ink.muted, fontWeight: FontWeight.w400),
              ),
            ],
          ],
        ),
      );
    },
  );
}

/// A square button with an icon. [name] is said by screen readers and shown on
/// hover, so it is not optional.
class IconBtn extends StatelessWidget {
  const IconBtn(
    this.icon,
    this.name, {
    super.key,
    required this.onTap,
    this.on = false,
    this.keys,
    this.size = 16,
    this.width = 26,
    this.height = 24,
    this.flip = false,
    this.color,
    this.focusable = true,
  });

  final String icon, name;
  final VoidCallback? onTap;

  /// Switched on: blue on a blue ground.
  final bool on;
  final String? keys;

  /// Of the icon.
  final double size;
  final double width, height;
  final bool flip;
  final Color? color;
  final bool focusable;

  @override
  Widget build(BuildContext context) => Tap(
    onTap: onTap,
    label: name,
    tip: name,
    keys: keys,
    selected: on ? true : null,
    radius: 5,
    focusable: focusable,
    builder: (context, s) => Container(
      width: width,
      height: height,
      alignment: Alignment.center,
      decoration: BoxDecoration(
        color: on ? context.accent.soft : (s.hovered ? Ink.hover : null),
        borderRadius: BorderRadius.circular(5),
      ),
      child: PdIcon(
        icon,
        size: size,
        flip: flip,
        color: !s.enabled ? Ink.dim : (on ? context.accent.onSoft : color ?? (s.hovered ? PdColors.text : Ink.muted)),
      ),
    ),
  );
}

/// A button of the tool row over a chat or a file: 'Find', 'Outline'.
class ToolBtn extends StatelessWidget {
  const ToolBtn(this.text, this.icon, {super.key, required this.onTap, this.on = false, this.keys, this.bare = false});

  final String text;
  final String icon;
  final VoidCallback? onTap;
  final bool on;
  final String? keys;

  /// Only the icon, where the row is narrow.
  final bool bare;

  @override
  Widget build(BuildContext context) => Tap(
    onTap: onTap,
    selected: on,
    label: bare ? text : null,
    tip: bare || keys != null ? text : null,
    keys: keys,
    radius: 5,
    builder: (context, s) {
      final color = !s.enabled ? Ink.dim : (on ? context.accent.onSoft : (s.hovered ? PdColors.text : Ink.muted));
      return Container(
        height: 24,
        padding: const EdgeInsets.symmetric(horizontal: 8),
        decoration: BoxDecoration(
          color: on ? context.accent.soft : (s.hovered ? Ink.hover : null),
          borderRadius: BorderRadius.circular(5),
        ),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            PdIcon(icon, size: 14, color: color),
            if (!bare) ...[
              const SizedBox(width: 5),
              Text(
                text,
                style: ui(12, w: FontWeight.w500, color: color),
              ),
            ],
          ],
        ),
      );
    },
  );
}

/// One choice out of a few: `Seg(items: [SegItem('Chat'), …], index: 0, …)`.
class Seg extends StatelessWidget {
  const Seg({super.key, required this.items, required this.index, required this.onPick, this.small = false, this.name});

  final List<SegItem> items;
  final int index;
  final ValueChanged<int> onPick;

  /// 20 high inside instead of 22.
  final bool small;

  /// What is chosen here, for screen readers.
  final String? name;

  @override
  Widget build(BuildContext context) => Semantics(
    container: true,
    label: name,
    child: Container(
      padding: const EdgeInsets.all(2),
      decoration: BoxDecoration(
        color: Ink.pit,
        border: Border.all(color: Ink.line),
        borderRadius: BorderRadius.circular(7),
      ),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        spacing: 1,
        children: [
          for (final (i, it) in items.indexed)
            Tap(
              onTap: () => onPick(i),
              selected: i == index,
              radius: 5,
              tip: it.tip,
              builder: (context, s) {
                final on = i == index;
                return Container(
                  height: small ? 20 : 22,
                  padding: EdgeInsets.symmetric(horizontal: small ? 8 : 12),
                  decoration: on
                      ? BoxDecoration(
                          color: Color.lerp(PdColors.highest, context.accent.main, Ink.isLight ? .16 : .28),
                          borderRadius: BorderRadius.circular(5),
                          border: Border.all(color: Ink.segRing),
                          boxShadow: [BoxShadow(color: Ink.segShadow, offset: const Offset(0, 1), blurRadius: 2)],
                        )
                      : BoxDecoration(
                          borderRadius: BorderRadius.circular(5),
                          border: Border.all(color: const Color(0x00000000)),
                        ),
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    spacing: 6,
                    children: [
                      Text(
                        it.text,
                        style: ui(
                          small ? 12 : 12.5,
                          w: FontWeight.w500,
                          line: 16,
                          color: on || s.hovered ? PdColors.text : Ink.muted,
                        ),
                      ),
                      ?it.after,
                    ],
                  ),
                );
              },
            ),
        ],
      ),
    ),
  );
}

class SegItem {
  const SegItem(this.text, {this.after, this.tip});

  final String text;

  /// A count or mark after the words.
  final Widget? after;
  final String? tip;
}

/// The Mac's switch, 34 x 20.
class Switcher extends StatelessWidget {
  const Switcher({super.key, required this.on, required this.onChanged, required this.name});

  final bool on;
  final ValueChanged<bool>? onChanged;

  /// What it switches, for screen readers.
  final String name;

  @override
  Widget build(BuildContext context) => MergeSemantics(
    child: Semantics(
      toggled: on,
      child: Tap(
        onTap: onChanged == null ? null : () => onChanged!(!on),
        label: name,
        radius: 10,
        builder: (context, s) => AnimatedContainer(
          duration: const Duration(milliseconds: 180),
          curve: Curves.easeInOut,
          width: 34,
          height: 20,
          padding: const EdgeInsets.all(2),
          alignment: on ? Alignment.centerRight : Alignment.centerLeft,
          decoration: BoxDecoration(
            color: (on ? context.accent.main : PdColors.outline).withValues(alpha: s.enabled ? 1 : .5),
            borderRadius: BorderRadius.circular(10),
          ),
          child: const SizedBox.square(
            dimension: 16,
            child: DecoratedBox(
              decoration: BoxDecoration(color: Color(0xFFFFFFFF), shape: BoxShape.circle),
            ),
          ),
        ),
      ),
    ),
  );
}

/// − 12 px +
class StepperBox extends StatelessWidget {
  const StepperBox({super.key, required this.text, required this.name, required this.onLess, required this.onMore});

  final String text, name;
  final VoidCallback? onLess, onMore;

  @override
  Widget build(BuildContext context) => Container(
    decoration: BoxDecoration(
      color: PdColors.highest,
      border: Border.all(color: PdColors.border),
      borderRadius: BorderRadius.circular(6),
    ),
    child: Row(
      mainAxisSize: MainAxisSize.min,
      children: [
        IconBtn(Ic.minus, '$name: less', onTap: onLess, size: 14),
        Container(
          constraints: const BoxConstraints(minWidth: 52),
          alignment: Alignment.center,
          child: Text(text, style: Tx.row),
        ),
        IconBtn(Ic.plus, '$name: more', onTap: onMore, size: 14),
      ],
    ),
  );
}

/// A key as on the keyboard: ⌘K.
class Kbd extends StatelessWidget {
  const Kbd(this.keys, {super.key});

  final String keys;

  @override
  Widget build(BuildContext context) => Container(
    padding: const EdgeInsets.symmetric(horizontal: 5),
    decoration: BoxDecoration(
      border: Border.all(color: PdColors.border),
      borderRadius: BorderRadius.circular(4),
    ),
    child: Text(keys, style: ui(11, line: 16, color: Ink.muted)),
  );
}

/// NEEDS YOU 2
class SectionLabel extends StatelessWidget {
  const SectionLabel(this.text, {super.key, this.count, this.padding = const EdgeInsets.fromLTRB(1, 11, 0, 5)});

  final String text;
  final int? count;
  final EdgeInsets padding;

  @override
  Widget build(BuildContext context) => Padding(
    padding: padding,
    child: Semantics(
      header: true,
      child: Text.rich(
        TextSpan(
          text: text.toUpperCase(),
          children: [
            if (count != null) ...[
              // Spaces that never break: a gap widget here put the number on a line of its own.
              TextSpan(
                text: '\u00a0\u00a0$count',
                style: const TextStyle(fontWeight: FontWeight.w500, letterSpacing: 0),
              ),
            ],
          ],
        ),
        style: Tx.caps,
      ),
    ),
  );
}

/// The title of a block in the right column, with a link or a note at its end.
class BlockTitle extends StatelessWidget {
  const BlockTitle(this.text, {super.key, this.link, this.onLink, this.note});

  final String text;

  /// 'All 8'
  final String? link;
  final VoidCallback? onLink;

  /// 'Max plan'
  final String? note;

  @override
  Widget build(BuildContext context) => SizedBox(
    height: 22,
    child: Row(
      children: [
        Expanded(
          child: Text(text, style: Tx.strong, maxLines: 1, overflow: TextOverflow.ellipsis),
        ),
        if (note != null) Text(note!, style: ui(12, color: Ink.muted)),
        if (link != null)
          Tap(
            onTap: onLink,
            radius: 4,
            cursor: SystemMouseCursors.click,
            builder: (_, s) => Text(
              link!,
              style: ui(
                12,
                w: FontWeight.w500,
                color: context.accent.main,
              ).copyWith(decoration: s.hovered ? TextDecoration.underline : null),
            ),
          ),
      ],
    ),
  );
}

/// A small word in a frame: 'Master', 'Coming soon'.
class Tag extends StatelessWidget {
  const Tag(this.text, {super.key});

  const Tag.soon({super.key}) : text = 'Coming soon';

  final String text;

  @override
  Widget build(BuildContext context) => Container(
    padding: const EdgeInsets.symmetric(horizontal: 5),
    decoration: BoxDecoration(
      border: Border.all(color: PdColors.outline),
      borderRadius: BorderRadius.circular(4),
    ),
    child: Text(text, style: ui(10.5, line: 15, color: Ink.muted)),
  );
}

/// A box to tick, with its words.
class CheckLine extends StatelessWidget {
  const CheckLine(this.text, this.on, this.onTap, {super.key, this.note = ''});

  final String text, note;
  final bool on;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) => Semantics(
    checked: on,
    child: Tap(
      onTap: onTap,
      radius: 4,
      builder: (_, s) => SizedBox(
        height: 26,
        child: Row(
          mainAxisSize: MainAxisSize.min,
          spacing: 6,
          children: [
            PdIcon(on ? Ic.checkbox : Ic.checkoff, size: 16, color: on ? context.accent.main : Ink.muted),
            Text(text, style: s.enabled ? Tx.row : Tx.rowMuted),
            if (note.isNotEmpty) Text(note, style: ui(12, color: Ink.muted)),
          ],
        ),
      ),
    ),
  );
}
