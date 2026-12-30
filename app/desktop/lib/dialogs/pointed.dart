// A popover above or at the right of what opened it. (The kit's Popover opens
// downwards; with no arrow when it has to go up.)

import 'dart:math';

import 'package:flutter/widgets.dart';

import '../kit/kit.dart';
import '../state/window.dart';

enum PointSide { below, above, right }

class PointedBox extends StatelessWidget {
  const PointedBox({super.key, required this.side, required this.width, required this.child, this.title});

  final PointSide side;
  final double width;
  final String? title;
  final Widget child;

  @override
  Widget build(BuildContext context) {
    final at = context.win((w) => w.popup?.anchor);
    // Opened by a shortcut while its button is not on screen.
    if (at == null) {
      return DialogFrame(title: title ?? '', width: width + 32, child: child);
    }
    if (side == PointSide.below) return Popover(width: width, title: title, child: child);
    return Appear(
      around: at.center,
      child: CustomMultiChildLayout(
        delegate: _Place(at, side),
        children: [
          LayoutId(
            id: 0,
            child: Semantics(
              container: true,
              label: title,
              child: Container(
                width: width,
                padding: const EdgeInsets.all(14),
                decoration: BoxDecoration(
                  color: PdColors.high,
                  border: Border.all(color: PdColors.outline),
                  borderRadius: BorderRadius.circular(10),
                  boxShadow: popShadows,
                ),
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    if (title != null) ...[Text(title!, style: Tx.title), const SizedBox(height: 10)],
                    Flexible(child: SingleChildScrollView(child: child)),
                  ],
                ),
              ),
            ),
          ),
          LayoutId(
            id: 1,
            child: CustomPaint(
              size: side == PointSide.above ? const Size(17, 9) : const Size(9, 17),
              painter: _Arrow(side, Ink.theme),
            ),
          ),
        ],
      ),
    );
  }
}

class _Place extends MultiChildLayoutDelegate {
  _Place(this.at, this.side);

  final Rect at;
  final PointSide side;

  @override
  void performLayout(Size all) {
    final above = side == PointSide.above;
    final box = layoutChild(
      0,
      BoxConstraints.loose(Size(all.width - 16, above ? max(120, at.top - 18) : all.height - 16)),
    );
    final arrow = layoutChild(1, const BoxConstraints());
    if (above) {
      final x = at.left.clamp(8.0, max(8.0, all.width - box.width - 8)).toDouble();
      final y = at.top - 10 - box.height;
      positionChild(0, Offset(x, y));
      // Under the middle of what opened it, wherever the window's edge put the box.
      final to = (at.center.dx - arrow.width / 2).clamp(x + 12, max(x + 12, x + box.width - arrow.width - 12));
      positionChild(1, Offset(to.toDouble(), y + box.height - 1));
    } else {
      final x = min(at.right + 25, all.width - box.width - 8);
      final y = (at.center.dy - box.height / 2).clamp(8.0, max(8.0, all.height - box.height - 34)).toDouble();
      positionChild(0, Offset(x, y));
      positionChild(1, Offset(x - arrow.width + 1, at.center.dy - arrow.height / 2));
    }
  }

  @override
  bool shouldRelayout(_Place old) => old.at != at || old.side != side;
}

class _Arrow extends CustomPainter {
  const _Arrow(this.side, this.theme);

  final PointSide side;
  final Object theme;

  @override
  void paint(Canvas canvas, Size size) {
    final (a, tip, b) = side == PointSide.above
        ? (Offset.zero, Offset(size.width / 2, size.height - .7), Offset(size.width, 0))
        : (Offset(size.width, 0), Offset(.7, size.height / 2), Offset(size.width, size.height));
    final p = Path()
      ..moveTo(a.dx, a.dy)
      ..lineTo(tip.dx, tip.dy)
      ..lineTo(b.dx, b.dy);
    canvas
      ..drawPath(p, Paint()..color = PdColors.high)
      ..drawPath(
        p,
        Paint()
          ..color = PdColors.outline
          ..style = PaintingStyle.stroke,
      );
  }

  @override
  bool shouldRepaint(_Arrow old) => old.theme != theme || old.side != side;
}
