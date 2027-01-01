// Dark, dim, light, or by time of day. One palette for the whole app: all
// windows follow it, the phone's chat included.

import 'dart:async';

import 'package:flutter/widgets.dart';
import 'package:material_ui/material_ui.dart' show ThemeData;
import 'package:playdown_mobile/app/di/di.dart';
import 'package:playdown_mobile/features/settings/theme/appearance.dart' show autoThemeRecheck;
import 'package:playdown_mobile/features/settings/theme/palettes.dart';
import 'package:playdown_mobile/features/settings/theme/refresh.dart';
import 'package:playdown_mobile/features/settings/theme/schedule.dart' show themeForTime;
import 'package:playdown_mobile/features/settings/theme/theme_data.dart';
import 'package:playdown_mobile/features/settings/theme/themed_color.dart';

import '../state/settings.dart';

export 'accent.dart';
export 'colors.dart';
export 'metrics.dart';
export 'text.dart';

/// What Auto shows now: by time of day, with the phone's schedule.
class AutoThemeCubit extends AppCubit<PdThemeName> {
  AutoThemeCubit() : super(themeForTime(DateTime.now())) {
    final t = Timer.periodic(autoThemeRecheck, (_) => emit(themeForTime(DateTime.now())));
    onClose(t.cancel);
  }
}

/// The palette everything draws with.
class PaletteCubit extends ComputedCubit<PdPalette> {
  PaletteCubit(Deps deps)
    : super(
        deps,
        (deps) => switch (deps.select((SettingsCubit c) => c.get(Settings.theme))) {
          ThemePick.dark => PdPalettes.dark,
          ThemePick.dimmed => PdPalettes.dimmed,
          ThemePick.light => PdPalettes.light,
          ThemePick.auto => PdPalettes.of(deps.watch<AutoThemeCubit>().state),
        },
      );
}

/// Puts the palette where PdColors and Ink read it, above all windows.
class PaletteHost extends StatefulWidget {
  const PaletteHost({super.key, required this.child});

  final Widget child;

  /// The Material theme (the phone's) for a window's MaterialApp.
  /// with the colour [accent] of the window.
  static ThemeData themeOf(BuildContext context, Color accent) {
    final palette = context.watch<PaletteCubit>().state, theme = buildPdThemeFor(palette);
    return theme.copyWith(
      textSelectionTheme: theme.textSelectionTheme.copyWith(
        // The phone's (12%) is hardly seen on a large screen.
        selectionColor: accent.withValues(alpha: palette.name == PdThemeName.light ? .30 : .42),
      ),
    );
  }

  @override
  State<PaletteHost> createState() => _PaletteHostState();
}

class _PaletteHostState extends State<PaletteHost> with Listens {
  @override
  void initState() {
    super.initState();
    _apply(context.read<PaletteCubit>().state);
    listen((PaletteCubit c) => c.state, (_, p) {
      if (_apply(p)) refreshThemedColors();
    });
  }

  // Dark is built into the colours: no palette at all then.
  bool _apply(PdPalette p) => PdPaletteRuntime.apply(identical(p, PdPalettes.dark) ? null : p);

  @override
  void dispose() {
    PdPaletteRuntime.apply(null);
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => widget.child;
}

void registerTheme(Deps deps) {
  // Its timer runs only while Auto is picked.
  deps.lazy<AutoThemeCubit>((_) => AutoThemeCubit(), temporary: true);
  deps.lazy<PaletteCubit>(PaletteCubit.new);
}
