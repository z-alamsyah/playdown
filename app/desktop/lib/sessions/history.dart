// The right column of the Sessions page: conversations that have ended.

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../data/models.dart';
import '../kit/kit.dart';
import '../state/settings.dart';
import '../state/terminals.dart';
import '../state/window.dart';
import '../state/work.dart';
import 'actions.dart';

class HistoryColumn extends StatefulWidget {
  const HistoryColumn({super.key, this.onClose});

  /// In a narrow window it takes the place of the list; this goes back.
  final VoidCallback? onClose;

  @override
  State<HistoryColumn> createState() => _HistoryColumnState();
}

class _HistoryColumnState extends State<HistoryColumn> {
  String _query = '';
  Place? _place;
  String? _picked;

  @override
  void initState() {
    super.initState();
    context.read<HistoryCubit>().look();
  }

  @override
  Widget build(BuildContext context) {
    final devices = context.watch<DevicesCubit>();
    final all = [
      for (final h in [
        ...context.select((SettingsCubit s) => s.get(endedSessions)),
        ...context.watch<HistoryCubit>().state,
      ])
        if (devices.find(h.place.node) != null) h,
    ];
    String where(Place p) => devices.placeName(p);
    final q = _query.trim().toLowerCase();
    final shown = [
      for (final h in all)
        if ((_place == null || h.place == _place) && '${h.name} ${where(h.place)}'.toLowerCase().contains(q)) h,
    ];
    final picked = shown.any((h) => h.id == _picked) ? _picked : shown.firstOrNull?.id;
    return Container(
      decoration: BoxDecoration(
        color: PdColors.low,
        border: Border(left: BorderSide(color: Ink.line)),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Container(
            height: 56,
            padding: const EdgeInsets.symmetric(horizontal: 20),
            child: Row(
              children: [
                if (widget.onClose != null) IconBtn(Ic.left, 'Back to sessions', onTap: widget.onClose),
                Semantics(
                  header: true,
                  child: Text('History', style: ui(15, w: FontWeight.w600, line: 24)),
                ),
                const Spacer(),
                SelectField<Place?>(
                  name: 'Places in history',
                  value: _place,
                  choices: [
                    (null, 'All places'),
                    for (final p in {for (final h in all) h.place}) (p, where(p)),
                  ],
                  onPick: (p) => setState(() => _place = p),
                ),
              ],
            ),
          ),
          Padding(
            padding: const EdgeInsets.fromLTRB(20, 0, 20, 12),
            child: Field(
              icon: Ic.search,
              hint: 'Search past sessions',
              name: 'Search past sessions',
              onChanged: (v) => setState(() => _query = v),
            ),
          ),
          Expanded(
            child: shown.isEmpty
                ? Padding(
                    padding: const EdgeInsets.fromLTRB(20, 8, 20, 0),
                    child: Text(all.isEmpty ? 'No past sessions yet.' : 'No sessions match.', style: Tx.rowMuted),
                  )
                : ListView(
                    children: [
                      for (final h in shown)
                        _HistoryRow(
                          h,
                          where: where(h.place),
                          selected: h.id == picked,
                          onTap: () => setState(() => _picked = h.id),
                        ),
                    ],
                  ),
          ),
        ],
      ),
    );
  }
}

class _HistoryRow extends StatelessWidget {
  const _HistoryRow(this.entry, {required this.where, required this.selected, required this.onTap});

  final HistoryEntry entry;
  final String where;
  final bool selected;
  final VoidCallback onTap;

  /// Opens what [make] makes. [again]: it runs again, so it is no longer past.
  Future<void> _go(BuildContext context, Future<SessionRef> make, {bool again = true}) async {
    final window = context.window, settings = context.read<SettingsCubit>(), history = context.read<HistoryCubit>();
    final ref = await window.orSay(make);
    if (ref == null) return;
    if (again) _forget(settings, history);
    window.openSession(ref);
  }

  void _resume(BuildContext context) => _go(context, context.read<SessionsCubit>().resume(entry));

  void _forget(SettingsCubit settings, HistoryCubit history) {
    settings.set(endedSessions, [
      for (final h in settings.get(endedSessions))
        if (h.id != entry.id) h,
    ]);
    history.remove(entry.id);
  }

  void _fork(BuildContext context) =>
      _go(context, context.read<SessionsCubit>().resume(entry, fork: true), again: false);

  void _terminal(BuildContext context) =>
      _go(context, resumeInTerminal(context.read<SessionsCubit>(), context.read<TerminalsCubit>(), entry));

  @override
  Widget build(BuildContext context) {
    final small = ui(12, color: Ink.muted);
    return DecoratedBox(
      decoration: BoxDecoration(
        color: selected ? PdColors.sc : null,
        border: Border(top: BorderSide(color: Ink.line)),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Tap(
            onTap: onTap,
            onDouble: () => _resume(context),
            onSecondary: (at) => showMenuAt(context, at, [
              MenuItem('Resume', onTap: () => _resume(context)),
              MenuItem('Fork', onTap: () => _fork(context)),
              MenuItem('Open as terminal', onTap: () => _terminal(context)),
            ]),
            selected: selected,
            radius: 0,
            builder: (_, s) => Container(
              width: double.infinity,
              color: s.hovered && !selected ? Ink.hover : null,
              padding: const EdgeInsets.fromLTRB(20, 8, 20, 9),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                spacing: 3,
                children: [
                  Row(
                    spacing: 10,
                    children: [
                      Expanded(
                        child: Text(entry.name, style: Tx.body, maxLines: 1, overflow: TextOverflow.ellipsis),
                      ),
                      Text(entry.day, style: small),
                    ],
                  ),
                  Text(
                    '$where · ${entry.messages} messages',
                    style: small,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                  ),
                ],
              ),
            ),
          ),
          if (selected)
            Padding(
              padding: const EdgeInsets.fromLTRB(20, 0, 20, 9),
              child: Wrap(
                spacing: 6,
                runSpacing: 6,
                children: [
                  Btn('Resume', small: true, kind: BtnKind.primary, onTap: () => _resume(context)),
                  Btn('Fork', small: true, onTap: () => _fork(context)),
                  Btn('Open as terminal', small: true, onTap: () => _terminal(context)),
                ],
              ),
            ),
        ],
      ),
    );
  }
}
