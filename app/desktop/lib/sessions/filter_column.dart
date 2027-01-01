// The left column of the Sessions page: which sessions to show.

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../data/models.dart';
import '../kit/kit.dart';
import '../state/window.dart';
import '../state/work.dart';
import 'actions.dart';
import 'sessions.dart';

/// All, one state, the past ones, one computer, or one folder.
@immutable
class SessionFilter {
  const SessionFilter({this.state, this.past = false, this.node, this.place});

  final SessionState? state;
  final bool past;
  final String? node;
  final Place? place;

  bool get isAll => state == null && !past && node == null && place == null;

  bool hasPast(HistoryEntry h) => state == null && _at(h.place);
  bool has(Session s) => !past && (state == null || s.state == state) && _at(s.place);
  bool _at(Place p) => (node == null || p.node == node) && (place == null || p == place);

  @override
  bool operator ==(Object other) =>
      other is SessionFilter &&
      other.state == state &&
      other.past == past &&
      other.node == node &&
      other.place == place;
  @override
  int get hashCode => Object.hash(state, past, node, place);
}

/// The groups of the list and of the filter, in their order.
const sessionGroups = [
  (SessionState.ask, 'Needs you'),
  (SessionState.work, 'Working'),
  (SessionState.err, 'Failed'),
  (SessionState.done, 'Done'),
  (SessionState.idle, 'Idle'),
  (SessionState.off, 'Off'),
];

class FilterColumn extends StatelessWidget {
  const FilterColumn({super.key, required this.filter, required this.onPick});

  final SessionFilter filter;
  final ValueChanged<SessionFilter> onPick;

  @override
  Widget build(BuildContext context) {
    final all = knownSessions(context), past = pastSessions(context), devices = context.watch<DevicesCubit>().state;
    // Of each session, one that has ended too.
    final places = [for (final s in all) s.place, for (final h in past) h.place];
    FilterRow row(String text, Widget mark, int n, SessionFilter f, {int depth = 0}) => FilterRow(
      text,
      mark: mark,
      count: n,
      depth: depth,
      selected: f == filter,
      // Again: back to everything.
      onTap: () => onPick(f == filter ? const SessionFilter() : f),
    );
    Widget icon(String path) => PdIcon(path, size: 15, color: Ink.muted);
    return Container(
      decoration: BoxDecoration(
        color: PdColors.low,
        border: Border(right: BorderSide(color: Ink.line)),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Expanded(
            child: ListView(
              children: [
                const _Head('Show', height: 38),
                row('All sessions', icon(Ic.sessions), all.length + past.length, const SessionFilter()),
                for (final (state, name) in sessionGroups)
                  if (all.count(state) > 0 || state == SessionState.ask || state == SessionState.work)
                    row(name, StateGlyph(state), all.count(state), SessionFilter(state: state)),
                if (past.isNotEmpty) row('Past', icon(Ic.history), past.length, const SessionFilter(past: true)),
                const _Head('Places', height: 30),
                for (final d in devices)
                  if (places.where((p) => p.node == d.id).toList() case final there when there.isNotEmpty) ...[
                    row(d.name, icon(deviceIcon(d.kind)), there.length, SessionFilter(node: d.id)),
                    for (final p in there.toSet())
                      row(
                        p.name,
                        icon(Ic.folder),
                        there.where((x) => x == p).length,
                        SessionFilter(place: p),
                        depth: 1,
                      ),
                  ],
              ],
            ),
          ),
          Padding(
            padding: const EdgeInsets.all(12),
            child: Anchor(
              'newAgent',
              child: SizedBox(
                height: 30,
                child: Btn(
                  'New agent',
                  icon: Ic.plus,
                  kind: BtnKind.primary,
                  wide: true,
                  onTap: () => openNewAgent(context.window),
                ),
              ),
            ),
          ),
        ],
      ),
    );
  }
}

class _Head extends StatelessWidget {
  const _Head(this.text, {required this.height});

  final String text;
  final double height;

  @override
  Widget build(BuildContext context) => Container(
    height: height,
    alignment: Alignment.centerLeft,
    padding: const EdgeInsets.only(left: 12, top: 3),
    child: Semantics(header: true, child: Text(text.toUpperCase(), style: Tx.caps)),
  );
}

class FilterRow extends StatelessWidget {
  const FilterRow(
    this.text, {
    super.key,
    required this.mark,
    required this.count,
    required this.selected,
    required this.onTap,
    this.depth = 0,
  });

  final String text;
  final Widget mark;
  final int count, depth;
  final bool selected;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) => Tap(
    onTap: onTap,
    selected: selected,
    radius: 0,
    builder: (context, s) => Container(
      height: 28,
      padding: EdgeInsets.only(left: 14 + depth * 21, right: 14),
      color: selected ? context.accent.soft : (s.hovered ? Ink.hover : null),
      child: Row(
        children: [
          SizedBox(width: 15, child: Center(child: mark)),
          const SizedBox(width: 9),
          Expanded(
            child: Text(text, style: Tx.body, maxLines: 1, overflow: TextOverflow.ellipsis),
          ),
          Text('$count', style: ui(12, color: Ink.muted)),
        ],
      ),
    ),
  );
}
