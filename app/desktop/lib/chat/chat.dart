// Area 2: a chat in a pane. Owner: the chat and terminal agent.

import 'dart:async';

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';
import 'package:playdown_mobile/data/cubits.dart' show ChatViewCubit;

import '../data/models.dart';
import '../kit/kit.dart';
import '../state/panes.dart';
import '../state/window.dart';
import '../state/work.dart';
import 'agent_terminal.dart';
import 'find.dart';
import 'history.dart';
import 'phone_chat.dart';

export 'commands.dart';

/// The chat of [session] in pane [pane]: the tool row, and under it the
/// phone's own chat, never redrawn. Its switches are in
/// WindowState.chatView(session).
class ChatPane extends StatefulWidget {
  const ChatPane({super.key, required this.session, required this.pane});

  final SessionRef session;
  final int pane;

  @override
  State<ChatPane> createState() => _ChatPaneState();
}

class _ChatPaneState extends State<ChatPane> {
  final _query = TextEditingController(), _focus = FocusNode();

  /// The hit one is at; null: the newest one.
  int? _at;

  late final _sessions = context.read<SessionsCubit>();
  void Function() _unfollow = () {};

  @override
  void initState() {
    super.initState();
    _follow();
  }

  @override
  void didUpdateWidget(ChatPane old) {
    super.didUpdateWidget(old);
    if (old.session == widget.session) return;
    _unfollow();
    _follow();
  }

  /// The engine hears which messages wait.
  void _follow() {
    final ref = widget.session, chat = context.read<ChatViewCubit>(ref.chat);
    _sessions.waits(ref, chat.state.sends);
    final sub = chat.stream.listen((v) => _sessions.waits(ref, v.sends));
    _unfollow = () {
      unawaited(sub.cancel());
      _sessions.waits(ref, null);
    };
  }

  @override
  void dispose() {
    _unfollow();
    _query.dispose();
    _focus.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final ref = widget.session, view = context.win((w) => w.chatView(ref));
    final looking = view.find && !view.asTerminal;
    final pattern = looking ? chatPattern(_query.text) : null;
    final hits = pattern == null ? const <ChatHit>[] : chatHits(context.watch<ChatViewCubit>(ref.chat).state, pattern);
    final at = hits.isEmpty ? -1 : (_at ?? hits.length - 1).clamp(0, hits.length - 1);
    void close() {
      context.window.changeChat(ref, (v) => v.copyWith(find: false));
      _focus.unfocus();
    }

    return ColoredBox(
      color: view.asTerminal ? Ink.terminalBg : PdColors.bg,
      child: Column(
        children: [
          _ToolRow(ref, view),
          if (looking)
            ChatFindBar(
              query: _query,
              focusNode: _focus,
              at: at + 1,
              count: hits.length,
              onLook: (_) => setState(() => _at = null),
              onStep: (by) {
                // A click on the arrows leaves the caret in the field.
                _focus.requestFocus();
                if (hits.isNotEmpty) setState(() => _at = (at + by) % hits.length);
              },
              onClose: close,
            ),
          Expanded(
            child: view.asTerminal
                ? AgentTerminal(ref, key: ValueKey(ref))
                : PhoneChat(ref, pattern: pattern, hit: at < 0 ? null : hits[at]),
          ),
        ],
      ),
    );
  }
}

class _ToolRow extends StatelessWidget {
  const _ToolRow(this.session, this.view);

  final SessionRef session;
  final ChatView view;

  @override
  Widget build(BuildContext context) {
    final window = context.window;
    final details = context.win((w) => w.details == session && w.right);
    final history = context.win((w) => w.popup?.id == 'history' ? w.popup?.anchor : null);
    return LayoutBuilder(
      builder: (context, box) {
        final bare = box.maxWidth < 370;
        return Container(
          height: Sz.toolRow,
          padding: const EdgeInsets.symmetric(horizontal: 8),
          decoration: BoxDecoration(
            color: PdColors.bg,
            border: Border(bottom: BorderSide(color: Ink.line)),
          ),
          child: Row(
            children: [
              // In a sliver of a pane the command 'Show as terminal' is left.
              if (box.maxWidth >= 232)
                Seg(
                  name: 'Show as',
                  small: true,
                  items: const [SegItem('Chat'), SegItem('Terminal')],
                  index: view.asTerminal ? 1 : 0,
                  onPick: (i) => showAsTerminal(
                    context.read<SessionsCubit>(),
                    window,
                    context.read<SessionsCubit>().find(session),
                    i == 1,
                  ),
                ),
              const Spacer(),
              ToolBtn(
                'Find',
                Ic.search,
                bare: bare,
                keys: '⌘F',
                on: view.find,
                onTap: () => window.changeChat(session, (v) => v.copyWith(find: !v.find)),
              ),
              Anchor(
                historyAnchor(session),
                child: ToolBtn(
                  'History',
                  Ic.history,
                  bare: bare,
                  on: history != null && history == window.anchorOf(historyAnchor(session)),
                  onTap: () {
                    final place = context.read<SessionsCubit>().find(session)?.place;
                    if (place != null) openHistory(window, session, place);
                  },
                ),
              ),
              // The terminal has no more to tell than what it shows.
              if (!view.asTerminal)
                ToolBtn('Details', Ic.chart, bare: bare, on: details, onTap: () => window.showDetails(session)),
            ],
          ),
        );
      },
    );
  }
}

/// Between the chat and the agent's own terminal. Not in the middle of a turn.
Future<void> showAsTerminal(SessionsCubit sessions, WindowCubit window, Session? s, bool terminal) async {
  if (s == null || window.state.chatView(s.ref).asTerminal == terminal) return;
  if (s.state == SessionState.work) {
    return window.toast('Claude is working. Stop it first to switch to ${terminal ? 'Terminal' : 'Chat'}.', bad: true);
  }
  final id = terminal ? await window.orSay(sessions.asTerminal(s.ref)) : null;
  if (id != null) return window.openTab(TerminalTab(id));
  window.changeChat(s.ref, (v) => v.copyWith(asTerminal: terminal, find: false));
}
