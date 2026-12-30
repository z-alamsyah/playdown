// Colours of the desktop. The phone's PdColors are the base; here are only
// the few the desktop adds (--line, --pit, --dim, …) and the four it draws
// differently in light, for contrast on tinted rows (design: O2-Light,
// o2a.css "light theme").
//
// The chat keeps the phone's own values: use Ink only outside the chat.
// These are getters, so read them in build (not in a const or a static).

import 'dart:ui' show Color, Brightness;

import 'package:playdown_mobile/app/theme/tokens.dart';
import 'package:playdown_mobile/features/settings/theme/palettes.dart';
import 'package:playdown_mobile/features/settings/theme/themed_color.dart';

export 'package:playdown_mobile/app/theme/tokens.dart' show PdColors;

abstract final class Ink {
  static PdThemeName get theme => switch (PdPaletteRuntime.current) {
    final PdPalette p => p.name,
    _ => PdThemeName.dark,
  };
  static bool get isLight => theme == PdThemeName.light;
  static Brightness get brightness => isLight ? Brightness.light : Brightness.dark;

  // The design has no dimmed board of the shell: its dimmed --line, --pit and
  // --dim are the dark ones moved by the same steps from the dimmed palette.
  static Color _by(int dark, int dimmed, int light) => Color(switch (theme) {
    PdThemeName.dark => dark,
    PdThemeName.dimmed => dimmed,
    PdThemeName.light => light,
  });

  /// --line: hairlines between areas.
  static Color get line => _by(0xFF232931, 0xFF373E47, 0xFFD8DEE4);

  /// --pit: sunken fields, segmented controls, the gaps of the right column.
  static Color get pit => _by(0xFF090C11, 0xFF1C2128, 0xFFEEF1F4);

  /// --dim: line numbers, disabled menu rows.
  static Color get dim => _by(0xFF7D8590, 0xFF768390, 0xFF59636E);

  /// The line under the title bar.
  static Color get barLine => _by(0xFF05070A, 0xFF1C2128, 0xFFD0D7DE);

  static Color get muted => isLight ? const Color(0xFF57606A) : PdColors.muted;
  static Color get warn => isLight ? const Color(0xFF855A00) : PdColors.warn;
  static Color get terminalBg => isLight ? const Color(0xFFFFFFFF) : PdColors.terminalBg;
  static Color get terminalText => isLight ? const Color(0xFF1F2328) : PdColors.terminalText;

  /// Numbers in code, links in terminals (--code-num).
  static const Color codeNumber = PdThemeColor(PdTone.diffHunk, 0xFF79C0FF);

  /// Red words on buttons and rows (--bad).
  static const Color bad = PdThemeColor(PdTone.bad, 0xFFFF7B72);

  /// The picked part of a segmented control: ring and shadow.
  static Color get segRing => _by(0x12FFFFFF, 0x12FFFFFF, 0x261F2328);
  static Color get segShadow => _by(0x80000000, 0x59000000, 0x1F1F2328);

  /// Under popovers, menus and dialogs.
  static Color get popShadow => _by(0xB3000000, 0x8C000000, 0x331F2328);

  /// Behind a dialog.
  static Color get scrim => _by(0xC204060A, 0xA61C2128, 0x591F2328);

  /// Where a dragged tab will land (.drop).
  static Color get dropFill => PdColors.primary.withValues(alpha: .18);
  static Color get hover => _by(0x0DFFFFFF, 0x0DFFFFFF, 0x0D1F2328);
}
