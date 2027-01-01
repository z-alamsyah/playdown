// Folder and app commands.

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../state/commands.dart';
import 'dialogs.dart';

void registerDialogsCommands(Commands all) {
  all
    ..add(
      Command(
        'place.open',
        'Open folder…',
        group: 'File',
        shortcut: const SingleActivator(LogicalKeyboardKey.keyO, meta: true),
        // Again while the folders are shown: any folder of a computer.
        run: (c) => c.state.popup?.id == 'place' ? openFolderDialog(c.window, c.deps) : openPlaceSwitcher(c.window),
      ),
    )
    ..add(
      Command(
        'app.quit',
        'Quit Playdown',
        group: 'Playdown',
        shortcut: const SingleActivator(LogicalKeyboardKey.keyQ, meta: true),
        run: requestQuit,
      ),
    );
}
