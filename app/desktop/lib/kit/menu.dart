// Menus: a right click, or under a button. Arrows, Enter and Escape work.
//
//   showMenuAt(context, at, [
//     MenuItem('Open', onTap: …),
//     MenuItem.command(context, 'tab.close'),   words, keys and state from it
//     const MenuLine(),
//     MenuItem('End session', danger: true, onTap: …),
//   ]);

import 'dart:math';

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../state/commands.dart';
import '../state/window.dart';
import '../theme/theme.dart';
import 'appear.dart';
import 'icon.dart';

sealed class MenuEntry {
  const MenuEntry();
}

class MenuItem extends MenuEntry {
  const MenuItem(
    this.text, {
    this.onTap,
    this.keys = '',
    this.note = '',
    this.checked = false,
    this.danger = false,
    this.icon,
    this.leading,
    this.children = const [],
  });

  /// A command as a menu row, running in this window.
  factory MenuItem.command(BuildContext context, String id, {String? text, bool danger = false}) {
    final all = context.read<Commands>(), c = all.find(id), at = CommandContext(context.deps, context.windowId);
    if (c == null) return MenuItem(text ?? id);
    return MenuItem(
      text ?? c.title,
      keys: keysLabel(context.read<ShortcutsCubit>().of(c)),
      checked: c.checked?.call(at) ?? false,
      danger: danger,
      onTap: all.isOn(c, at) ? () => all.run(id, at) : null,
    );
  }

  final String text;

  /// Null, and no [children]: grey, cannot be picked.
  final VoidCallback? onTap;

  /// '⌘W'
  final String keys;

  /// Grey words at the end: 'connected'.
  final String note;
  final bool checked, danger;
  final String? icon;
  final Widget? leading;

  /// A menu beside it.
  final List<MenuEntry> children;

  bool get isOn => onTap != null || children.isNotEmpty;
}

/// Grey words over a group: 'Closing the lid still sleeps'.
class MenuHead extends MenuEntry {
  const MenuHead(this.text);

  final String text;
}

class MenuLine extends MenuEntry {
  const MenuLine();
}

/// At a place on the screen (a right click).
Future<void> showMenuAt(BuildContext context, Offset at, List<MenuEntry> items, {double? width}) =>
    _show(context, at & Size.zero, items, width: width);

/// Under the widget of [context]; [end]: along its right edge; [up]: above it
/// (the status bar).
Future<void> showMenuUnder(
  BuildContext context,
  List<MenuEntry> items, {
  double? width,
  bool end = false,
  bool up = false,
}) {
  final box = context.findRenderObject()! as RenderBox;
  return _show(
    context,
    MatrixUtils.transformRect(box.getTransformTo(null), Offset.zero & box.size),
    items,
    width: width,
    end: end,
    up: up,
  );
}

Future<void> _show(
  BuildContext context,
  Rect at,
  List<MenuEntry> items, {
  double? width,
  bool end = false,
  bool up = false,
}) {
  final nav = Navigator.of(context), box = nav.overlay!.context.findRenderObject()! as RenderBox;
  final from = Rect.fromPoints(box.globalToLocal(at.topLeft), box.globalToLocal(at.bottomRight));
  return nav.push(_MenuRoute(from, items, width, end, up));
}

class _MenuRoute extends PopupRoute<void> {
  _MenuRoute(this.from, this.items, this.width, this.end, this.up);

  final Rect from;
  final List<MenuEntry> items;
  final double? width;
  final bool end, up;

  @override
  Color? get barrierColor => null;
  @override
  bool get barrierDismissible => true;
  @override
  String? get barrierLabel => 'Close menu';
  @override
  Duration get transitionDuration => Duration.zero;

  @override
  Widget buildPage(BuildContext context, Animation<double> animation, Animation<double> secondary) => Appear(
    around: up ? from.bottomLeft : from.topLeft,
    child: _MenuPanels(this, onClose: () => navigator?.removeRoute(this)),
  );
}

class _MenuPanels extends StatefulWidget {
  const _MenuPanels(this.route, {required this.onClose});

  final _MenuRoute route;
  final VoidCallback onClose;

  @override
  State<_MenuPanels> createState() => _MenuPanelsState();
}

