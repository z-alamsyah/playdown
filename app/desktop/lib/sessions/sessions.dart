// Area 3: the Sessions page and starting an agent. Owner: the sessions agent.

import 'package:flutter/widgets.dart';

import '../data/caps.dart';
import '../kit/kit.dart';
import '../state/window.dart';
import '../state/work.dart';
import 'actions.dart';
import 'filter_column.dart';
import 'history.dart';
import 'new_agent.dart';
import 'session_row.dart';

export 'actions.dart' show endSession, openInNewWindow, sessionMenu;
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

class _SessionsPageState extends State<SessionsPage> {
  SessionFilter _filter = const SessionFilter();
  String _query = '';
  Object? _picked;
  bool _history = false;

  @override
  Widget build(BuildContext context) => LayoutBuilder(
    builder: (context, box) {
      final history = context.can(Cap.chat), roomy = !history || box.maxWidth >= 1160;
      return Row(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          SizedBox(
            width: box.maxWidth < 960 ? 200 : Sz.leftWide,
            child: FilterColumn(filter: _filter, onPick: (f) => setState(() => _filter = f)),
          ),
          Expanded(
            child: !roomy && _history
                ? HistoryColumn(onClose: () => setState(() => _history = false))
                : _list(context, roomy),
          ),
          if (roomy && history) const SizedBox(width: Sz.history, child: HistoryColumn()),
        ],
      );
    },
  );

  Widget _list(BuildContext context, bool roomy) {
    final all = knownSessions(context), q = _query.trim().toLowerCase();
    final shown = [
      for (final s in all)
        if (_filter.has(s) && s.name.toLowerCase().contains(q)) s,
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
                    '${all.length} on ${computers > 1 ? '$computers computers' : 'this Mac'}',
                    style: Tx.rowMuted,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                  ),
                ),
                if (!roomy) ...[
                  Btn('History', icon: Ic.history, onTap: () => setState(() => _history = true)),
                  const SizedBox(width: 8),
                ],
                SizedBox(
                  width: roomy ? 220 : 150,
                  child: Field(
                    icon: Ic.filter,
                    hint: 'Filter by name',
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
                if (shown.isEmpty)
                  Padding(
                    padding: const EdgeInsets.only(top: 8),
                    child: Text(all.isEmpty ? 'No sessions yet.' : 'No sessions match.', style: Tx.rowMuted),
                  ),
              ],
            ),
          ),
        ],
      ),
    );
  }
}
