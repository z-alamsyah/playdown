// Dragging tabs: along a strip, to another pane, to an edge to split, and
// between the dock and the panes.

import 'package:flutter/widgets.dart';

import '../kit/kit.dart';
import '../state/panes.dart';
import '../state/window.dart';

@immutable
class TabDrag {
  const TabDrag(this.tab, {this.pane});

  final PaneTab tab;

  /// The pane it comes from; null: the dock.
  final int? pane;
}

/// Makes a tab draggable; the strip keeps working for clicks.
class TabDraggable extends StatelessWidget {
  const TabDraggable({super.key, required this.drag, required this.text, required this.icon, required this.child});

  final TabDrag drag;
  final String text;
  final Widget icon, child;

  @override
  Widget build(BuildContext context) => Draggable<TabDrag>(
    data: drag,
    dragAnchorStrategy: pointerDragAnchorStrategy,
    feedback: Transform.translate(
      offset: const Offset(-16, -15),
      child: Container(
        height: 30,
        padding: const EdgeInsets.symmetric(horizontal: 12),
        decoration: BoxDecoration(
          color: PdColors.highest,
          border: Border.all(color: PdColors.outline),
          borderRadius: BorderRadius.circular(6),
          boxShadow: popShadows,
        ),
        child: Row(
          mainAxisSize: MainAxisSize.min,
          spacing: 7,
          children: [
            icon,
            Text(text, style: Tx.row),
          ],
        ),
      ),
    ),
    child: child,
  );
}

/// A place in a strip where a tab can be put: before or after the tab under
/// the mouse, with a line that shows it.
class StripTarget extends StatefulWidget {
  const StripTarget({
    super.key,
    required this.index,
    required this.onDrop,
    required this.child,
    this.accepts,
    this.end = false,
  });

  final int index;
  final void Function(TabDrag drag, int index) onDrop;
  final bool Function(TabDrag drag)? accepts;

  /// The empty end of the strip: always at [index].
  final bool end;
  final Widget child;

  @override
  State<StripTarget> createState() => _StripTargetState();
}

class _StripTargetState extends State<StripTarget> {
  bool? _after;

  void _look(Offset at) {
    final box = context.findRenderObject()! as RenderBox;
    final after = !widget.end && box.globalToLocal(at).dx > box.size.width / 2;
    if (after != _after) setState(() => _after = after);
  }

  @override
  Widget build(BuildContext context) => DragTarget<TabDrag>(
    onWillAcceptWithDetails: (d) => widget.accepts?.call(d.data) ?? true,
    onMove: (d) => _look(d.offset),
    onLeave: (_) => setState(() => _after = null),
    onAcceptWithDetails: (d) {
      final at = widget.index + (_after ?? false ? 1 : 0);
      setState(() => _after = null);
      widget.onDrop(d.data, at);
    },
    builder: (context, over, _) => DecoratedBox(
      position: DecorationPosition.foreground,
      decoration: BoxDecoration(
        border: _after == null || over.isEmpty
            ? null
            : Border(
                left: _after! ? BorderSide.none : BorderSide(color: context.accent.main, width: 2),
                right: _after! ? BorderSide(color: context.accent.main, width: 2) : BorderSide.none,
              ),
      ),
      child: widget.child,
    ),
  );
}

/// [StripTarget] for the dock: only terminals.
class DockTabTarget extends StatelessWidget {
  const DockTabTarget({super.key, required this.index, required this.child, this.end = false});

  final int index;
  final bool end;
  final Widget child;

  @override
  Widget build(BuildContext context) => StripTarget(
    index: index,
    end: end,
    accepts: (d) => d.tab is TerminalTab,
    onDrop: (d, i) {
      final from = context.window.state.bench.dock.indexOf((d.tab as TerminalTab).id);
      context.window.dropOnDock(d.tab as TerminalTab, d.pane, d.pane == null && i > from ? i - 1 : i);
    },
    child: child,
  );
}

/// Over the content of a pane: its middle takes the tab, its edges split.
class PaneDropZone extends StatefulWidget {
  const PaneDropZone({super.key, required this.pane, required this.child});

  final int pane;
  final Widget child;

  @override
  State<PaneDropZone> createState() => _PaneDropZoneState();
}

class _PaneDropZoneState extends State<PaneDropZone> {
  DropSide? _side;

  static const _words = {
    DropSide.left: 'Split left',
    DropSide.right: 'Split right',
    DropSide.up: 'Split up',
    DropSide.down: 'Split down',
    DropSide.centre: 'Move here',
  };

  void _look(Offset at) {
    final box = context.findRenderObject()! as RenderBox, p = box.globalToLocal(at);
    final x = p.dx / box.size.width, y = p.dy / box.size.height;
    final near = {
      DropSide.left: x,
      DropSide.right: 1 - x,
      DropSide.up: y,
      DropSide.down: 1 - y,
    }.entries.reduce((a, b) => a.value <= b.value ? a : b);
    final side = near.value < .3 ? near.key : DropSide.centre;
    if (side != _side) setState(() => _side = side);
  }

  @override
  Widget build(BuildContext context) => DragTarget<TabDrag>(
    onMove: (d) => _look(d.offset),
    onLeave: (_) => setState(() => _side = null),
    onAcceptWithDetails: (d) {
      final side = _side ?? DropSide.centre;
      setState(() => _side = null);
      context.window.dropOnPane(d.data.tab, d.data.pane, widget.pane, side);
    },
    builder: (context, over, _) => Stack(
      fit: StackFit.expand,
      children: [
        widget.child,
        if (over.isNotEmpty && _side != null)
          IgnorePointer(
            child: Align(
              alignment: switch (_side!) {
                DropSide.left => Alignment.centerLeft,
                DropSide.right => Alignment.centerRight,
                DropSide.up => Alignment.topCenter,
                DropSide.down => Alignment.bottomCenter,
                DropSide.centre => Alignment.center,
              },
              child: FractionallySizedBox(
                widthFactor: _side == DropSide.left || _side == DropSide.right ? .5 : 1,
                heightFactor: _side == DropSide.up || _side == DropSide.down ? .5 : 1,
                child: Container(
                  margin: const EdgeInsets.all(1),
                  alignment: Alignment.center,
                  decoration: BoxDecoration(
                    color: context.accent.drop,
                    border: Border.all(color: context.accent.main, width: 2),
                    borderRadius: BorderRadius.circular(6),
                  ),
                  child: Text(_words[_side]!, style: ui(12.5, w: FontWeight.w600)),
                ),
              ),
            ),
          ),
      ],
    ),
  );
}
