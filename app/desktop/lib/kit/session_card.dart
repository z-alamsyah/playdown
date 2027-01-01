// A session in a list: its state, its name, how long ago, and where it is.
// Used by the right column, the Sessions page, the start screen and dialogs.

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../data/models.dart';
import '../state/window.dart';
import '../state/work.dart';
import '../theme/theme.dart';
import 'controls.dart';
import 'icon.dart';
import 'tap.dart';

class SessionCard extends StatelessWidget {
  const SessionCard(
    this.session, {
    super.key,
    this.onTap,
    this.onMenu,
    this.onDouble,
    this.selected = false,
    this.line,
    this.ask = true,
    this.outlined = false,
    this.ground,
  });

  final Session session;
  final VoidCallback? onTap, onDouble;
  final void Function(Offset at)? onMenu;
  final bool selected;

  /// Under the name; else 'docs-site · MacBook'.
  final String? line;

  /// Shows what it asks, with Allow and Deny.
  final bool ask;

  /// With a border, in dialogs.
  final bool outlined;

  /// Else PdColors.high.
  final Color? ground;

  @override
  Widget build(BuildContext context) {
    final s = session, where = context.select((DevicesCubit d) => d.placeName(s.place));
    final asks = s.state == SessionState.ask && s.ask != null;
    return Container(
      margin: const EdgeInsets.only(bottom: 4),
      decoration: BoxDecoration(
        color: selected
            ? context.accent.soft
            : (s.state == SessionState.ask ? PdColors.warnC : ground ?? PdColors.high),
        borderRadius: BorderRadius.circular(6),
        border: outlined ? Border.all(color: PdColors.outline) : null,
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Tap(
            onTap: onTap,
            onDouble: onDouble,
            onSecondary: onMenu,
            selected: selected,
            builder: (context, t) => Container(
              foregroundDecoration: t.hovered && !selected
                  ? BoxDecoration(color: Ink.hover, borderRadius: BorderRadius.circular(6))
                  : null,
              padding: const EdgeInsets.fromLTRB(10, 7, 10, 8),
              child: Row(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Padding(padding: const EdgeInsets.only(top: 3), child: StateGlyph(s.state)),
                  const SizedBox(width: 9),
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text(s.name, style: Tx.strong, maxLines: 1, overflow: TextOverflow.ellipsis),
                        PlaceLine(line ?? where),
                      ],
                    ),
                  ),
                  const SizedBox(width: 8),
                  Text(s.age, style: ui(12, color: Ink.muted)),
                ],
              ),
            ),
          ),
          if (ask && asks) ...[
            Padding(padding: const EdgeInsets.fromLTRB(31, 2, 10, 0), child: AskLine(s.ask!)),
            Padding(padding: const EdgeInsets.fromLTRB(31, 7, 10, 10), child: AskButtons(s.ref)),
          ],
        ],
      ),
    );
  }
}

/// The folder mark and 'docs-site · MacBook'.
class PlaceLine extends StatelessWidget {
  const PlaceLine(this.text, {super.key});

  final String text;

  @override
  Widget build(BuildContext context) => Row(
    spacing: 5,
    children: [
      PdIcon(Ic.folder, size: 12, color: Ink.muted),
      Expanded(
        child: Text(text, style: Tx.small, maxLines: 1, overflow: TextOverflow.ellipsis),
      ),
    ],
  );
}

/// Edit docs/intro.md +12 −3
class AskLine extends StatelessWidget {
  const AskLine(this.ask, {super.key});

  final Ask ask;

  @override
  Widget build(BuildContext context) => Text.rich(
    TextSpan(
      style: TextStyle(color: Ink.muted),
      children: [
        TextSpan(text: '${ask.what} '),
        TextSpan(
          text: ask.detail,
          style: const TextStyle(color: PdColors.text),
        ),
        if (ask.trail.isNotEmpty) TextSpan(text: ' ${ask.trail}'),
      ],
    ),
    style: Tx.codeSmall,
    maxLines: 1,
    overflow: TextOverflow.ellipsis,
  );
}

/// Allow, Deny; for a question of the agent: Answer, which opens the chat.
class AskButtons extends StatelessWidget {
  const AskButtons(this.session, {super.key});

  final SessionRef session;

  @override
  Widget build(BuildContext context) {
    void answer(bool allow) => context.read<SessionsCubit>().answer(session, allow: allow);
    final asks = context.select((SessionsCubit c) => c.find(session)?.ask?.what == 'Asks');
    if (asks) {
      return Align(
        alignment: Alignment.centerLeft,
        child: Btn('Answer', small: true, kind: BtnKind.primary, onTap: () => context.window.openSession(session)),
      );
    }
    return Row(
      spacing: 6,
      children: [
        Btn('Allow', small: true, kind: BtnKind.primary, onTap: () => answer(true)),
        Btn('Deny', small: true, onTap: () => answer(false)),
      ],
    );
  }
}
