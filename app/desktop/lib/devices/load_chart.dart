// CPU and memory over time on a computer's page.

import 'dart:math';

import 'package:flutter/widgets.dart';

import '../kit/kit.dart';

class LoadChart extends StatelessWidget {
  const LoadChart({
    super.key,
    required this.name,
    required this.value,
    this.unit = '',
    required this.points,
    required this.ticks,
    required this.color,
    required this.words,
  });

  /// 'CPU', '34%', 'of 16 GB'
  final String name, value, unit;

  /// 0 to 1, or -1 where nothing was written down.
  final List<double> points;

  /// Under the chart, equally far apart.
  final List<String> ticks;
  final Color color;

  /// 0 to 1 in words: '41%', '7.1 GB'.
  final String Function(double v) words;

  @override
  Widget build(BuildContext context) {
    final real = points.where((p) => p >= 0).toList();
    final average = real.isEmpty ? null : real.reduce((a, b) => a + b) / real.length;
    final peak = real.isEmpty ? null : real.reduce(max);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Row(
          crossAxisAlignment: CrossAxisAlignment.baseline,
          textBaseline: TextBaseline.alphabetic,
          spacing: 6,
          children: [
            SizedBox(
              width: 66,
              child: Text(name, style: ui(12, color: Ink.muted)),
            ),
            Text(value, style: ui(24, w: FontWeight.w300, line: 30, spacing: -.3)),
            if (unit.isNotEmpty) Text(unit, style: ui(12, color: Ink.muted)),
            Expanded(
              child: Text(
                average == null ? '' : 'average ${words(average)} · peak ${words(peak!)}',
                style: ui(12, color: Ink.muted),
                textAlign: TextAlign.right,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
              ),
            ),
          ],
        ),
        const SizedBox(height: 5),
        Semantics(
          label: '$name over time',
          child: SizedBox(
            height: 216,
            child: real.isEmpty
                ? Center(child: Text('No history yet.', style: Tx.rowMuted))
                : CustomPaint(painter: _ChartPainter(points, color, Ink.theme)),
          ),
        ),
        const SizedBox(height: 5),
        Row(
          mainAxisAlignment: MainAxisAlignment.spaceBetween,
          children: [for (final t in ticks) Text(t, style: ui(11, color: Ink.muted))],
        ),
      ],
    );
  }
}

class _ChartPainter extends CustomPainter {
  const _ChartPainter(this.points, this.color, this.theme);

  final List<double> points;
  final Color color;
  final Object theme;

  @override
  void paint(Canvas canvas, Size size) {
    final h = size.height - 1, step = size.width / (points.length - 1);
    final grid = Paint()..color = PdColors.border;
    for (final y in [.5, h / 2, h]) {
      for (var x = 0.0; x < size.width; x += 6) {
        canvas.drawLine(Offset(x, y), Offset(min(x + 3, size.width), y), grid);
      }
    }
    // One line for each stretch without a gap.
    for (var i = 0; i < points.length;) {
      final from = i, off = points[i] < 0;
      while (i < points.length && (points[i] < 0) == off) {
        i++;
      }
      final last = i - 1;
      if (off) {
        final band = Rect.fromLTRB(max(0, (from - 1) * step), 0, min(size.width, last * step), h);
        canvas.drawRect(band, Paint()..color = PdColors.elev);
        final words = TextPainter(
          text: TextSpan(
            text: 'Not measured',
            style: ui(11, color: Ink.muted),
          ),
          textDirection: TextDirection.ltr,
        )..layout();
        words.paint(canvas, Offset((band.center.dx - words.width / 2).clamp(0, size.width - words.width), 10));
        words.dispose();
        continue;
      }
      final line = Path();
      for (var j = from; j <= last; j++) {
        final at = Offset(j * step, h * (1 - points[j]));
        j == from ? line.moveTo(at.dx, at.dy) : line.lineTo(at.dx, at.dy);
      }
      final area = Path.from(line)
        ..lineTo(last * step, h)
        ..lineTo(from * step, h)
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
  }

  @override
  bool shouldRepaint(_ChartPainter old) => old.points != points || old.color != color || old.theme != theme;
}
