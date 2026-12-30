// Commands over the chat in front.

import '../state/commands.dart';
import 'chat.dart' show showAsTerminal;
import 'history.dart';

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
        'chat.history',
        'History',
        group: 'Session',
        enabled: hasChat,
        checked: (c) => c.state.popup?.id == 'history',
        run: (c) {
          final ref = c.state.session!, place = c.sessions.find(ref)?.place;
          if (place != null) openHistory(c.window, ref, place);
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
