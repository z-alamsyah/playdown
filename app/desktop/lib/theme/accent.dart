// The colour of the app (Settings, General): everything is drawn in it that is
// blue as long as none is picked. Not links in a chat, marks of what an agent does,
// charts and the colours of a terminal: there the blue means something.

import 'dart:math';

import 'package:flutter/widgets.dart';

import 'colors.dart';

/// Name, in the dark themes, in the light one. The index is what is kept: add
/// new ones at the end.
const _colours = [
  ('Blue', 0xFF58A6FF, 0xFF0969DA),
  ('Orange', 0xFFDB8543, 0xFFB35900),
  ('Green', 0xFF3FB950, 0xFF1A7F37),
  ('Red', 0xFFF85149, 0xFFCF222E),
  ('Grey', 0xFF8D96A0, 0xFF59636E),
  ('Teal', 0xFF2DD4BF, 0xFF0F766E),
  ('Purple', 0xFFA371F7, 0xFF8250DF),
  ('Pink', 0xFFF778BA, 0xFFBF3989),
];

/// Black or white, whichever is easier to read on [ground].
Color readableOn(Color ground) {
  final l = ground.computeLuminance();
  return 1.05 / (l + .05) >= (l + .05) / .05 ? const Color(0xFFFFFFFF) : const Color(0xFF000000);
}

/// How far apart two colours are to the eye, 1 to 21.
double contrast(Color a, Color b) {
  final x = a.computeLuminance(), y = b.computeLuminance();
  return (max(x, y) + .05) / (min(x, y) + .05);
}

@immutable
class Accent {
  const Accent._(this.index, this.main, this.onMain, this.soft, this.box, this.onSoft);

  /// Of the theme that is shown now.
  factory Accent(int index) {
    if (index <= 0 || index >= _colours.length) {
      return const Accent._(0, PdColors.primary, PdColors.onPrimary, PdColors.sc, PdColors.pc, PdColors.onPc);
    }
    final main = Color(Ink.isLight ? _colours[index].$3 : _colours[index].$2);
    Color mix(double part, Color on) => Color.lerp(on, main, part)!;
    // As the palettes make theirs of the blue.
    return Accent._(
      index,
      main,
      readableOn(main),
      mix(.14, PdColors.elev),
      mix(.24, PdColors.bg),
      mix(.45, PdColors.text),
    );
  }

  static List<(String, Color)> get all => [for (final (i, c) in _colours.indexed) (c.$1, Accent(i).main)];

  static Accent of(BuildContext context) =>
      context.dependOnInheritedWidgetOfExactType<AccentScope>()?.accent ?? Accent(0);

  final int index;

  /// Of a filled button, a border, a word to click; and what is written on it.
  final Color main, onMain;

  /// Behind what is picked, a little stronger with a border around it, and the
  /// words and icons on both.
  final Color soft, box, onSoft;

  /// The ground of the status bar, for white words: the deeper of the two.
  Color get bar => Color(_colours[index].$3);

  Color get halo => main.withValues(alpha: .25);

  /// Where a dragged tab will land.
  Color get drop => main.withValues(alpha: .18);

  @override
  bool operator ==(Object other) => other is Accent && other.index == index && other.main == main && other.soft == soft;
  @override
  int get hashCode => Object.hash(index, main, soft);
}

/// Above everything in a window.
class AccentScope extends InheritedWidget {
  const AccentScope({super.key, required this.accent, required super.child});

  final Accent accent;

  @override
  bool updateShouldNotify(AccentScope old) => old.accent != accent;
}

extension AccentOf on BuildContext {
  /// Only in build.
  Accent get accent => Accent.of(this);
}
