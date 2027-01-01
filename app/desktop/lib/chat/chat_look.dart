// The chat in the look of Playdown 1 (claude-ui.css and .markdown-body of
// app.css): its sizes, its fonts, its space between paragraphs. The chat itself
// is the phone's; lib/ui/chat/look.dart there says what can be put in.

import 'dart:ui' show lerpDouble;

import 'package:flutter/gestures.dart' show GestureRecognizer;
import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/theme/tokens.dart';
import 'package:playdown_mobile/features/settings/theme/palettes.dart' show PdThemeName;
import 'package:playdown_mobile/ui/chat/look.dart';

import '../kit/kit.dart' show SelectsZoomed;

import 'package:playdown_mobile/ui/chat/markdown.dart' show MdHeadingStyle, MdStyle;

import '../theme/accent.dart';
import '../theme/colors.dart' show Ink;
import 'bubble_chips.dart';

/// Before the first chat is drawn.
void useDeskChatLook() {
  ChatLook.markdown = _markdown;
  ChatLook.text = _text;
  ChatLook.words = _words;
  ChatLook.attachments = bubbleChips;
  ChatLook.holdForMenu = false;
  ChatLook.glides = true;
  ChatLook.scrolls = SelectsZoomed.new;
  ChatLook.fold = (over: 50, show: 30);
  ChatLook.bubblePadding = const EdgeInsets.symmetric(horizontal: 12, vertical: 7);
  ChatLook.bubble = _bubble;
  ChatLook.accent = _accent;
}

BoxDecoration _bubble(BuildContext context) {
  final main = context.accent.main;
  return BoxDecoration(
    color: main.withValues(alpha: Ink.isLight ? .1 : .15),
    border: Border.all(color: Color.lerp(PdColors.border, main, .35)!),
    borderRadius: const BorderRadius.only(
      topLeft: Radius.circular(12),
      topRight: Radius.circular(12),
      bottomRight: Radius.circular(3),
      bottomLeft: Radius.circular(12),
    ),
  );
}

ChatAccent _accent(BuildContext context) {
  final a = context.accent;
  return ChatAccent(
    main: a.main,
    onMain: a.index == 0 ? PdColors.onBadge : a.onMain,
    soft: a.soft,
    onSoft: a.onSoft,
    edge: a.main,
  );
}

/// A colour that the phone's palettes do not have.
class _Themed extends Color {
  const _Themed(super.value, this.dimmed, this.light);

  final int dimmed, light;

  int? get _other => switch (Ink.theme) {
    PdThemeName.dark => null,
    PdThemeName.dimmed => dimmed,
    PdThemeName.light => light,
  };

  double _part(int shift, double dark) => switch (_other) {
    final v? => (v >> shift & 0xFF) / 255,
    null => dark,
  };

  @override
  double get a => _part(24, super.a);
  @override
  double get r => _part(16, super.r);
  @override
  double get g => _part(8, super.g);
  @override
  double get b => _part(0, super.b);
}

const _size = 13.5, _line = 1.55;

