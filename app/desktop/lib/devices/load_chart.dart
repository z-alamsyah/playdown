// CPU and memory over time on a computer's page.

import 'dart:math';

import 'package:flutter/widgets.dart';

import '../kit/kit.dart';

/// The times when Playdown was quit and only its icon in the menu bar went on.
const menuBarOnly = 'Menu bar only';
Color get backgroundTint => PdColors.warn.withValues(alpha: .16);
Color get backgroundEdge => PdColors.warn;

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
    this.full,
    this.bands = const [],
    required this.range,
  });

  /// 0: 1 h, 1: 24 h, 2: 7 d
  final int range;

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

  /// How full it is, when [now] is not a share of all there is.
  final double? full;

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
            if (now != null) Ring(now!, words: nowWords ?? '${(now! * 100).round()}%', full: full, name: '$name now'),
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
            child: real.isEmpty ? Center(child: Text('No history yet.', style: Tx.rowMuted)) : _Plot(this),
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

/// The chart, and the value and the time under the mouse.
class _Plot extends StatefulWidget {
  const _Plot(this.chart);

  final LoadChart chart;

  @override
  State<_Plot> createState() => _PlotState();
}

class _PlotState extends State<_Plot> {
  /// The point nearest to the mouse; null: it is somewhere else.
  final _at = ValueNotifier<int?>(null);

  @override
  void dispose() {
    _at.dispose();
    super.dispose();
  }

  static const _spans = [Duration(hours: 1), Duration(days: 1), Duration(days: 7)];

  String _time(double part) {
    final c = widget.chart, t = DateTime.now().subtract(_spans[c.range] * (1 - part));
    String two(int v) => '$v'.padLeft(2, '0');
    return [
      if (c.range == 2) const ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'][t.weekday - 1],
      '${two(t.hour)}:${two(t.minute)}',
      if (c.bands.any((b) => part >= b.$1 && part <= b.$2)) '· ${menuBarOnly.toLowerCase()}',
    ].join(' ');
  }

  (String, String) _say(int i) {
    final c = widget.chart, v = c.points[i];
    final words = v < 0 ? 'Not measured' : c.words(v);
    // Of the whole computer: how much of it, too.
    final part = v < 0 || c.top != null || words.endsWith('%') ? '' : '${(v * 100).round()}% · ';
    return ('$part$words', _time(i / (c.points.length - 1)));
  }

  @override
  Widget build(BuildContext context) {
    final c = widget.chart, last = c.points.length - 1;
    void look(PointerEvent e) => _at.value = (e.localPosition.dx / context.size!.width * last).round().clamp(0, last);
    return MouseRegion(
      onEnter: look,
      onHover: look,
      onExit: (_) => _at.value = null,
      child: CustomPaint(
        size: Size.infinite,
        painter: _ChartPainter(c.points, c.color, c.bands, c.top, Ink.theme),
        child: RepaintBoundary(
          child: CustomPaint(size: Size.infinite, painter: ChartMark(_at, c.points, c.color, _say)),
        ),
      ),
    );
  }
}

/// A line at the time, a dot on the value, and both in words.
class ChartMark extends CustomPainter {
  ChartMark(this.at, this.points, this.color, this.say) : super(repaint: at);

  final ValueNotifier<int?> at;
  final List<double> points;
  final Color color;

  /// Value and time.
  final (String, String) Function(int i) say;

  @override
  void paint(Canvas canvas, Size size) {
    final i = at.value;
    if (i == null || i >= points.length) return;
    final h = size.height - 1, x = size.width * i / (points.length - 1), v = points[i];
    canvas.drawLine(Offset(x, 0), Offset(x, h), Paint()..color = PdColors.outline);
    final y = v < 0 ? h / 2 : h * (1 - v);
    if (v >= 0) {
      canvas
        ..drawCircle(Offset(x, y), 4.5, Paint()..color = PdColors.bg)
        ..drawCircle(Offset(x, y), 3.2, Paint()..color = color);
    }
    final (value, time) = say(i);
    final text = TextPainter(
      text: TextSpan(
        children: [
          TextSpan(
            text: value,
            style: ui(12, w: FontWeight.w600),
          ),
          TextSpan(
            text: '   $time',
            style: ui(11.5, color: Ink.muted),
          ),
        ],
      ),
      textDirection: TextDirection.ltr,
    )..layout();
    // Beside the line, on the side with room, so that it never covers the dot.
    final w = text.width + 18, high = text.height + 10;
    final left = x + 10 + w <= size.width ? x + 10 : max(0.0, x - 10 - w);
    final box = Rect.fromLTWH(left, (y - high / 2).clamp(2, max(2, h - high - 2)), w, high);
    final round = RRect.fromRectAndRadius(box, const Radius.circular(6));
    canvas
      ..drawRRect(round, Paint()..color = PdColors.highest)
      ..drawRRect(
        round,
        Paint()
          ..color = PdColors.outline
          ..style = PaintingStyle.stroke,
      );
    text
      ..paint(canvas, box.topLeft + const Offset(9, 5))
      ..dispose();
  }

  @override
  bool shouldRepaint(ChartMark old) => true;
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
      final band = Rect.fromLTRB(from * size.width, 0, to * size.width, h);
      canvas
        ..drawRect(band, Paint()..color = backgroundTint)
        ..drawRect(Rect.fromLTWH(band.left, 0, band.width, 2), Paint()..color = backgroundEdge);
    }
    final grid = Paint()..color = PdColors.border;
    for (final y in [.5, h / 2, h]) {
      for (var x = 0.0; x < size.width; x += 6) {
        canvas.drawLine(Offset(x, y), Offset(min(x + 3, size.width), y), grid);
      }
    }
    _line(canvas, size);
    for (final (from, to) in bands) {
      // Where the words have room, and not under those of the upper edge.
      final words = _words(menuBarOnly), left = from * size.width + 5;
      final end = min(to * size.width, top == null ? size.width : size.width - 50);
      if (left + words.width <= end) words.paint(canvas, Offset(left, 5));
      words.dispose();
    }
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
