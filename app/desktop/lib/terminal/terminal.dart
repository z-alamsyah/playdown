// Area 2: terminals, in a pane and in the dock. Owner: the chat and terminal
// agent.

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../data/caps.dart';
import '../dialogs/dialogs.dart' show endTerminal;
import '../kit/kit.dart';
import '../state/panes.dart';
import '../state/terminals.dart';
import '../state/window.dart';
import '../state/work.dart';
import 'extras.dart';
import 'screen.dart';

export 'commands.dart';
export 'dock.dart' show Dock;
export 'theme.dart';

/// Terminal [id], in pane [pane], or in the dock when that is null. [boxed]:
/// one of several in a split, with a head and a border.
class TerminalPane extends StatelessWidget {
  const TerminalPane({super.key, required this.id, this.pane, this.boxed = false});

  final String id;
  final int? pane;
  final bool boxed;

  @override
  Widget build(BuildContext context) {
    final screen = context.select((TerminalsCubit c) => c.screen(id));
    final term = context.select((TerminalsCubit c) => c.find(id));
    if (screen == null || term == null) return ColoredBox(color: Ink.terminalBg);
    final extras = TermExtras.of(context), info = extras.info(id), window = context.window;
    return ListenableBuilder(
      listenable: Listenable.merge([extras, info.focus]),
      builder: (context, _) {
        final view = Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            if (boxed) _head(context, extras, term),
            if (_switches(context, info, term))
              Container(
                height: Sz.toolRow,
                padding: const EdgeInsets.symmetric(horizontal: 8),
                alignment: Alignment.centerLeft,
                decoration: BoxDecoration(
                  color: PdColors.bg,
                  border: Border(bottom: BorderSide(color: Ink.line)),
                ),
                child: ShowAs(terminal: true, onPick: (terminal) => terminal ? null : showAsChat(context, id)),
              ),
            Expanded(
              child: _Shown(
                id,
                key: ValueKey(id),
                child: TermScreen(
                  key: ObjectKey(screen),
                  terminal: screen,
                  focusNode: info.focus,
                  finding: info.finding,
                  readOnly: info.end != TermEnd.none || info.usedOn != null,
                  onClear: info.agent ? null : () => context.read<TerminalsCubit>().clear(id),
                  menu: [
                    if (pane == null) ...[
                      MenuItem('Split', onTap: window.splitDock),
                      if (boxed) MenuItem('Unsplit', onTap: window.unsplitDock),
                    ],
                    MenuItem('Close', onTap: () => closeTerminal(context, id)),
                  ],
                ),
              ),
            ),
            _band(context, extras, term) ?? const SizedBox.shrink(),
          ],
        );
        if (!boxed) return ColoredBox(color: Ink.terminalBg, child: view);
        final on = info.focus.hasFocus;
        final box = Container(
          padding: EdgeInsets.all(on ? 2 : 1),
          foregroundDecoration: BoxDecoration(
            border: Border.all(color: on ? context.accent.main : Ink.line, width: on ? 2 : 1),
            borderRadius: BorderRadius.circular(6),
          ),
          decoration: BoxDecoration(color: Ink.terminalBg, borderRadius: BorderRadius.circular(6)),
          clipBehavior: Clip.antiAlias,
          child: view,
        );
        // The one that is used is the one in front.
        return Listener(
          onPointerDown: (_) => window.state.bench.dock.contains(id) ? window.showTerminal(id) : null,
          child: box,
        );
      },
    );
  }

  /// An agent in a pane has the row of a chat; in the dock a line says it.
  bool _switches(BuildContext context, TermInfo i, Term t) =>
      pane != null && !boxed && i.agent && i.end == TermEnd.none && context.can(Cap.chat, t.place.node);

  Widget _head(BuildContext context, TermExtras extras, Term t) {
    final on = extras.info(id).focus.hasFocus;
    return Container(
      height: 28,
      padding: const EdgeInsets.only(left: 10, right: 6),
      decoration: BoxDecoration(
        color: PdColors.low,
        border: Border(bottom: BorderSide(color: Ink.line)),
      ),
      child: Row(
        spacing: 7,
        children: [
          TermGlyph(t),
          Expanded(
            child: Text(
              extras.info(id).agent ? '${t.name} · agent' : t.name,
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: ui(12, w: on ? FontWeight.w600 : FontWeight.w400, color: on ? PdColors.text : Ink.muted),
            ),
          ),
          IconBtn(
            Ic.close,
            'Hide from split',
            size: 13,
            width: 20,
            height: 20,
            onTap: () => context.window.hideFromSplit(id),
          ),
        ],
      ),
    );
  }

  /// What there is to say about it, with what can be done.
  Widget? _band(BuildContext context, TermExtras extras, Term t) {
    final i = extras.info(id), window = context.window;
    void close() => closeTerminal(context, id);
    final another = Btn(
      'New terminal',
      small: true,
      onTap: () {
        window.newTerminal();
        context.read<TerminalsCubit>().end(id);
      },
    );
    final (words, buttons) = switch (i.end) {
      _ when !extras.online(id) => ('Not connected', const <Widget>[]),
      _ when i.usedOn != null => (
        'In use on ${i.usedOn}',
        [Btn('Take over here', small: true, onTap: () => extras.takeOver(id))],
      ),
      TermEnd.exited => ('Process exited', [another, Btn('Close', small: true, onTap: close)]),
      TermEnd.failed => (
        'Exit code ${i.code}',
        [
          if (extras.canRunAgain) Btn('Run again', small: true, onTap: () => extras.runAgain(id)) else another,
          Btn('Close', small: true, onTap: close),
        ],
      ),
      TermEnd.noStart => ('Could not start', [Btn('Try again', small: true, onTap: () => extras.runAgain(id))]),
      TermEnd.none when _switches(context, i, t) => ('', null),
      TermEnd.none when i.agent && context.can(Cap.chat, t.place.node) => (
        'Agent in a terminal',
        [Btn('Show as chat', small: true, onTap: () => showAsChat(context, id))],
      ),
      TermEnd.none => ('', null),
    };
    if (buttons == null) return null;
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 6),
      decoration: BoxDecoration(
        color: PdColors.low,
        border: Border(top: BorderSide(color: Ink.line)),
      ),
      child: Row(
        spacing: 6,
        children: [
          Expanded(
            child: Text(words, style: Tx.row, maxLines: 1, overflow: TextOverflow.ellipsis),
          ),
          ...buttons,
        ],
      ),
    );
  }
}

