// All commands, area by area. Adding one happens in the area's own file.

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../activity/activity.dart';
import '../chat/chat.dart';
import '../devices/devices.dart';
import '../dialogs/dialogs.dart';
import '../files/files.dart';
import '../sessions/sessions.dart';
import '../settings/settings.dart';
import '../shell/commands.dart';
import '../state/commands.dart';
import '../state/window.dart';
import '../terminal/terminal.dart';
import '../voice/voice.dart';
import 'commands.dart';
import 'window_commands.dart';

Commands allCommands() {
  final all = Commands();
  registerShellCommands(all);
  registerFilesCommands(all);
  registerChatCommands(all);
  registerVoiceCommands(all);
  registerTerminalCommands(all);
  registerSessionsCommands(all);
  registerActivityCommands(all);
  registerDevicesCommands(all);
  registerSettingsCommands(all);
  registerDialogsCommands(all);
  registerGoCommands(all);
  registerWindowCommands(all);
  return all;
}

/// This area's own: the ways into the palette.
void registerGoCommands(Commands all) {
  void go(
    String id,
    String title,
    PaletteMode mode,
    SingleActivator keys, [
    bool Function(CommandContext c)? enabled,
  ]) => all.add(
    Command(id, title, group: 'Go', shortcut: keys, enabled: enabled, run: (c) => openPalette(c.window, mode)),
  );

  go('go.search', 'Search everything', PaletteMode.all, const SingleActivator(LogicalKeyboardKey.keyK, meta: true));
  go(
    'go.file',
    'Go to file',
    PaletteMode.files,
    const SingleActivator(LogicalKeyboardKey.keyP, meta: true),
    (c) => c.state.place != null,
  );
  go(
    'go.command',
    'Commands…',
    PaletteMode.commands,
    const SingleActivator(LogicalKeyboardKey.keyP, meta: true, shift: true),
  );
  go(
    'go.line',
    'Go to line…',
    PaletteMode.line,
    const SingleActivator(LogicalKeyboardKey.keyG, meta: true),
    (c) => c.state.view == MainView.work && c.state.file != null,
  );
}
