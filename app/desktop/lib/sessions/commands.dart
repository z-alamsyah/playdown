// Commands for agents and sessions.

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../state/commands.dart';
import '../state/window.dart';
import 'actions.dart';
import 'next.dart';
import 'sessions.dart';

void registerSessionsCommands(Commands all) {
  bool hasChat(CommandContext c) => c.state.session != null;
  bool hasAny(CommandContext c) => c.sessions.state.isNotEmpty || c.terminals.state.isNotEmpty;
  all
    ..add(
      Command(
        'session.next',
        'Next session',
        group: 'Go',
        shortcut: const SingleActivator(LogicalKeyboardKey.arrowDown, meta: true, alt: true),
        enabled: hasAny,
        run: (c) => stepSession(c, 1),
      ),
    )
    ..add(
      Command(
        'session.previous',
        'Previous session',
        group: 'Go',
        shortcut: const SingleActivator(LogicalKeyboardKey.arrowUp, meta: true, alt: true),
        enabled: hasAny,
        run: (c) => stepSession(c, -1),
      ),
    )
    ..add(
      Command(
        'agent.new',
        'New agent',
        group: 'Session',
        shortcut: const SingleActivator(LogicalKeyboardKey.keyN, meta: true),
        run: (c) => openNewAgent(c.window),
      ),
    )
    ..add(
      Command(
        'agent.newInTerminal',
        'New agent in terminal',
        group: 'Session',
        run: (c) => openNewAgent(c.window, inTerminal: true),
      ),
    )
    ..add(Command('session.resume', 'Resume session…', group: 'Session', run: (c) => c.window.show(MainView.sessions)))
    ..add(
      Command(
        'session.rename',
        'Rename…',
        group: 'Session',
        enabled: hasChat,
        run: (c) => renameSession(c.window, c.sessions, c.state.session!),
      ),
    )
    ..add(
      Command(
        'session.end',
        'End session',
        group: 'Session',
        enabled: hasChat,
        run: (c) => endSession(c.deps, c.window, c.state.session!),
      ),
    );
}
