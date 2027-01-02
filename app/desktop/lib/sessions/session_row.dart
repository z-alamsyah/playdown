// One session as a wide row: what, where, in which window, what it does now.

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../data/models.dart';
import '../kit/kit.dart';
import '../state/window.dart';
import '../state/windows.dart';
import '../state/work.dart';
import 'actions.dart';

class SessionRow extends StatelessWidget {
  const SessionRow(this.session, {super.key, required this.selected, required this.onSelect});

  final Session session;
  final bool selected;
  final VoidCallback onSelect;

  /// 'This window', 'Window 2', or nothing.
  String _windowOf(BuildContext context) {
    final here = context.windowId, windows = context.watch<WindowsCubit>().state;
    var found = '';
    for (final w in windows.work) {
      final shows = context.select((WindowCubit c) => showsSession(c.state, session), w.id);
      if (shows && w.id == here) return 'This window';
      if (shows && found.isEmpty) found = 'Window ${windows.numberOf(w.id)}';
    }
    return found;
  }

  @override
  Widget build(BuildContext context) {
    final s = session, asks = s.state == SessionState.ask;
    final win = _windowOf(context), place = placeText(context, s.place);
    return Container(
      margin: const EdgeInsets.only(bottom: 4),
      decoration: BoxDecoration(
        color: asks ? PdColors.warnC : (selected ? context.accent.soft : PdColors.elev),
        borderRadius: BorderRadius.circular(6),
      ),
      child: LayoutBuilder(
        builder: (context, box) {
          final wide = box.maxWidth > 610, middle = box.maxWidth > 470;
          final acts = selected && !asks;
          // The buttons need the room.
          final age = !acts || box.maxWidth >= 440;
          final row = Tap(
            onTap: onSelect,
            onDouble: () => context.window.openSession(s.ref),
            onSecondary: (at) {
              onSelect();
              showMenuAt(context, at, sessionMenu(context, s));
            },
            selected: selected,
            builder: (context, t) => Container(
              height: 42,
              padding: const EdgeInsets.symmetric(horizontal: 14),
              decoration: t.hovered && !selected
                  ? BoxDecoration(color: Ink.hover, borderRadius: BorderRadius.circular(6))
                  : null,
              child: Row(
                spacing: 12,
                children: [
                  StateGlyph(s.state),
                  Expanded(child: _what(s)),
                  // The same columns as in a PastRow.
                  if (acts)
                    const SizedBox(width: _buttons)
                  else ...[
                    if (middle) SizedBox(width: 156, child: PlaceLine(place)),
                    if (wide) SizedBox(width: 100, child: win.isEmpty ? null : _WindowMark(win)),
                  ],
                  if (age)
                    SizedBox(
                      width: ageRoom,
                      child: Text(
                        s.age,
                        style: ui(12, color: Ink.muted),
                        textAlign: TextAlign.right,
                      ),
                    ),
                  const SizedBox(width: endRoom),
                ],
              ),
            ),
          );
          return Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              // The buttons lie over the row, not in it: a button in a button
              // is one thing for a screen reader.
              Stack(
                children: [
                  row,
                  Positioned(
                    right: 14,
                    top: 10,
                    width: endRoom,
                    child: Btn('End', small: true, kind: BtnKind.danger, tip: 'End session', onTap: () => _end(context)),
                  ),
                  if (acts)
                    Positioned(
                      right: 14 + endRoom + 12 + (age ? ageRoom + 12 : 0),
                      top: 10,
                      child: Row(
                        spacing: 6,
                        children: [
                          Btn('Open here', small: true, onTap: () => context.window.openSession(s.ref)),
                          Btn('New window', small: true, onTap: () => openInNewWindow(context.deps, s.ref)),
                        ],
                      ),
                    ),
                ],
              ),
              if (asks && s.ask != null) _Question(s),
            ],
          );
        },
      ),
    );
  }

  void _end(BuildContext context) => endSession(context.deps, context.window, session.ref);

  /// The room of its button, which a PastRow leaves empty.
  static const double endRoom = 44;

  /// The room of its age, and of the day of a PastRow.
  static const double ageRoom = 62;

  static const _dots = TextOverflow.ellipsis;

  /// The room of the buttons.
  static const double _buttons = 172;

  /// Its name, and in what that leaves what it does now.
  Widget _what(Session s) => LayoutBuilder(
    builder: (context, box) => Row(
      spacing: 12,
      children: [
        ConstrainedBox(
          constraints: BoxConstraints(maxWidth: s.now.isEmpty || box.maxWidth < 240 ? box.maxWidth : box.maxWidth - 90),
          child: Text(s.name, style: Tx.strong, maxLines: 1, overflow: _dots),
        ),
        if (s.now.isNotEmpty && box.maxWidth >= 240)
          Expanded(
            child: Text(
              s.now,
              style: ui(12.5, color: Ink.muted),
              maxLines: 1,
              overflow: _dots,
            ),
          ),
      ],
    ),
  );
}

class _WindowMark extends StatelessWidget {
  const _WindowMark(this.text);

  final String text;

  @override
  Widget build(BuildContext context) => Row(
    spacing: 5,
    children: [
      PdIcon(Ic.windows, size: 13, color: Ink.muted),
      Flexible(
        child: Text(
          text,
          style: ui(12, color: Ink.muted),
          maxLines: 1,
          overflow: TextOverflow.ellipsis,
        ),
      ),
    ],
  );
}

/// What it asks, with the answers.
class _Question extends StatelessWidget {
  const _Question(this.session);

  final Session session;

  @override
  Widget build(BuildContext context) {
    final ask = session.ask!, sessions = context.read<SessionsCubit>();
    void answer(bool allow) => sessions.answer(session.ref, allow: allow);
    return Padding(
      padding: const EdgeInsets.fromLTRB(35, 0, 14, 11),
      child: Row(
        spacing: 6,
        children: [
          Expanded(
            child: Container(
              margin: const EdgeInsets.only(right: 6),
              padding: const EdgeInsets.symmetric(horizontal: 9, vertical: 3),
              decoration: BoxDecoration(color: Ink.terminalBg, borderRadius: BorderRadius.circular(5)),
              child: Text.rich(
                TextSpan(
                  children: [
                    TextSpan(
                      text: '${ask.what} ',
                      style: TextStyle(color: Ink.muted),
                    ),
                    TextSpan(
                      text: ask.detail,
                      style: TextStyle(color: Ink.muted),
                    ),
                    if (ask.trail.isNotEmpty)
                      TextSpan(
                        text: ' ${ask.trail}',
                        style: TextStyle(color: Ink.muted),
                      ),
                  ],
                ),
                style: mono(12, color: Ink.terminalText),
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
              ),
            ),
          ),
          if (ask.what == 'Asks')
            Btn('Answer', small: true, kind: BtnKind.primary, onTap: () => context.window.openSession(session.ref))
          else ...[
            Btn('Allow', small: true, kind: BtnKind.primary, onTap: () => answer(true)),
            Btn(
              'Always allow',
              small: true,
              onTap: () {
                answer(true);
                context.window.toast('Will not ask again for this');
              },
            ),
            Btn('Deny', small: true, onTap: () => answer(false)),
          ],
        ],
      ),
    );
  }
}
