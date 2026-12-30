// One conversation that has ended, as a row like those of the open sessions.

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../data/models.dart';
import '../kit/kit.dart';
import '../state/settings.dart';
import '../state/terminals.dart';
import '../state/window.dart';
import '../state/work.dart';
import 'actions.dart';

class PastRow extends StatelessWidget {
  const PastRow(this.entry, {super.key, required this.selected, required this.onSelect});

  final HistoryEntry entry;
  final bool selected;
  final VoidCallback onSelect;

  /// Opens what [make] makes. [again]: it runs again, so it is no longer past.
  Future<void> _go(BuildContext context, Future<SessionRef> make, {bool again = true}) async {
    final window = context.window, settings = context.read<SettingsCubit>(), history = context.read<HistoryCubit>();
    final ref = await window.orSay(make);
    if (ref == null) return;
    if (again) {
      settings.set(endedSessions, [
        for (final h in settings.get(endedSessions))
          if (h.id != entry.id) h,
      ]);
      history.remove(entry.id);
    }
    window.openSession(ref);
  }

  void _resume(BuildContext context) => _go(context, context.read<SessionsCubit>().resume(entry));
  void _fork(BuildContext context) =>
      _go(context, context.read<SessionsCubit>().resume(entry, fork: true), again: false);
  void _terminal(BuildContext context) =>
      _go(context, resumeInTerminal(context.read<SessionsCubit>(), context.read<TerminalsCubit>(), entry));

  @override
  Widget build(BuildContext context) {
    final place = placeText(context, entry.place), grey = ui(12, color: Ink.muted);
    const dots = TextOverflow.ellipsis;
    return Container(
      margin: const EdgeInsets.only(bottom: 4),
      decoration: BoxDecoration(color: selected ? PdColors.sc : PdColors.elev, borderRadius: BorderRadius.circular(6)),
      child: LayoutBuilder(
        builder: (context, box) {
          final wide = box.maxWidth > 610, middle = box.maxWidth > 470;
          // The buttons lie over the row, not in it, as in a SessionRow.
          return Stack(
            children: [
              Tap(
                onTap: onSelect,
                onDouble: () => _resume(context),
                onSecondary: (at) {
                  onSelect();
                  showMenuAt(context, at, [
                    MenuItem('Resume', onTap: () => _resume(context)),
                    MenuItem('Fork', onTap: () => _fork(context)),
                    MenuItem('Open as terminal', onTap: () => _terminal(context)),
                  ]);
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
                      PdIcon(Ic.history, size: 14, color: Ink.muted),
                      Expanded(
                        child: Text(entry.name, style: Tx.body, maxLines: 1, overflow: dots),
                      ),
                      if (selected)
                        SizedBox(width: _buttons)
                      else ...[
                        if (middle) SizedBox(width: 156, child: PlaceLine(place)),
                        if (wide)
                          SizedBox(
                            width: 90,
                            child: Text('${entry.messages} messages', style: grey, maxLines: 1, overflow: dots),
                          ),
                      ],
                      SizedBox(
                        width: 62,
                        child: Text(entry.day, style: grey, textAlign: TextAlign.right, maxLines: 1),
                      ),
                    ],
                  ),
                ),
              ),
              if (selected)
                Positioned(
                  right: 88,
                  top: 10,
                  child: Row(
                    spacing: 6,
                    children: [
                      Btn('Resume', small: true, kind: BtnKind.primary, onTap: () => _resume(context)),
                      Btn('Fork', small: true, onTap: () => _fork(context)),
                      Btn('Open as terminal', small: true, onTap: () => _terminal(context)),
                    ],
                  ),
                ),
            ],
          );
        },
      ),
    );
  }

  /// The room of the buttons.
  static const double _buttons = 252;
}
