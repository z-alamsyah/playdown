// Terminal commands.

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../dialogs/dialogs.dart' show endTerminal;
import '../files/desk.dart';
import '../state/commands.dart';
import '../state/panes.dart';
import '../state/terminals.dart';
import 'dock.dart';
import 'extras.dart';

/// The terminal with the focus in this window, else the one in front.
String? _front(CommandContext c) {
  final b = c.state.bench, extras = TermExtras.from(c.deps);
  final shown = [
    ?b.dockActive,
    ...b.dockSplit,
    for (final l in c.state.panes.leaves)
      if (l.active case TerminalTab(:final id)) id,
  ].where((id) => c.deps.read<TerminalsCubit>().find(id) != null);
  return shown.where((id) => extras.info(id).focus.hasFocus).firstOrNull ?? shown.firstOrNull;
}

/// The terminal one types in now.
String? typedTerminal(CommandContext c) {
  final front = _front(c);
  return front != null && TermExtras.from(c.deps).info(front).focus.hasFocus ? front : null;
}

/// Shows it and gives it the keyboard.
void focusTerminal(CommandContext c, String id) {
  c.window.showTerminal(id);
  // It may have been hidden until now.
  WidgetsBinding.instance
    ..addPostFrameCallback((_) => TermExtras.from(c.deps).info(id).focus.requestFocus())
    ..scheduleFrame();
}

/// From a terminal to the file in front, and back.
void _terminalOrEditor(CommandContext c) {
  final front = _front(c), place = c.state.place;
  if (typedTerminal(c) != null && place != null) {
    final file = c.state.file;
    if (file == null) return;
    c.window.openTab(FileTab(file));
    return FilesDesk.from(c.files).doc(place, file).editor?.requestFocus();
  }
  front == null ? c.window.newTerminal() : focusTerminal(c, front);
}

void registerTerminalCommands(Commands all) {
  bool hasTerm(CommandContext c) => c.state.bench.dockActive != null;
  void step(CommandContext c, int by) {
    final b = c.state.bench, at = b.dock.indexOf(b.dockActive!);
    c.window.showTerminal(b.dock[(at + by) % b.dock.length]);
  }

  bool any(CommandContext c) => _front(c) != null;
  all
    ..add(
      Command(
        'terminal.focus',
        'Focus terminal or editor',
        group: 'Terminal',
        shortcut: const SingleActivator(LogicalKeyboardKey.keyJ, meta: true),
        enabled: (c) => c.state.place != null,
        run: _terminalOrEditor,
      ),
    )
    ..add(
      Command(
        'terminal.switchPane',
        'Switch pane',
        group: 'Terminal',
        shortcut: const SingleActivator(LogicalKeyboardKey.keyJ, meta: true, alt: true),
        enabled: (c) => c.state.bench.dockSplit.isNotEmpty,
        run: (c) {
          final all = c.state.bench.dockSplit, extras = TermExtras.from(c.deps);
          final at = all.indexWhere((id) => extras.info(id).focus.hasFocus);
          focusTerminal(c, at < 0 ? c.state.bench.dockActive! : all[(at + 1) % all.length]);
        },
      ),
    )
    ..add(
      Command(
        'terminal.find',
        'Find in terminal',
        group: 'Terminal',
        enabled: any,
        run: (c) => TermExtras.from(c.deps).info(_front(c)!).finding.value = true,
      ),
    )
    ..add(
      Command(
        'terminal.clear',
        'Clear terminal',
        group: 'Terminal',
        enabled: any,
        run: (c) => c.deps.read<TerminalsCubit>().clear(_front(c)!),
      ),
    )
    ..add(
      Command(
        'terminal.rename',
        'Rename terminal…',
        group: 'Terminal',
        enabled: hasTerm,
        run: (c) {
          c.window.showTerminal(c.state.bench.dockActive!);
          Dock.renaming.value = c.state.bench.dockActive;
        },
      ),
    )
    ..add(
      Command(
        'terminal.new',
        'New terminal',
        group: 'Terminal',
        shortcut: const SingleActivator(LogicalKeyboardKey.keyT, meta: true),
        enabled: (c) => c.state.place != null,
        run: (c) => c.window.newTerminal(),
      ),
    )
    ..add(Command('terminal.split', 'Split', group: 'Terminal', enabled: hasTerm, run: (c) => c.window.splitDock()))
    ..add(
      Command(
        'terminal.unsplit',
        'Unsplit',
        group: 'Terminal',
        shortcut: const SingleActivator(LogicalKeyboardKey.backslash, meta: true, shift: true),
        enabled: (c) => c.state.bench.dockSplit.isNotEmpty,
        run: (c) => c.window.unsplitDock(),
      ),
    )
    ..add(Command('terminal.next', 'Next terminal', group: 'Terminal', enabled: hasTerm, run: (c) => step(c, 1)))
    ..add(
      Command('terminal.previous', 'Previous terminal', group: 'Terminal', enabled: hasTerm, run: (c) => step(c, -1)),
    )
    ..add(
      Command(
        'terminal.kill',
        'Kill terminal',
        group: 'Terminal',
        enabled: hasTerm,
        run: (c) => endTerminal(c.deps, c.window, _front(c)!),
      ),
    );
}
