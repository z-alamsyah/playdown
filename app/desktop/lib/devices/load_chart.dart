// CPU and memory over time on a computer's page.

import 'dart:math';

import 'package:flutter/widgets.dart';

import '../kit/kit.dart';

/// Of the times in the background.
Color get backgroundTint => PdColors.text.withValues(alpha: .11);

class LoadChart extends StatelessWidget {
  const LoadChart({
    super.key,
    required this.name,
    this.now,
    this.unit = '',
    required this.points,
    required this.ticks,
    required this.color,
    required this.words,
    this.height = 150,
    this.top,
    this.nowWords,
    this.bands = const [],
  });

  /// 'CPU', '5.4 of 8 cores'
  final String name, unit;

  /// 0 to 1: in a ring before the name.
  final double? now;

  /// 0 to 1, or -1 where nothing was written down.
  final List<double> points;

  /// Under the chart, equally far apart.
  final List<String> ticks;
  final Color color;

  /// 0 to 1 in words: '41%', '7.1 GB'.
  final String Function(double v) words;

  /// In the ring, when it is not a percentage.
  final String? nowWords;

  /// Times that stand out: when Playdown ran in the background. From 0 to 1.
  final List<(double, double)> bands;
  final double height;

  /// What the upper edge stands for, when it is not all of the computer.
  final String? top;

  @override
  Widget build(BuildContext context) {
    final real = [
      for (final p in points)
        if (p >= 0) p,
    ];
    final average = real.isEmpty ? null : real.reduce((a, b) => a + b) / real.length;
    final peak = real.isEmpty ? null : real.reduce(max);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Row(
          spacing: 11,
          children: [
            if (now != null) Ring(now!, words: nowWords ?? '${(now! * 100).round()}%', color: color, name: '$name now'),
            Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(name, style: Tx.strong),
                if (unit.isNotEmpty) Text(unit, style: Tx.small),
              ],
            ),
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
        SizedBox(height: now == null ? 5 : 9),
        Semantics(
          label: '$name over time',
          child: SizedBox(
            height: height,
            child: real.isEmpty
                ? Center(child: Text('No history yet.', style: Tx.rowMuted))
                : CustomPaint(painter: _ChartPainter(points, color, bands, top, Ink.theme)),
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
  const _ChartPainter(this.points, this.color, this.bands, this.top, this.theme);

  final List<double> points;
  final Color color;
  final List<(double, double)> bands;
  final String? top;
  final Object theme;

  @override
  void paint(Canvas canvas, Size size) {
    final h = size.height - 1;
    for (final (from, to) in bands) {
      canvas.drawRect(Rect.fromLTRB(from * size.width, 0, to * size.width, h), Paint()..color = backgroundTint);
    }
    final grid = Paint()..color = PdColors.border;
    for (final y in [.5, h / 2, h]) {
      for (var x = 0.0; x < size.width; x += 6) {
        canvas.drawLine(Offset(x, y), Offset(min(x + 3, size.width), y), grid);
      }
    }
    _line(canvas, size);
    if (top case final words?) {
      final text = _words(words);
      text.paint(canvas, Offset(size.width - text.width - 2, 3));
      text.dispose();
    }
  }

  static TextPainter _words(String text) => TextPainter(
    text: TextSpan(
      text: text,
      style: ui(11, color: Ink.muted),
    ),
    textDirection: TextDirection.ltr,
  )..layout();

  /// One line for each stretch without a gap.
  void _line(Canvas canvas, Size size) {
    final h = size.height - 1, step = size.width / (points.length - 1);
    for (var i = 0; i < points.length;) {
      final from = i, off = points[i] < 0;
      while (i < points.length && (points[i] < 0) == off) {
        i++;
      }
      final last = i - 1;
      if (off) {
        final band = Rect.fromLTRB(max(0, (from - 1) * step), 0, min(size.width, last * step), h);
        canvas.drawRect(band, Paint()..color = PdColors.elev);
        final words = _words('Not measured');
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
  bool shouldRepaint(_ChartPainter old) =>
      old.points != points || old.bands != bands || old.color != color || old.top != top || old.theme != theme;
}
