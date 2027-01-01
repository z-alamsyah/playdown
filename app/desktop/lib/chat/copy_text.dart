// Copies what is selected in a chat as it reads: every paragraph on its own
// line. Flutter's own joins them without anything between.

import 'package:flutter/rendering.dart';
import 'package:flutter/widgets.dart';

/// Goes over the whole chat, inside its SelectionArea.
class LinesDelegate extends StaticSelectionContainerDelegate {
  LinesDelegate(this.root);

  /// What the chat is drawn by.
  final RenderObject? Function() root;

  @override
  SelectedContent? getSelectedContent() {
    final from = root(), plain = super.getSelectedContent();
    if (from == null || plain == null) return plain;
    final text = selectedText(from);
    return text.isEmpty ? plain : SelectedContent(plainText: text);
  }
}

/// The selected text below [from], from the top to the bottom.
String selectedText(RenderObject from) {
  final out = StringBuffer();
  RenderObject? lastIn;
  Rect? last;

  void put(RenderParagraph p, RenderObject inside, String text) {
    final at = MatrixUtils.transformRect(p.getTransformTo(inside), Offset.zero & p.size), was = last;
    if (was != null) {
      // Side by side, as in 'Edit src/api/paging.ts'.
      final sameLine = inside == lastIn && at.center.dy < was.bottom && at.center.dy > was.top && at.left >= was.right;
      out.write(sameLine ? ' ' : '\n');
    }
    out.write(text);
    last = at;
    lastIn = inside;
  }

  void walk(RenderObject o, RenderObject inside) {
    if (o is RenderOffstage && o.offstage) return;
    if (o is RenderParagraph) {
      final text = _selected(o);
      if (text.isNotEmpty) put(o, inside, text);
      return;
    }
    if (o is RenderSliverMultiBoxAdaptor) {
      // Also the rows that are selected and scrolled away.
      final rows = <RenderObject>[];
      o.visitChildren(rows.add);
      int place(RenderObject r) => (r.parentData! as SliverMultiBoxAdaptorParentData).index ?? 0;
      rows.sort((a, b) => place(a).compareTo(place(b)));
      final upward = o.constraints.growthDirection == GrowthDirection.reverse;
      for (final r in upward ? rows.reversed : rows) {
        walk(r, r);
      }
      return;
    }
    o.visitChildren((c) => walk(c, inside));
  }

  walk(from, from);
  return out.toString();
}

const _hole = 0xFFFC;

String _selected(RenderParagraph p) {
  // The only way to ask a paragraph what is selected in it.
  // ignore: invalid_use_of_visible_for_testing_member
  final picks = p.selections, text = p.text.toPlainText(), out = StringBuffer();
  final chips = <RenderObject>[];
  p.visitChildren(chips.add);
  var chip = 0;
  for (var i = 0; i < text.length; i++) {
    final picked = picks.any((s) => i >= s.start && i < s.end);
    if (text.codeUnitAt(i) == _hole && chip < chips.length) {
      // A piece of code in the text: all of it, or what is selected in it.
      final c = chips[chip++];
      void look(RenderObject o) => o is RenderParagraph
          ? out.write(picked ? o.text.toPlainText(includePlaceholders: false) : _selected(o))
          : o.visitChildren(look);
      look(c);
    } else if (picked) {
      out.writeCharCode(text.codeUnitAt(i));
    }
  }
  return out.toString();
}
