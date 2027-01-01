// Text of the desktop: the system font at 13/18, Menlo for code. Everything
// outside the chat uses these; the chat brings its own styles.

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/theme/tokens.dart';

import 'colors.dart';

/// UI text. [line] is the line height in pixels, as in the CSS.
TextStyle ui(double size, {FontWeight w = FontWeight.w400, Color? color, double? line, double spacing = 0}) =>
    TextStyle(
      inherit: false,
      fontFamily: PdFonts.sans,
      fontFamilyFallback: PdFonts.sansFallback,
      fontSize: size,
      fontWeight: w,
      color: color ?? PdColors.text,
      height: (line ?? 18) / size,
      leadingDistribution: TextLeadingDistribution.even,
      letterSpacing: spacing,
      fontFeatures: const [FontFeature.tabularFigures()],
      decoration: TextDecoration.none,
      textBaseline: TextBaseline.alphabetic,
    );

/// Code, paths and terminal text.
TextStyle mono(double size, {FontWeight w = FontWeight.w400, Color? color, double? line, double spacing = 0}) =>
    TextStyle(
      inherit: false,
      fontFamily: PdFonts.mono,
      fontFamilyFallback: PdFonts.monoFallback,
      fontSize: size,
      fontWeight: w,
      color: color ?? PdColors.text,
      height: (line ?? 18) / size,
      leadingDistribution: TextLeadingDistribution.even,
      letterSpacing: spacing,
      decoration: TextDecoration.none,
      textBaseline: TextBaseline.alphabetic,
    );

/// The styles used in many places, by what they are for.
abstract final class Tx {
  static TextStyle get body => ui(13);
  static TextStyle get bodyMuted => ui(13, color: Ink.muted);
  static TextStyle get strong => ui(13, w: FontWeight.w600);

  /// Rows, fields, buttons.
  static TextStyle get row => ui(12.5);
  static TextStyle get rowMuted => ui(12.5, color: Ink.muted);
  static TextStyle get small => ui(12, line: 16, color: Ink.muted);
  static TextStyle get tiny => ui(11.5, line: 16, color: Ink.muted);

  /// "NEEDS YOU 2" (.gl).
  static TextStyle get caps => ui(11, w: FontWeight.w600, line: 16, color: Ink.muted, spacing: .7);

  /// Titles of dialogs and popovers.
  static TextStyle get title => ui(14, w: FontWeight.w600, line: 19);

  /// The title of a page (Sessions, Mac mini).
  static TextStyle get page => ui(18, w: FontWeight.w600, line: 24, spacing: -.1);

  /// The big thin numbers of the meters.
  static TextStyle get number => ui(22, w: FontWeight.w300, line: 26, spacing: -.3);

  static TextStyle get code => mono(12);
  static TextStyle get codeSmall => mono(11.5, line: 16);
}
