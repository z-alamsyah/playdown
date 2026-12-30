// All commands, area by area. Adding one happens in the area's own file.

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../activity/activity.dart';
import '../data/caps.dart';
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

/// What the engine has to have for a command. The others work with any.
const _needs = {
  'file.new': Cap.files,
  'file.newFolder': Cap.files,
  'file.save': Cap.files,
  'file.outline': Cap.files,
  'file.preview': Cap.files,
  'file.annotate': Cap.files,
  'edit.findInFiles': Cap.files,
  'edit.formatJson': Cap.files,
  'edit.minifyJson': Cap.files,
  'view.left': Cap.files,
  'go.file': Cap.files,
  'go.line': Cap.files,
  'agent.newInTerminal': Cap.chat,
  'session.resume': Cap.chat,
  'chat.asTerminal': Cap.chat,
  'chat.history': Cap.chat,
  'agent.skills': Cap.chat,
  'agent.setup': Cap.setup,
  'chat.voice': Cap.voice,
  'app.awake': Cap.awake,
  'app.updates': Cap.update,
};

Commands allCommands([Caps? caps]) {
  final all = Commands(caps, _needs);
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
  assert(_needs.keys.every((id) => all.find(id) != null), 'a command is called otherwise');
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
