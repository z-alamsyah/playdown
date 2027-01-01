// Marks words in text that somebody else draws (the phone's chat, Markdown):
// boxes painted over the paragraphs below, wherever they are.

import 'package:flutter/rendering.dart';
import 'package:flutter/widgets.dart';

import '../kit/kit.dart';

/// The hits of a finder over [child]. [current]: the hit one is at, counted
/// from the top inside the part [currentIn] (all of it when null).
class MarkedWords extends SingleChildRenderObjectWidget {
  const MarkedWords({
    super.key,
    this.pattern,
    this.current = -1,
    this.currentIn,
    this.covered = false,
    required super.child,
  });

  final Pattern? pattern;
  final int current;
  final Iterable<RenderObject> Function()? currentIn;

  /// Something may lie over the text (the pinned message of a chat): no boxes
  /// for what is under it.
  final bool covered;

  @override
  RenderMarkedWords createRenderObject(BuildContext context) => RenderMarkedWords()
    ..pattern = pattern
    ..current = current
    ..currentIn = currentIn
    ..covered = covered;

  @override
  void updateRenderObject(BuildContext context, RenderMarkedWords renderObject) => renderObject
    ..pattern = pattern
    ..current = current
    ..currentIn = currentIn
    ..covered = covered
    ..markNeedsPaint();
}

class RenderMarkedWords extends RenderProxyBox {
  Pattern? pattern;
  int current = -1;
  bool covered = false;
  Iterable<RenderObject> Function()? currentIn;
  List<(Rect, bool)> _shown = const [];
  bool _looking = false;

  /// Scrolls until the hit one is at is seen, with some room around it. A list
  /// guesses how long it is until its rows are laid out: so more than once.
  /// (Not showOnScreen: in a list that starts at its lower edge, as a chat
  /// does, it ends one screen away.)
  void showCurrent([int tries = 6]) => _find((p, box) {
    final port = RenderAbstractViewport.maybeOf(p);
    if (port is! RenderViewport) return;
    final list = port.offset;
    if (list is! ScrollPosition) return;
    final y = MatrixUtils.transformRect(p.getTransformTo(port), box), low = port.size.height - 80;
    final by = y.top < 80 ? y.top - 80 : (y.bottom > low ? y.bottom - low : 0.0);
    final to = (list.pixels + by).clamp(list.minScrollExtent, list.maxScrollExtent);
    if (tries < 1 || (to - list.pixels).abs() < 1) return;
    list.jumpTo(to);
    WidgetsBinding.instance.addPostFrameCallback((_) => attached ? showCurrent(tries - 1) : null);
  });

  List<(Rect, bool)> _find([void Function(RenderParagraph p, Rect box)? onCurrent]) {
    final p = pattern, out = <(Rect, bool)>[];
    if (p == null) return out;
    final roots = currentIn?.call().toList();
    var n = 0;
    (RenderParagraph, Rect)? at;
    void look(RenderObject o, bool inside) {
      if (o is RenderParagraph && o.attached && o.hasSize) {
        final to = o.getTransformTo(this);
        for (final m in p.allMatches(o.text.toPlainText())) {
          if (m.end == m.start) continue;
          final now = inside && n++ == current;
          for (final b in o.getBoxesForSelection(TextSelection(baseOffset: m.start, extentOffset: m.end))) {
            final box = MatrixUtils.transformRect(to, b.toRect());
            if (now) at ??= (o, b.toRect());
            if (covered && !_onTop(o, box.center)) continue;
            out.add((box, now));
          }
        }
      }
      seenChildren(o, (c) => look(c, inside || (roots?.contains(c) ?? false)));
    }

    if (child != null) look(child!, roots == null || roots.contains(child));
    if (at case (final p, final box)?) onCurrent?.call(p, box);
    return out;
  }

  bool _onTop(RenderParagraph p, Offset at) {
    final hit = BoxHitTestResult();
    child!.hitTest(hit, position: at);
    return hit.path.any((e) => e.target == p);
  }

