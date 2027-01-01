// The thin bar of a limit, the ring of a load now and its small line over time.

import 'dart:math';

import 'package:flutter/widgets.dart';

import '../state/touch.dart';
import '../theme/theme.dart';

/// The colour of something that is full up to [value], 0 to 1: green while there
/// is room, yellow when it is nearly full, red when it is critical. For words:
/// [fullWords].
Color fullColor(double value) =>
    value >= .9 ? Ink.bad : (value >= .7 ? (Ink.isLight ? const Color(0xFFE5A50A) : Ink.warn) : PdColors.ok);

/// The same for words, which need a darker yellow on a light ground.
Color fullWords(double value) => Ink.isLight && value >= .7 && value < .9 ? const Color(0xFFA87200) : fullColor(value);

/// [value] 0 to 1; without a [color] in the one of how full it is.
class Bar extends StatelessWidget {
  const Bar(this.value, {super.key, this.color});

  final double value;
  final Color? color;

  @override
  Widget build(BuildContext context) => ClipRRect(
    borderRadius: BorderRadius.circular(2),
    child: Container(
      height: 4,
      color: PdColors.highest,
      alignment: Alignment.centerLeft,
      child: _Slide(
        value,
        (shown) => FractionallySizedBox(
          widthFactor: shown,
          heightFactor: 1,
          child: ColoredBox(color: color ?? fullColor(value)),
        ),
      ),
    ),
  );
}

/// Slides to a new [value], at the pace of the screen. While nobody is there it
/// jumps: a load is new every second or two, and would never let the window rest.
class _Slide extends StatelessWidget {
  const _Slide(this.value, this.builder);

  final double value;
  final Widget Function(double shown) builder;

  @override
  Widget build(BuildContext context) => ValueListenableBuilder(
    valueListenable: awake,
    builder: (context, here, _) => TweenAnimationBuilder(
      tween: Tween(end: value.clamp(0.0, 1.0)),
      duration: here && !MediaQuery.disableAnimationsOf(context) ? const Duration(milliseconds: 700) : Duration.zero,
      curve: Curves.easeInOutCubic,
      builder: (_, shown, _) => builder(shown),
    ),
  );
}

/// How full something is now, 0 to 1, with [words] in the middle; in the colour of
/// [full] when the ring is not a share of all there is.
class Ring extends StatelessWidget {
  const Ring(this.value, {super.key, required this.words, required this.name, this.full, this.size = 54});

  final double value, size;
  final double? full;
  final String words;

  /// 'CPU now', for screen readers.
  final String name;

  @override
  Widget build(BuildContext context) => Semantics(
    label: name,
    value: words,
    excludeSemantics: true,
    child: _Slide(
      value,
      (shown) => CustomPaint(
        painter: _RingPainter(shown, fullColor(full ?? value), PdColors.highest),
        child: SizedBox.square(
          dimension: size,
          child: Center(
            child: SizedBox(
              width: size - 16,
              child: FittedBox(
                fit: BoxFit.scaleDown,
                child: Text(words, style: ui(13, w: FontWeight.w600)),
              ),
            ),
          ),
        ),
      ),
    ),
  );
}

class _RingPainter extends CustomPainter {
  const _RingPainter(this.value, this.color, this.ground);

  final double value;
  final Color color, ground;

  @override
  void paint(Canvas canvas, Size size) {
    final pen = Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = 5
      ..strokeCap = StrokeCap.round;
    final box = (Offset.zero & size).deflate(2.5);
    canvas.drawArc(box, 0, 2 * pi, false, pen..color = ground);
    if (value > 0) canvas.drawArc(box, -pi / 2, 2 * pi * value, false, pen..color = color);
  }

  @override
  bool shouldRepaint(_RingPainter old) => old.value != value || old.color != color || old.ground != ground;
}

/// Points 0 to 1, oldest first.
class Sparkline extends StatelessWidget {
  const Sparkline(this.points, {super.key, this.height = 34, this.color, this.name});

  /// From 0 to 1; below 0 nothing was measured, and there is a gap.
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
    final line = Path(), area = Path();
    var last = -1.0;
    for (final (i, p) in points.indexed) {
      final x = size.width * i / (points.length - 1), y = size.height * (1 - p);
      if (p >= 0 && last < 0) {
        line.moveTo(x, y);
        area.moveTo(x, base);
      } else if (p < 0 && last >= 0) {
        area.lineTo(size.width * (i - 1) / (points.length - 1), base);
      }
      if (p >= 0) {
        line.lineTo(x, y);
        area.lineTo(x, y);
      }
      last = p;
    }
    if (last >= 0) area.lineTo(size.width, base);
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