/// Says that terminal [id] is on the screen, for as long as it is.
class _Shown extends StatefulWidget {
  const _Shown(this.id, {super.key, required this.child});

  final String id;
  final Widget child;

  @override
  State<_Shown> createState() => _ShownState();
}

class _ShownState extends State<_Shown> {
  late final void Function() _hide = context.read<TerminalsCubit>().show(widget.id);

  @override
  void initState() {
    super.initState();
    _hide;
  }

  @override
  void dispose() {
    _hide();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => widget.child;
}

/// Turning, a ring, or a red ✕.
class TermGlyph extends StatelessWidget {
  const TermGlyph(this.term, {super.key});

  final Term term;

  @override
  Widget build(BuildContext context) {
    final s = TermExtras.of(context).glyph(term);
    return s == null ? const PdIcon(Ic.close, size: 12, color: PdColors.danger) : StateGlyph(s);
  }
}

/// Ends a terminal; asks first when a program runs in it.
Future<void> closeTerminal(BuildContext context, String id) => endTerminal(context.deps, context.window, id);

/// The agent of a terminal goes on as a chat, in a pane.
Future<void> showAsChat(BuildContext context, String id) async {
  final terms = context.read<TerminalsCubit>(), sessions = context.read<SessionsCubit>(), window = context.window;
  final place = terms.find(id)?.place;
  if (place == null) return;
  await window.swapTab(TerminalTab(id), () async {
    final ref = await sessions.asChat(id, place);
    terms.end(id);
    return ChatTab(ref);
  }());
}

/// The switch over an agent.
class ShowAs extends StatelessWidget {
  const ShowAs({super.key, required this.terminal, required this.onPick});

  final bool terminal;
  final void Function(bool terminal) onPick;

  @override
  Widget build(BuildContext context) => Seg(
    name: 'Show as',
    small: true,
    items: const [SegItem('Chat'), SegItem('Terminal')],
    index: terminal ? 1 : 0,
    onPick: (i) => onPick(i == 1),
  );
}
