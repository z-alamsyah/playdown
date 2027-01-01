// The design's line icons and marks, drawn from their SVG paths.

import 'dart:math';

import 'package:flutter/foundation.dart' show ValueListenable;
import 'package:flutter/scheduler.dart' show Ticker;
import 'package:flutter/widgets.dart';

import '../data/models.dart';
import '../state/touch.dart';
import '../theme/colors.dart';
import 'icon_paths.dart';

export 'icon_paths.dart';

final Map<String, Path> _paths = {};

/// SVG path data to a [Path]: M L H V C Q A-free, absolute or relative, which
/// is all the design uses.
Path svgPath(String d) => _paths[d] ??= _parse(d);

Path _parse(String d) {
  final p = Path()..fillType = PathFillType.nonZero;
  var x = 0.0, y = 0.0, sx = 0.0, sy = 0.0;
  final tokens = RegExp(r'[A-Za-z]|-?(?:\d+\.?\d*|\.\d+)(?:e-?\d+)?').allMatches(d).map((m) => m[0]!).toList();
  var i = 0;
  double num() => double.parse(tokens[i++]);
  var cmd = 'M';
  while (i < tokens.length) {
    if (RegExp('[A-Za-z]').hasMatch(tokens[i])) cmd = tokens[i++];
    final rel = cmd == cmd.toLowerCase();
    final ox = rel ? x : 0.0, oy = rel ? y : 0.0;
    switch (cmd.toUpperCase()) {
      case 'M':
        p.moveTo(sx = x = ox + num(), sy = y = oy + num());
        cmd = rel ? 'l' : 'L';
      case 'L':
        p.lineTo(x = ox + num(), y = oy + num());
      case 'H':
        p.lineTo(x = ox + num(), y);
      case 'V':
        p.lineTo(x, y = oy + num());
      case 'C':
        final a = [for (var k = 0; k < 6; k++) num()];
        p.cubicTo(ox + a[0], oy + a[1], ox + a[2], oy + a[3], x = ox + a[4], y = oy + a[5]);
      case 'Q':
        final a = [for (var k = 0; k < 4; k++) num()];
        p.quadraticBezierTo(ox + a[0], oy + a[1], x = ox + a[2], y = oy + a[3]);
      case 'A':
        final a = [for (var k = 0; k < 7; k++) num()];
        p.arcToPoint(
          Offset(x = ox + a[5], y = oy + a[6]),
          radius: Radius.elliptical(a[0], a[1]),
          rotation: a[2],
          largeArc: a[3] == 1,
          clockwise: a[4] == 1,
        );
      case 'Z':
        p.close();
        (x, y) = (sx, sy);
    }
  }
  return p;
}

/// A line icon: `PdIcon(Ic.search)`. Its colour is the one of the text around
/// it unless given.
class PdIcon extends StatelessWidget {
  const PdIcon(this.path, {super.key, this.size = 16, this.color, this.flip = false, this.semanticLabel});

  final String path;
  final double size;
  final Color? color;

  /// Mirrored, left to right (the left column's button).
  final bool flip;
  final String? semanticLabel;

  @override
  Widget build(BuildContext context) => Semantics(
    label: semanticLabel,
    child: CustomPaint(
      size: Size.square(size),
      painter: _IconPainter(path, color ?? DefaultTextStyle.of(context).style.color ?? PdColors.text, flip),
    ),
  );
}

class _IconPainter extends CustomPainter {
  const _IconPainter(this.path, this.color, this.flip);

  final String path;
  final Color color;
  final bool flip;

  @override
  void paint(Canvas canvas, Size size) {
    if (flip) canvas.translate(size.width, 0);
    canvas.scale(size.width / 24 * (flip ? -1 : 1), size.height / 24);
    canvas.drawPath(svgPath(path), Paint()..color = color);
  }

  @override
  bool shouldRepaint(_IconPainter old) => old.path != path || old.color != color || old.flip != flip;
}

/// How a session is, in 12 pixels: ◆ needs you, turning works, ✓ done, ○ idle,
/// ✕ failed, dashed off.
class StateGlyph extends StatefulWidget {
  const StateGlyph(this.state, {super.key, this.size = 12, this.color});

  /// A filled green dot: connected.
  const StateGlyph.on({super.key, this.size = 12}) : state = null, color = null;

  final SessionState? state;
  final double size;

  /// Else that of the state.
  final Color? color;

  @override
  State<StateGlyph> createState() => _StateGlyphState();
}

