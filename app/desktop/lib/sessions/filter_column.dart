// The left column of the Sessions page: which sessions to show.

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../data/models.dart';
import '../kit/kit.dart';
import '../state/window.dart';
import '../state/work.dart';
import 'actions.dart';
import 'sessions.dart';

/// All, one state, one computer, or one folder.
@immutable
class SessionFilter {
  const SessionFilter({this.state, this.node, this.place});

  final SessionState? state;
  final String? node;
  final Place? place;

  bool get isAll => state == null && node == null && place == null;

  bool has(Session s) =>
      (state == null || s.state == state) &&
      (node == null || s.ref.node == node) &&
      (place == null || s.place == place);

  @override
  bool operator ==(Object other) =>
      other is SessionFilter && other.state == state && other.node == node && other.place == place;
  @override
  int get hashCode => Object.hash(state, node, place);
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
    final all = knownSessions(context), devices = context.watch<DevicesCubit>().state;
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
                row('All sessions', icon(Ic.sessions), all.length, const SessionFilter()),
                for (final (state, name) in sessionGroups)
                  if (all.count(state) > 0 || state == SessionState.ask || state == SessionState.work)
                    row(name, StateGlyph(state), all.count(state), SessionFilter(state: state)),
                const _Head('Places', height: 30),
                for (final d in devices)
                  if (all.any((s) => s.ref.node == d.id)) ...[
                    row(
                      d.name,
                      icon(deviceIcon(d.kind)),
                      all.where((s) => s.ref.node == d.id).length,
                      SessionFilter(node: d.id),
                    ),
                    for (final p in {
                      for (final s in all)
                        if (s.ref.node == d.id) s.place,
                    })
                      row(p.name, icon(Ic.folder), all.at(p).length, SessionFilter(place: p), depth: 1),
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
      color: selected ? PdColors.sc : (s.hovered ? Ink.hover : null),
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
