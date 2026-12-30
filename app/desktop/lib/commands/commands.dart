// Area 5: the Mac's menu bar, the palette, the shortcuts. Owner: the commands
// and dialogs agent. The registry itself is in lib/state/commands.dart; every
// area writes its own commands in its own folder.

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../data/caps.dart';
import '../data/models.dart';
import '../state/window.dart';
import 'palette.dart';

export 'menu_bar.dart';
export 'palette.dart' show CommandPalette;
export 'registration.dart';
export 'shortcuts.dart';

enum PaletteMode {
  /// Files, sessions and commands (⌘K)
  all,
  files,
  commands,

  /// Go to a line of the file in front.
  line,

  /// Skills, agents and commands of Claude Code.
  skills,

  /// Conversations that have ended.
  past,
}

/// In the search field.
String searchHint(BuildContext context) => context.can(Cap.files, context.win((w) => w.place?.node))
    ? 'Search files, sessions, commands'
    : 'Search sessions, commands';

/// Opens the palette over the window.
void openPalette(WindowCubit window, [PaletteMode mode = PaletteMode.all]) => window.open(
  Popup(
    'palette ${mode.name}',
    dim: mode != PaletteMode.line,
    anchor: window.anchorOf('search'),
    (_) => CommandPalette(mode: mode),
  ),
);

/// All past sessions, or those of [where], to search and go on with.
void openPastSessions(WindowCubit window, {bool Function(HistoryEntry)? where, String words = ''}) => window.open(
  Popup('palette past', dim: true, (_) => CommandPalette(mode: PaletteMode.past, where: where, words: words)),
);

/// On the clipboard, and says so.
void copyWords(WindowCubit window, String text) {
  Clipboard.setData(ClipboardData(text: text));
  window.toast('Copied $text');
}
