// Commands that open Settings.

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../state/commands.dart';

void registerSettingsCommands(Commands all) {
  all
    ..add(
      Command(
        'app.settings',
        'Settings…',
        group: 'Playdown',
        shortcut: const SingleActivator(LogicalKeyboardKey.comma, meta: true),
        run: (c) => c.windows.openSettings(),
      ),
    )
    ..add(
      Command('help.shortcuts', 'Keyboard shortcuts', group: 'Help', run: (c) => c.windows.openSettings('Shortcuts')),
    )
    ..add(Command('agent.setup', 'Agent setup…', group: 'Session', run: (c) => c.windows.openSettings('Agent setup')));
}
