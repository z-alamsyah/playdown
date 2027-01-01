// Area 3: the Sessions page and starting an agent. Owner: the sessions agent.

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../commands/commands.dart' show openPastSessions;
import '../kit/kit.dart';
import '../state/window.dart';
import '../state/work.dart';
import 'actions.dart';
import 'filter_column.dart';
import 'new_agent.dart';
import 'past_row.dart';
import 'session_row.dart';

export 'actions.dart' show endSession, openInNewWindow, sessionMenu, sessionTabMenu;
export 'commands.dart';
export 'new_agent.dart';

/// Opens [NewAgentPopover]; it points at + Agent of the pane with the focus,
/// or at New agent on the Sessions page.
void openNewAgent(WindowCubit window, {bool inTerminal = false}) => window.open(
  Popup(
    'newAgent',
    anchor: window.anchorOf('agent:${window.state.panes.focusedLeaf.id}') ?? window.anchorOf('newAgent'),
    (_) => NewAgentPopover(inTerminal: inTerminal),
  ),
);

/// The whole page under the title bar in the Sessions view, its own left
/// column (Sz.leftWide) included.
class SessionsPage extends StatefulWidget {
  const SessionsPage({super.key});

  @override
  State<SessionsPage> createState() => _SessionsPageState();
}

class _SessionsPageState extends State<SessionsPage> with Listens {
  SessionFilter _filter = const SessionFilter();
  String _query = '';
  Object? _picked;

  /// So many past ones are in the list; the others are found with All.
  static const _newest = 10;

  @override
  void initState() {
    super.initState();
    // Each folder is asked for its past ones, again when a session has ended.
    void look() => context.read<HistoryCubit>().look();
    listen((PlacesCubit p) => p.state.length, (_, _) => look(), now: true);
    listen((SessionsCubit s) => s.state.length, (was, n) => n < (was ?? 0) ? look() : null);
  }

  @override
  Widget build(BuildContext context) => LayoutBuilder(
    builder: (context, box) => Row(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        SizedBox(
          width: box.maxWidth < 960 ? 200 : Sz.leftWide,
          child: FilterColumn(filter: _filter, onPick: (f) => setState(() => _filter = f)),
        ),
        Expanded(child: _list(context, box.maxWidth >= 960)),
      ],
    ),
  );

  Widget _list(BuildContext context, bool roomy) {
    final all = knownSessions(context), open = openConversations(context), q = _query.trim().toLowerCase();
    final shown = [
      for (final s in all)
        if (_filter.has(s) && '${s.name} ${open[s.ref]?.searched ?? ''}'.toLowerCase().contains(q)) s,
    ];
    final past = pastSessions(context);
    final ended = [
      for (final h in past)
        if (_filter.hasPast(h) && h.searched.toLowerCase().contains(q)) h,
    ];
    final computers = {for (final s in all) s.ref.node}.length;
    return ColoredBox(
      color: PdColors.bg,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Container(
            height: 56,
            padding: const EdgeInsets.symmetric(horizontal: 24),
            child: Row(
              children: [
                Semantics(header: true, child: Text('Sessions', style: Tx.page)),
                const SizedBox(width: 12),
                Expanded(
                  child: Text(
                    '${all.length} open on ${computers > 1 ? '$computers computers' : 'this Mac'}',
                    style: Tx.rowMuted,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                  ),
                ),
                SizedBox(
                  width: roomy ? 220 : 150,
                  child: Field(
                    icon: Ic.filter,
                    hint: 'Name, words or ID',
                    name: 'Filter sessions',
                    onChanged: (v) => setState(() => _query = v),
                  ),
                ),
              ],
            ),
          ),
          Expanded(
            child: ListView(
              padding: const EdgeInsets.symmetric(horizontal: 24),
              children: [
                for (final (state, name) in sessionGroups)
                  if (shown.inState(state) case final group when group.isNotEmpty) ...[
                    SectionLabel(name, count: group.length),
                    for (final s in group)
                      SessionRow(
                        s,
                        key: ValueKey(s.ref),
                        selected: _picked == s.ref,
                        onSelect: () => setState(() => _picked = s.ref),
                      ),
                  ],
                if (ended.isNotEmpty) ...[
                  Row(
                    children: [
                      Expanded(child: SectionLabel('Past', count: ended.length)),
                      if (ended.length > _newest)
                        Btn(
                          'All',
                          small: true,
                          onTap: () => openPastSessions(context.window, where: _filter.hasPast, words: _query.trim()),
                        ),
                    ],
                  ),
                  const SizedBox(height: 2),
                  for (final h in ended.take(_newest))
                    PastRow(
                      h,
                      key: ValueKey(h.id),
                      selected: _picked == h.id,
                      onSelect: () => setState(() => _picked = h.id),
                    ),
                ],
                if (shown.isEmpty && ended.isEmpty)
                  Padding(
                    padding: const EdgeInsets.only(top: 8),
                    child: Text(
                      all.isEmpty && past.isEmpty ? 'No sessions yet.' : 'No sessions match.',
                      style: Tx.rowMuted,
                    ),
                  ),
              ],
            ),
          ),
        ],
      ),
    );
  }
}