// h1 to h6 in em: 2, 1.5, 1.25, 1, .875, .85.
const _markdown = MdStyle(
  fontSize: _size,
  lineHeight: _line,
  paragraphBottom: 16,
  headings: [
    MdHeadingStyle(fontSize: 27, top: 24, bottom: 16, lineHeight: 1.25, rule: true, rulePadding: 8),
    MdHeadingStyle(fontSize: 20.25, top: 24, bottom: 16, lineHeight: 1.25, rule: true, rulePadding: 6),
    MdHeadingStyle(fontSize: 16.875, top: 24, bottom: 16, lineHeight: 1.25),
    MdHeadingStyle(fontSize: _size, top: 24, bottom: 16, lineHeight: 1.25),
    MdHeadingStyle(fontSize: 11.8, top: 24, bottom: 16, lineHeight: 1.25),
    MdHeadingStyle(fontSize: 11.5, top: 24, bottom: 16, lineHeight: 1.25, color: PdColors.muted),
  ],
  inlineCodeFontSize: 11.475,
  inlineCodeBackground: _Themed(0x666E7681, 0x66636E7B, 0x33AFB8C1),
  inlineCodePadding: EdgeInsets.symmetric(horizontal: 4.6, vertical: 2.3),
  inlineCodeRadius: 6,
  codeLinkColor: PdColors.primary,
  listIndent: 27,
  listBottom: 16,
  listItemGap: 3.375,
  tableFontSize: _size,
  tableTop: 0,
  tableBottom: 16,
  tableCellPadding: EdgeInsets.symmetric(horizontal: 13, vertical: 6),
  tableHeaderBackground: Color(0x00000000),
  tableHeaderWeight: FontWeight.w600,
  tableStripe: PdColors.elev,
  tableFills: false,
  codeBlockFontSize: 12,
  codeBlockLineHeight: 1.45,
  codeBlockBorder: PdColors.elev,
  codeBlockRadius: 6,
  codeBlockPadding: EdgeInsets.all(16),
  quoteBorderColor: PdColors.border,
  ruleHeight: 3,
  ruleMargin: 24,
);

/// The phone's size, and what it was here.
final _sizes = {PdFontSize.s14_5: _size, PdFontSize.s15: _size, PdFontSize.s15_5: 14.0, PdFontSize.s13: 12.5};

/// macOS sets its own font closer the larger it is, and a web page follows.
/// Flutter does not: these are the differences, measured in WebKit.
const _tracking = [
  (11.0, .064), (12.0, 0.0), (12.5, -.036), (13.0, -.075), (13.5, -.111), (14.5, -.189), (15.0, -.232), //
  (16.875, -.407),
];

double _spacing(double size) {
  // With the font for titles.
  if (size >= 20) return lerpDouble(.41, .357, ((size - 20.25) / 6.75).clamp(0, 1))!;
  var (from, a) = _tracking.first;
  for (final (to, b) in _tracking) {
    if (size <= to) return to == from ? b : lerpDouble(a, b, ((size - from) / (to - from)).clamp(0, 1))!;
    (from, a) = (to, b);
  }
  return a;
}

/// `ui-monospace` of a web page: SF Mono, which has no name of its own here.
const _mono = '.AppleSystemUIFontMonospaced';

TextStyle _text(TextStyle s) {
  final was = s.fontSize!, code = s.fontFamily == PdFonts.mono || s.fontFamily == _mono;
  if (code) return s.copyWith(fontFamily: _mono, fontSize: was == PdFontSize.s13 ? 12 : was);
  final size = _sizes[was] ?? was;
  return s.copyWith(
    fontFamily: size >= 20 ? 'CupertinoSystemDisplay' : PdFonts.sans,
    fontSize: size,
    letterSpacing: _spacing(size),
    height: switch (s.height) {
      PdLineHeight.chat => _line,
      // One line of the message field stays as high as it was.
      final h? when was == PdFontSize.s15 => h * was / size,
      final h => h,
    },
  );
}

/// Signs that the system font has too, in one colour: followed by U+FE0F they
/// are meant as emoji (⚠️ ▶️). Not those that are a part of a longer one.
final _emoji = RegExp('(?<!\u200D)[\u00A9\u00AE\u203C-\u3299]\uFE0F(?!\u200D)');

List<TextSpan>? _words(String words, TextStyle style, GestureRecognizer? tap) {
  if (!words.contains('\uFE0F')) return null;
  final out = <TextSpan>[];
  var at = 0;
  void add(int to, TextStyle s) {
    if (to > at) out.add(TextSpan(text: words.substring(at, to), style: s, recognizer: tap));
    at = to;
  }

  for (final m in _emoji.allMatches(words)) {
    add(m.start, style);
    add(m.end, style.copyWith(fontFamily: 'Apple Color Emoji', letterSpacing: 0));
  }
  if (out.isEmpty) return null;
  add(words.length, style);
  return out;
}
