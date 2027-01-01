// The line between two areas, which one can drag. It takes 1 pixel of room
// and 9 to grab.

import 'package:flutter/widgets.dart';

import '../theme/theme.dart';

class DragLine extends StatefulWidget {
  const DragLine({super.key, required this.axis, required this.onDrag, this.onReset, this.name = 'Resize'});

  /// The way it moves: horizontal for a line between left and right.
  final Axis axis;

  /// By how many pixels since the last call.
  final ValueChanged<double> onDrag;

  /// A double click: back to the size it had at first.
  final VoidCallback? onReset;
  final String name;

  @override
  State<DragLine> createState() => _DragLineState();
}

class _DragLineState extends State<DragLine> {
  bool _hover = false, _drag = false;

  @override
  Widget build(BuildContext context) {
    final across = widget.axis == Axis.horizontal;
    void ended([Object? _]) => setState(() => _drag = false);
    final grip = Semantics(
      label: widget.name,
      child: MouseRegion(
        cursor: across ? SystemMouseCursors.resizeColumn : SystemMouseCursors.resizeRow,
        onEnter: (_) => setState(() => _hover = true),
        onExit: (_) => setState(() => _hover = false),
        child: GestureDetector(
          behavior: HitTestBehavior.opaque,
          onDoubleTap: widget.onReset,
          onHorizontalDragStart: across ? (_) => setState(() => _drag = true) : null,
          onHorizontalDragUpdate: across ? (d) => widget.onDrag(d.delta.dx) : null,
          onHorizontalDragEnd: across ? ended : null,
          onHorizontalDragCancel: across ? ended : null,
          onVerticalDragStart: across ? null : (_) => setState(() => _drag = true),
          onVerticalDragUpdate: across ? null : (d) => widget.onDrag(d.delta.dy),
          onVerticalDragEnd: across ? null : ended,
          onVerticalDragCancel: across ? null : ended,
          child: Center(
            child: Container(
              width: across ? (_drag || _hover ? 2 : 1) : null,
              height: across ? null : (_drag || _hover ? 2 : 1),
              color: _drag || _hover ? context.accent.main : Ink.line,
            ),
          ),
        ),
      ),
    );
    return SizedBox(width: across ? 9 : null, height: across ? null : 9, child: grip);
  }
}