/// Turns all working marks together, a little with every picture, while the app
/// is [awake]. Nothing runs while nobody listens.
class _Turn extends ChangeNotifier implements ValueListenable<double> {
  static const _round = Duration(milliseconds: 1600);

  late final _ticker = Ticker((t) {
    value = (_from + t.inMicroseconds / _round.inMicroseconds) % 1;
    notifyListeners();
  });
  double _from = 0;

  @override
  double value = 0;

  @override
  void addListener(VoidCallback listener) {
    final first = !hasListeners;
    super.addListener(listener);
    if (!first) return;
    awake.addListener(_set);
    _set();
  }

  void _set() {
    if (awake.value == _ticker.isActive) return;
    if (!awake.value) return _ticker.stop();
    _from = value;
    _ticker.start();
  }

  @override
  void removeListener(VoidCallback listener) {
    super.removeListener(listener);
    if (hasListeners) return;
    awake.removeListener(_set);
    _ticker.stop();
  }
}

final _turn = _Turn();

class _StateGlyphState extends State<StateGlyph> {
  static const _words = {
    SessionState.ask: 'Needs you',
    SessionState.work: 'Working',
    SessionState.done: 'Done',
    SessionState.idle: 'Idle',
    SessionState.err: 'Failed',
    SessionState.off: 'Off',
  };

  bool _turns(BuildContext context) =>
      widget.state == SessionState.work &&
      !MediaQuery.disableAnimationsOf(context) &&
      TickerMode.valuesOf(context).enabled;

  @override
  Widget build(BuildContext context) => Semantics(
    label: widget.state == null ? 'Connected' : _words[widget.state],
    child: RepaintBoundary(
      child: CustomPaint(
        size: Size.square(widget.size),
        painter: _GlyphPainter(widget.state, _turns(context) ? _turn : null, Ink.theme, widget.color),
      ),
    ),
  );
}

class _GlyphPainter extends CustomPainter {
  _GlyphPainter(this.state, this.turn, this.theme, this.own) : super(repaint: turn);

  final SessionState? state;
  final ValueListenable<double>? turn;
  final Object theme;
  final Color? own;

  static final _ask = svgPath('M6 .6 11.4 6 6 11.4.6 6Z');
  static final _done = svgPath('M2.2 6.5 4.8 9 9.8 3.4');

  @override
  void paint(Canvas canvas, Size size) {
    canvas.scale(size.width / 12);
    const c = Offset(6, 6);
    Paint line(Color color, double w) => Paint()
      ..color = own ?? color
      ..style = PaintingStyle.stroke
      ..strokeWidth = w
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;
    switch (state) {
      case null:
        canvas.drawCircle(c, 3.2, Paint()..color = own ?? PdColors.ok);
      case SessionState.ask:
        canvas.drawPath(_ask, Paint()..color = own ?? Ink.warn);
      case SessionState.work:
        final from = -pi / 3 + (turn?.value ?? 0) * 2 * pi;
        canvas.drawArc(
          Rect.fromCircle(center: c, radius: 4.3),
          from,
          19 / 4.3,
          false,
          line(PdColors.primary, 1.7)..strokeCap = StrokeCap.butt,
        );
      case SessionState.done:
        canvas.drawPath(_done, line(PdColors.ok, 1.7));
      case SessionState.idle:
        canvas.drawCircle(c, 3.7, line(Ink.muted, 1.4));
      case SessionState.err:
        canvas
          ..drawLine(const Offset(3, 3), const Offset(9, 9), line(PdColors.danger, 1.7))
          ..drawLine(const Offset(9, 3), const Offset(3, 9), line(PdColors.danger, 1.7));
      case SessionState.off:
        const step = 2 * pi / 12;
        for (var i = 0; i < 6; i++) {
          canvas.drawArc(
            Rect.fromCircle(center: c, radius: 4),
            i * 2 * step,
            step,
            false,
            line(Ink.muted, 1.4)..strokeCap = StrokeCap.butt,
          );
        }
    }
  }

  @override
  bool shouldRepaint(_GlyphPainter old) =>
      old.state != state || old.turn != turn || old.theme != theme || old.own != own;
}

/// The icon of a computer, phone, tablet or browser.
String deviceIcon(DeviceKind k) => switch (k) {
  DeviceKind.laptop => Ic.pc,
  DeviceKind.desktop => Ic.desk,
  DeviceKind.phone => Ic.phone,
  DeviceKind.tablet => Ic.tablet,
  DeviceKind.browser => Ic.globe,
};
