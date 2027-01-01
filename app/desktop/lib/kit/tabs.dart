// The strip of tabs over a pane and over the dock.

import 'package:flutter/widgets.dart';

import '../theme/theme.dart';
import 'controls.dart';
import 'icon.dart';
import 'tap.dart';

/// One tab. Dragging and dropping is added by who shows the strip.
class TabChip extends StatelessWidget {
  const TabChip({
    super.key,
    required this.text,
    required this.icon,
    required this.active,
    required this.onTap,
    this.focused = false,
    this.unsaved = false,
    this.onClose,
    this.onMenu,
    this.onDouble,
    this.ground,
    this.mark,
  });

  final String text;

  /// A FileIcon or a StateGlyph.
  final Widget icon;

  /// In front in its pane; [focused]: and its pane has the keyboard.
  final bool active, focused;
  final bool unsaved;
  final VoidCallback onTap;
  final VoidCallback? onClose;

  /// A right click.
  final void Function(Offset at)? onMenu;
  final VoidCallback? onDouble;

  /// What is under the tab in front: the colour of the pane.
  final Color? ground;

  /// Small, after the name: the exit code of a terminal.
  final Widget? mark;

  @override
  Widget build(BuildContext context) => Tap(
    onTap: onTap,
    onSecondary: onMenu,
    onDouble: onDouble,
    onMiddle: onClose,
    selected: active,
    label: unsaved ? '$text, not saved' : text,
    radius: 0,
    builder: (context, s) => Container(
      height: Sz.tabStrip,
      constraints: const BoxConstraints(maxWidth: 240),
      foregroundDecoration: active
          ? BoxDecoration(
              border: Border(top: BorderSide(color: focused ? context.accent.main : context.accent.halo, width: 2)),
            )
          : null,
      decoration: BoxDecoration(
        color: active ? (ground ?? PdColors.bg) : null,
        border: Border(
          right: BorderSide(color: Ink.line),
          bottom: BorderSide(color: active ? (ground ?? PdColors.bg) : Ink.line),
        ),
      ),
      child: Padding(
        padding: EdgeInsets.only(left: 12, right: active && onClose != null ? 8 : 11),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            icon,
            const SizedBox(width: 7),
            Flexible(
              child: ExcludeSemantics(
                child: Text(
                  text,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                  style: ui(
                    12.5,
                    w: active && focused ? FontWeight.w600 : FontWeight.w400,
                    color: active || s.hovered ? PdColors.text : Ink.muted,
                  ),
                ),
              ),
            ),
            if (mark case final m?) ...[const SizedBox(width: 6), m],
            if (unsaved) ...[const SizedBox(width: 7), const UnsavedDot()],
            if (active && onClose != null) ...[
              const SizedBox(width: 7),
              IconBtn(Ic.close, 'Close tab', onTap: onClose, size: 13, width: 18, height: 18, focusable: false),
            ],
          ],
        ),
      ),
    ),
  );
}

/// Under a row of tabs: its colour, and a line that the tab in front covers.
class StripGround extends StatelessWidget {
  const StripGround({super.key, required this.child});

  final Widget child;

  @override
  Widget build(BuildContext context) => SizedBox(
    height: Sz.tabStrip,
    child: Stack(
      fit: StackFit.expand,
      children: [
        const ColoredBox(color: PdColors.low),
        Align(
          alignment: Alignment.bottomCenter,
          child: Container(height: 1, color: Ink.line),
        ),
        child,
      ],
    ),
  );
}

/// Scrolls [child] into sight when it becomes the one in front.
class KeepInView extends StatefulWidget {
  const KeepInView({super.key, required this.when, required this.child});

  final bool when;
  final Widget child;

  @override
  State<KeepInView> createState() => _KeepInViewState();
}

class _KeepInViewState extends State<KeepInView> {
  @override
  void initState() {
    super.initState();
    if (widget.when) _show();
  }

  @override
  void didUpdateWidget(KeepInView old) {
    super.didUpdateWidget(old);
    if (widget.when && !old.when) _show();
  }

  void _show() => WidgetsBinding.instance.addPostFrameCallback((_) {
    if (!mounted) return;
    for (final edge in const [
      ScrollPositionAlignmentPolicy.keepVisibleAtEnd,
      ScrollPositionAlignmentPolicy.keepVisibleAtStart,
    ]) {
      Scrollable.ensureVisible(context, alignmentPolicy: edge);
    }
  });

  @override
  Widget build(BuildContext context) => widget.child;
}

class UnsavedDot extends StatelessWidget {
  const UnsavedDot({super.key, this.size = 7, this.color = PdColors.text});

  final double size;
  final Color color;

  @override
  Widget build(BuildContext context) => SizedBox.square(
    dimension: size,
    child: DecoratedBox(
      decoration: BoxDecoration(color: color, shape: BoxShape.circle),
    ),
  );
}

/// A button at the end of a strip: '+ Agent', split, more.
class StripBtn extends StatelessWidget {
  const StripBtn(this.icon, this.name, {super.key, required this.onTap, this.words, this.keys});

  final String icon, name;

  /// Shown after the icon; else only [name] on hover.
  final String? words;
  final String? keys;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) => Tap(
    onTap: onTap,
    label: name,
    tip: name,
    keys: keys,
    radius: 5,
    builder: (context, s) {
      final color = !s.enabled ? Ink.dim : (s.hovered ? PdColors.text : Ink.muted);
      return Container(
        height: Sz.tabStrip,
        padding: words == null ? const EdgeInsets.symmetric(horizontal: 7) : const EdgeInsets.only(left: 7, right: 9),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            PdIcon(icon, size: words == null ? 15 : 14, color: color),
            if (words != null) ...[
              const SizedBox(width: 5),
              ExcludeSemantics(
                child: Text(
                  words!,
                  style: ui(12, w: FontWeight.w500, color: color),
                ),
              ),
            ],
          ],
        ),
      );
    },
  );
}

/// Files | Search: the head of a column.
class ColumnTabs extends StatelessWidget {
  const ColumnTabs({super.key, required this.tabs, required this.index, required this.onPick});

  final List<String> tabs;
  final int index;
  final ValueChanged<int> onPick;

  @override
  Widget build(BuildContext context) => Container(
    height: Sz.tabStrip,
    padding: const EdgeInsets.symmetric(horizontal: 12),
    decoration: BoxDecoration(
      border: Border(bottom: BorderSide(color: Ink.line)),
    ),
    child: Row(
      spacing: 16,
      children: [
        for (final (i, t) in tabs.indexed)
          Tap(
            onTap: () => onPick(i),
            selected: i == index,
            radius: 3,
            builder: (context, s) => Container(
              height: Sz.tabStrip,
              alignment: Alignment.center,
              decoration: BoxDecoration(
                border: Border(
                  bottom: BorderSide(width: 2, color: i == index ? PdColors.text : const Color(0x00000000)),
                  top: const BorderSide(width: 2, color: Color(0x00000000)),
                ),
              ),
              child: Text(
                t,
                style: ui(
                  12.5,
                  w: i == index ? FontWeight.w600 : FontWeight.w500,
                  color: i == index || s.hovered ? PdColors.text : Ink.muted,
                ),
              ),
            ),
          ),
      ],
    ),
  );
}