  // What is below scrolls and grows without this being painted again, so the
  // places are looked at after every frame there is.
  void _watch() {
    if (_looking || pattern == null) return;
    _looking = true;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      _looking = false;
      if (!attached || pattern == null) return;
      final now = _find();
      if (now.length != _shown.length || now.indexed.any((e) => e.$2 != _shown[e.$1])) return markNeedsPaint();
      _watch();
    });
  }

  @override
  void paint(PaintingContext context, Offset offset) {
    super.paint(context, offset);
    _shown = _find();
    _watch();
    if (_shown.isEmpty) return;
    context.pushClipRect(needsCompositing, offset, Offset.zero & size, (context, offset) {
      for (final (r, now) in _shown) {
        final box = RRect.fromRectAndRadius(r.shift(offset).inflate(.5), const Radius.circular(3));
        context.canvas.drawRRect(box, Paint()..color = PdColors.findMatchBg);
        if (now) {
          context.canvas.drawRRect(
            box,
            Paint()
              ..color = Ink.warn
              ..style = PaintingStyle.stroke
              ..strokeWidth = 1.5,
          );
        }
      }
    });
  }
}

/// The children that are really there: not offstage, not the ones a list keeps
/// alive out of sight.
void seenChildren(RenderObject o, void Function(RenderObject c) visit) {
  if (o is RenderOffstage && o.offstage) return;
  o.visitChildren((c) {
    if (c.parentData case final SliverMultiBoxAdaptorParentData d when d.keptAlive) return;
    visit(c);
  });
}

/// A part of a document with a note on it: its text on yellow, [quote] of it
/// when that is only a piece, and the number after it.
class NotedText extends SingleChildRenderObjectWidget {
  const NotedText({super.key, required this.quote, required this.number, required super.child});

  final String quote;
  final int number;

  @override
  RenderNotedText createRenderObject(BuildContext context) => RenderNotedText()
    ..quote = quote
    ..number = number;

  @override
  void updateRenderObject(BuildContext context, RenderNotedText renderObject) => renderObject
    ..quote = quote
    ..number = number
    ..markNeedsPaint();
}

class RenderNotedText extends RenderProxyBox {
  String quote = '';
  int number = 0;

  @override
  void paint(PaintingContext context, Offset offset) {
    final boxes = <Rect>[];
    void look(RenderObject o, bool Function(String text) take) {
      if (o is RenderParagraph && o.hasSize) {
        final text = o.text.toPlainText();
        // An icon font's glyph or a bullet is not the text.
        if (take(text)) {
          final i = text.indexOf(quote), to = o.getTransformTo(this);
          for (final b in o.getBoxesForSelection(
            TextSelection(baseOffset: i < 0 ? 0 : i, extentOffset: i < 0 ? text.length : i + quote.length),
          )) {
            boxes.add(MatrixUtils.transformRect(to, b.toRect()));
          }
        }
      }
      seenChildren(o, (c) => look(c, take));
    }

    if (child != null) {
      look(child!, (t) => t.contains(quote));
      if (boxes.isEmpty) look(child!, (t) => t.trim().length > 1);
    }
    for (final b in boxes) {
      context.canvas.drawRect(b.shift(offset), Paint()..color = Ink.warn.withValues(alpha: .25));
    }
    super.paint(context, offset);
    if (boxes.isEmpty) return;
    final end = boxes.last;
    final words = TextPainter(
      text: TextSpan(
        text: '$number',
        style: ui(10, w: FontWeight.w700, line: 12, color: PdColors.onWarn),
      ),
      textDirection: TextDirection.ltr,
    )..layout();
    // After the last word, or in the margin when the line is full.
    final x = end.right + 5 + 15 > size.width ? size.width - 15 : end.right + 5;
    final at = Rect.fromLTWH(x, end.center.dy - 7.5, 15, 15).shift(offset);
    context.canvas.drawRRect(RRect.fromRectAndRadius(at, const Radius.circular(3)), Paint()..color = PdColors.warn);
    words
      ..paint(context.canvas, at.center - Offset(words.width / 2, words.height / 2))
      ..dispose();
  }
}

/// The number of a note.
class NoteBadge extends StatelessWidget {
  const NoteBadge(this.number, {super.key});

  final int number;

  @override
  Widget build(BuildContext context) => Container(
    width: 15,
    height: 15,
    alignment: Alignment.center,
    decoration: BoxDecoration(color: PdColors.warn, borderRadius: BorderRadius.circular(3)),
    child: Text(
      '$number',
      style: ui(10, w: FontWeight.w700, line: 12, color: PdColors.onWarn),
    ),
  );
}
