// One conversation that has ended, as a row like those of the open sessions.

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../data/models.dart';
import '../kit/kit.dart';
import '../state/window.dart';
import 'actions.dart';
import 'session_row.dart';

class PastRow extends StatelessWidget {
  const PastRow(this.entry, {super.key, required this.selected, required this.onSelect});

  final HistoryEntry entry;
  final bool selected;
  final VoidCallback onSelect;

  void _open(BuildContext context, [PastWay way = PastWay.resume]) =>
      openPast(context.deps, context.window, entry, way);

  @override
  Widget build(BuildContext context) {
    final place = placeText(context, entry.place), grey = ui(12, color: Ink.muted);
    const dots = TextOverflow.ellipsis;
    return Container(
      margin: const EdgeInsets.only(bottom: 4),
      decoration: BoxDecoration(
        color: selected ? context.accent.soft : PdColors.elev,
        borderRadius: BorderRadius.circular(6),
      ),
      child: LayoutBuilder(
        builder: (context, box) {
          final wide = box.maxWidth > 610, middle = box.maxWidth > 470;
          // Its buttons need the room: first that under the End of the open
          // sessions goes, then the day, and last the button that is in the menu as well.
          final end = !selected || box.maxWidth >= 520, day = !selected || box.maxWidth >= 440;
          final terminal = box.maxWidth >= 340;
          // The buttons lie over the row, not in it, as in a SessionRow.
          return Stack(
            children: [
              Tap(
                onTap: onSelect,
                onDouble: () => _open(context),
                onSecondary: (at) {
                  onSelect();
                  showMenuAt(context, at, pastMenu((way) => _open(context, way)));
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
                        SizedBox(width: terminal ? _buttons : _two)
                      else ...[
                        if (middle) SizedBox(width: 156, child: PlaceLine(place)),
                        if (wide)
                          SizedBox(
                            width: 100,
                            child: Text('${entry.messages} messages', style: grey, maxLines: 1, overflow: dots),
                          ),
                      ],
                      if (day)
                        SizedBox(
                          width: SessionRow.ageRoom,
                          child: Text(entry.day, style: grey, textAlign: TextAlign.right, maxLines: 1),
                        ),
                      if (end) const SizedBox(width: SessionRow.endRoom),
                    ],
                  ),
                ),
              ),
              if (selected)
                Positioned(
                  right: 14 + (day ? SessionRow.ageRoom + 12 : 0) + (end ? SessionRow.endRoom + 12 : 0),
                  top: 10,
                  child: Row(
                    spacing: 6,
                    children: [
                      Btn('Resume', small: true, kind: BtnKind.primary, onTap: () => _open(context)),
                      Btn('Fork', small: true, onTap: () => _open(context, PastWay.fork)),
                      if (terminal)
                        Btn('Open as terminal', small: true, onTap: () => _open(context, PastWay.terminal)),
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
  static const double _buttons = 252, _two = 126;
}
