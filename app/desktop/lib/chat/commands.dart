// Commands over the chat in front.

import '../state/commands.dart';
import 'chat.dart' show showAsTerminal;

void registerChatCommands(Commands all) {
  bool hasChat(CommandContext c) => c.state.session != null;
  all
    ..add(
      Command(
        'chat.asTerminal',
        'Show as terminal',
        group: 'Session',
        enabled: hasChat,
        checked: (c) => hasChat(c) && c.state.chatView(c.state.session!).asTerminal,
        run: (c) {
          final ref = c.state.session!;
          showAsTerminal(c.sessions, c.window, c.sessions.find(ref), !c.state.chatView(ref).asTerminal);
        },
      ),
    )
    ..add(
      Command(
        'chat.details',
        'Details',
        group: 'Session',
        enabled: hasChat,
        checked: (c) => c.state.details != null,
        run: (c) => c.window.showDetails(c.state.session),
      ),
    );
}
