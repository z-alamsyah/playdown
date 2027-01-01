// Finds the pieces of the phone's chat in the widget tree: its list, its
// message field and what is under the mouse. The phone app is used as it is,
// so the desktop asks the tree and not the phone's code.

import 'package:flutter/gestures.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/ui/chat/chat.dart' show Composer, LiveChatList, LivePendingCard;
import 'package:playdown_mobile/ui/chat/link_target.dart';

Iterable<Element> elementsBelow(BuildContext context, bool Function(Widget w) test) sync* {
  final kids = <Element>[];
  context.visitChildElements(kids.add);
  for (final k in kids) {
    if (test(k.widget)) {
      yield k;
    } else {
      yield* elementsBelow(k, test);
    }
  }
}

T? _first<T extends Widget>(BuildContext context) => elementsBelow(context, (w) => w is T).firstOrNull?.widget as T?;

LiveChatList? chatList(BuildContext context) => _first<LiveChatList>(context);
Composer? composerIn(BuildContext context) => _first<Composer>(context);

/// What is drawn for turn [ix]; null: for what waits for an answer.
Iterable<RenderObject> drawnTurn(BuildContext context, int? ix) sync* {
  final all = elementsBelow(context, (w) {
    if (ix == null) return w is LivePendingCard;
    final key = w.key;
    return key is ValueKey<String> && (key.value == 't$ix' || key.value.startsWith('t$ix.'));
  });
  for (final e in all) {
    if (e.renderObject case final o?) yield o;
  }
}

/// What a message points at under [at] (on the screen): the words of the link,
/// and where they lead as far as the words tell.
({String text, LinkTarget? target})? linkUnder(BuildContext context, Offset at) {
  final hit = HitTestResult();
  WidgetsBinding.instance.hitTestInView(hit, at, View.of(context).viewId);
  final path = [for (final e in hit.path) e.target];
  for (final (i, t) in path.indexed) {
    if (t is TextSpan && t.recognizer != null) return (text: t.text ?? '', target: linkTarget(t.text ?? ''));
    // `src/api/paging.ts`: a piece of code is a paragraph in a paragraph.
    if (t is RenderParagraph && path.skip(i + 1).any((o) => o is RenderParagraph)) {
      final text = t.text.toPlainText(), to = linkTarget(text);
      if (to != null) return (text: text, target: to);
    }
  }
  return null;
}

const _wordEnds = ' \t\n\r"\'`<>()[]{}|,;=\uFFFC\u00A0';

/// The word under [at] with all that belongs to a path or an address, for text
/// that is no link; '' when there is none.
String wordUnder(BuildContext context, Offset at) {
  final hit = HitTestResult();
  WidgetsBinding.instance.hitTestInView(hit, at, View.of(context).viewId);
  final p = hit.path.map((e) => e.target).whereType<RenderParagraph>().firstOrNull;
  if (p == null) return '';
  final text = p.text.toPlainText(), here = p.globalToLocal(at);
  var from = p.getPositionForOffset(here).offset.clamp(0, text.length), to = from;
  while (from > 0 && !_wordEnds.contains(text[from - 1])) {
    from--;
  }
  while (to < text.length && !_wordEnds.contains(text[to])) {
    to++;
  }
  // Beside the text is not on its last word.
  final on = p
      .getBoxesForSelection(TextSelection(baseOffset: from, extentOffset: to))
      .any((b) => b.toRect().inflate(3).contains(here));
  return on ? text.substring(from, to).replaceFirst(RegExp(r'[.:!?]+$'), '') : '';
}

/// What a word of ordinary text leads to. 'and/or' is no path: it needs a clear
/// shape.
LinkTarget? targetInWords(String word) {
  final to = linkTarget(word);
  if (to is! FileTarget) return to;
  final clear = RegExp(r'^(~|\.{0,2}/)|\.[A-Za-z0-9]{1,8}$|/$').hasMatch(to.path);
  return clear ? to : null;
}

/// Takes a click on a link before the phone's own tap does: there it leads to
/// the pages of the phone app, here to a pane.
class LinkTaps extends OneSequenceGestureRecognizer {
  LinkTaps({required this.isLink, required this.onTap});

  final bool Function(Offset at) isLink;
  final void Function(Offset at) onTap;
  Offset? _down;

  @override
  bool isPointerAllowed(PointerDownEvent event) => event.buttons == kPrimaryButton && isLink(event.position);

  @override
  void addAllowedPointer(PointerDownEvent event) {
    super.addAllowedPointer(event);
    _down = event.position;
  }

  @override
  void handleEvent(PointerEvent event) {
    final down = _down;
    if (down == null) return;
    if (event is PointerMoveEvent && (event.position - down).distance > 4 || event is PointerCancelEvent) {
      _down = null;
      resolve(GestureDisposition.rejected);
    } else if (event is PointerUpEvent) {
      _down = null;
      resolve(GestureDisposition.accepted);
      onTap(down);
    }
    stopTrackingIfPointerNoLongerDown(event);
  }

  @override
  void didStopTrackingLastPointer(int pointer) {}

  @override
  String get debugDescription => 'link in a chat';
}
