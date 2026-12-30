// The thin bar of a limit and the small line of a load.

import 'package:flutter/widgets.dart';

import '../theme/theme.dart';

/// [value] 0 to 1; [low]: little is left, in the warning colour.
class Bar extends StatelessWidget {
  const Bar(this.value, {super.key, this.low = false, this.color});

  final double value;
  final bool low;
  final Color? color;

  @override
  Widget build(BuildContext context) => ClipRRect(
    borderRadius: BorderRadius.circular(2),
    child: Container(
      height: 4,
      color: PdColors.highest,
      alignment: Alignment.centerLeft,
      child: FractionallySizedBox(
        widthFactor: value.clamp(0, 1),
        heightFactor: 1,
        child: ColoredBox(color: color ?? (low ? Ink.warn : PdColors.primary)),
      ),
    ),
  );
}

/// Points 0 to 1, oldest first.
class Sparkline extends StatelessWidget {
  const Sparkline(this.points, {super.key, this.height = 34, this.color, this.name});

  final List<double> points;
  final double height;
  final Color? color;

  /// 'CPU in the last hour', for screen readers.
  final String? name;

  @override
  Widget build(BuildContext context) => Semantics(
    label: name,
    child: SizedBox(
      height: height,
      width: double.infinity,
      child: CustomPaint(painter: _SparkPainter(points, color ?? PdColors.primary, PdColors.outline)),
    ),
  );
}

class _SparkPainter extends CustomPainter {
  const _SparkPainter(this.points, this.color, this.axis);

  final List<double> points;
  final Color color, axis;

  @override
  void paint(Canvas canvas, Size size) {
    final base = size.height - .5;
    final dash = Paint()..color = axis;
    for (var x = 0.0; x < size.width; x += 4) {
      canvas.drawLine(Offset(x, base), Offset((x + 2).clamp(0, size.width), base), dash);
    }
    if (points.length < 2) return;
    final line = Path();
    for (final (i, p) in points.indexed) {
      final at = Offset(size.width * i / (points.length - 1), size.height * (1 - p));
      i == 0 ? line.moveTo(at.dx, at.dy) : line.lineTo(at.dx, at.dy);
    }
    final area = Path.from(line)
      ..lineTo(size.width, base)
      ..lineTo(0, base)
      ..close();
    canvas
      ..drawPath(area, Paint()..color = color.withValues(alpha: .13))
      ..drawPath(
        line,
        Paint()
          ..color = color
          ..style = PaintingStyle.stroke
          ..strokeWidth = 1.4
          ..strokeJoin = StrokeJoin.round,
      );
  }

  @override
  bool shouldRepaint(_SparkPainter old) => old.points != points || old.color != color || old.axis != axis;
}
