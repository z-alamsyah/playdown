// The colours of a terminal.

import 'package:flutter/widgets.dart';
import 'package:xterm/xterm.dart' show TerminalTheme;

import '../kit/kit.dart';

/// The colours of the app, not the usual sixteen; the caret and what is
/// selected in [accent].
TerminalTheme terminalTheme(Color accent) => TerminalTheme(
  cursor: accent,
  selection: accent.withValues(alpha: .3),
  foreground: Ink.terminalText,
  background: Ink.terminalBg,
  black: const Color(0xFF484F58),
  red: Ink.bad,
  green: PdColors.ok,
  yellow: Ink.warn,
  blue: PdColors.primary,
  magenta: PdColors.codeFunction,
  cyan: Ink.codeNumber,
  white: Ink.terminalText,
  brightBlack: Ink.muted,
  brightRed: Ink.bad,
  brightGreen: PdColors.ok,
  brightYellow: Ink.warn,
  brightBlue: Ink.codeNumber,
  brightMagenta: PdColors.codeFunction,
  brightCyan: Ink.codeNumber,
  brightWhite: PdColors.text,
  searchHitBackground: Ink.warn,
  searchHitBackgroundCurrent: PdColors.primary,
  searchHitForeground: PdColors.bg,
);