class _MenuPanelsState extends State<_MenuPanels> {
  int _at = -1, _childAt = -1;
  final _rowKeys = <int, GlobalKey>{};

  List<MenuEntry> get _items => widget.route.items;
  List<MenuEntry> get _children => _at < 0 ? const [] : (_items[_at] as MenuItem).children;

  void _pick(MenuItem it) {
    if (it.onTap == null) return;
    widget.onClose();
    it.onTap!();
  }

  int _step(List<MenuEntry> of, int at, int by) {
    for (var n = 0, i = at; n < of.length; n++) {
      i = i < 0 ? (by > 0 ? 0 : of.length - 1) : (i + by) % of.length;
      if (of[i] case MenuItem(isOn: true)) return i;
    }
    return at;
  }

  KeyEventResult _key(FocusNode _, KeyEvent e) {
    if (e is KeyUpEvent) return KeyEventResult.ignored;
    final inChild = _childAt >= 0;
    switch (e.logicalKey) {
      case LogicalKeyboardKey.arrowDown || LogicalKeyboardKey.arrowUp:
        final by = e.logicalKey == LogicalKeyboardKey.arrowDown ? 1 : -1;
        setState(() => inChild ? _childAt = _step(_children, _childAt, by) : _at = _step(_items, _at, by));
      case LogicalKeyboardKey.arrowRight:
        if (_children.isNotEmpty) setState(() => _childAt = _step(_children, -1, 1));
      case LogicalKeyboardKey.arrowLeft:
        setState(() => _childAt = -1);
      case LogicalKeyboardKey.enter || LogicalKeyboardKey.space:
        if (inChild) {
          _pick(_children[_childAt] as MenuItem);
        } else if (_at >= 0) {
          _children.isEmpty ? _pick(_items[_at] as MenuItem) : setState(() => _childAt = _step(_children, -1, 1));
        }
      case LogicalKeyboardKey.escape:
        widget.onClose();
    }
    return KeyEventResult.handled;
  }

  @override
  Widget build(BuildContext context) {
    final r = widget.route;
    Rect? beside;
    if (_children.isNotEmpty) {
      final row = _rowKeys[_at]?.currentContext?.findRenderObject() as RenderBox?;
      final all = context.findRenderObject() as RenderBox?;
      if (row != null && all != null) beside = row.localToGlobal(Offset.zero, ancestor: all) & row.size;
    }
    return Focus(
      autofocus: true,
      onKeyEvent: _key,
      child: Stack(
        children: [
          Positioned.fill(
            child: CustomSingleChildLayout(
              delegate: _MenuPlace(r.from, end: r.end, up: r.up),
              child: MenuPanel(
                items: _items,
                width: r.width,
                current: _at,
                keyOf: (i) => _rowKeys[i] ??= GlobalKey(),
                onHover: (i) => setState(() {
                  _at = i;
                  _childAt = -1;
                }),
                onPick: _pick,
              ),
            ),
          ),
          if (beside != null)
            Positioned.fill(
              child: CustomSingleChildLayout(
                delegate: _MenuPlace(beside, side: true),
                child: MenuPanel(
                  items: _children,
                  current: _childAt,
                  onHover: (i) => setState(() => _childAt = i),
                  onPick: _pick,
                ),
              ),
            ),
        ],
      ),
    );
  }
}

/// Where there is room, inside the window.
class _MenuPlace extends SingleChildLayoutDelegate {
  const _MenuPlace(this.from, {this.end = false, this.up = false, this.side = false});

  final Rect from;
  final bool end, up, side;

  @override
  BoxConstraints getConstraintsForChild(BoxConstraints c) =>
      BoxConstraints.loose(Size(c.maxWidth - 8, c.maxHeight - 8));

  @override
  Offset getPositionForChild(Size all, Size it) {
    if (side) {
      final x = from.right + it.width < all.width ? from.right - 1 : from.left - it.width + 1;
      return Offset(x, min(from.top - 5, all.height - it.height - 4));
    }
    final gap = from.isEmpty ? 0.0 : 4.0;
    var x = end ? from.right - it.width : from.left;
    var y = up ? from.top - gap - it.height : from.bottom + gap;
    if (!up && y + it.height > all.height - 4) {
      y = from.isEmpty ? all.height - it.height - 4 : from.top - gap - it.height;
    }
    x = min(x, all.width - it.width - 4);
    return Offset(max(4, x), max(4, y));
  }

  @override
  bool shouldRelayout(_MenuPlace old) => old.from != from;
}

/// Only the look, for menus and lists that place themselves.
class MenuPanel extends StatelessWidget {
  const MenuPanel({
    super.key,
    required this.items,
    this.width,
    this.current = -1,
    this.onHover,
    this.onPick,
    this.keyOf,
  });

  final List<MenuEntry> items;
  final double? width;

  /// The row picked with the arrows or under the mouse.
  final int current;
  final ValueChanged<int>? onHover;
  final ValueChanged<MenuItem>? onPick;
  final Key Function(int index)? keyOf;

  @override
  Widget build(BuildContext context) {
    final checks = items.any((i) => i is MenuItem && i.checked);
    final rows = Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [for (final (i, it) in items.indexed) _row(context, i, it, checks)],
    );
    return Container(
      padding: const EdgeInsets.all(5),
      constraints: const BoxConstraints(minWidth: 160),
      width: width,
      decoration: BoxDecoration(
        color: PdColors.high,
        border: Border.all(color: PdColors.outline),
        borderRadius: BorderRadius.circular(8),
        boxShadow: popShadows,
      ),
      child: SingleChildScrollView(child: width == null ? IntrinsicWidth(child: rows) : rows),
    );
  }

  Widget _row(BuildContext context, int i, MenuEntry it, bool checks) {
    if (it is MenuLine) {
      return Container(height: 1, margin: const EdgeInsets.symmetric(vertical: 4), color: Ink.line);
    }
    if (it is MenuHead) {
      return Padding(
        padding: const EdgeInsets.fromLTRB(9, 4, 9, 4),
        child: Text(it.text, style: Tx.tiny),
      );
    }
    it as MenuItem;
    final on = i == current && it.isOn;
    final color = !it.isOn ? Ink.dim : (on ? context.accent.onMain : (it.danger ? Ink.bad : PdColors.text));
    final soft = on ? context.accent.onMain : Ink.muted;
    return MouseRegion(
      key: keyOf?.call(i),
      onEnter: (_) => onHover?.call(i),
      child: Semantics(
        button: true,
        enabled: it.isOn,
        checked: checks ? it.checked : null,
        child: GestureDetector(
          behavior: HitTestBehavior.opaque,
          onTap: it.onTap == null ? null : () => onPick?.call(it),
          child: Container(
            height: Sz.menuRow,
            padding: const EdgeInsets.symmetric(horizontal: 9),
            decoration: on ? BoxDecoration(color: context.accent.main, borderRadius: BorderRadius.circular(5)) : null,
            child: Row(
              children: [
                if (checks)
                  SizedBox(
                    width: 20,
                    child: it.checked
                        ? Align(
                            alignment: Alignment.centerLeft,
                            child: PdIcon(Ic.check, size: 12, color: on ? context.accent.onMain : context.accent.main),
                          )
                        : null,
                  ),
                if (it.icon != null) ...[PdIcon(it.icon!, size: 14, color: soft), const SizedBox(width: 9)],
                if (it.leading != null) ...[it.leading!, const SizedBox(width: 8)],
                Expanded(
                  child: Text(
                    it.text,
                    style: Tx.row.copyWith(color: color),
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                  ),
                ),
                if (it.keys.isNotEmpty || it.note.isNotEmpty) ...[
                  const SizedBox(width: 24),
                  Text(it.keys.isNotEmpty ? it.keys : it.note, style: ui(11, line: 16, color: soft)),
                ],
                if (it.children.isNotEmpty) ...[const SizedBox(width: 16), PdIcon(Ic.right, size: 12, color: soft)],
              ],
            ),
          ),
        ),
      ),
    );
  }
}

/// Under everything that floats.
List<BoxShadow> get popShadows => [
  BoxShadow(color: Ink.popShadow, offset: const Offset(0, 18), blurRadius: 44),
  if (!Ink.isLight) const BoxShadow(color: Color(0x80000000), offset: Offset(0, 2), blurRadius: 6),
];
