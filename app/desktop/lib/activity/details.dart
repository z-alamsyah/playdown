// One session closely, in place of the right column.

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../data/models.dart';
import '../kit/kit.dart';
import '../sessions/actions.dart';
import '../sessions/new_agent.dart' show agentModes;
import '../state/window.dart';
import '../state/work.dart';
import 'block.dart';

/// In its place while WindowState.details is set.
class SessionDetails extends StatelessWidget {
  const SessionDetails({super.key, required this.session});

  final SessionRef session;

  static const _states = {
    SessionState.ask: 'Needs you',
    SessionState.work: 'Working',
    SessionState.done: 'Done',
    SessionState.idle: 'Idle',
    SessionState.err: 'Failed',
    SessionState.off: 'Off',
  };

  static const _processes = [('node vitest', 9), ('claude', 6), ('tsserver', 2), ('rg', 1)];

  @override
  Widget build(BuildContext context) {
    final s = context.select((SessionsCubit c) => c.find(session)), window = context.window;
    if (s == null) return const SizedBox.shrink();
    final trend = context.select((LoadsCubit c) => c.state[s.ref.node]?.cpuTrend) ?? const [];
    final chat = s.kind == SessionKind.chat;
    final busy = s.state == SessionState.work || s.state == SessionState.ask;
    return BlockColumn([
      _Plain(
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Row(
              children: [
                Expanded(child: Text('Details', style: Tx.strong)),
                IconBtn(
                  Ic.close,
                  'Close details',
                  size: 14,
                  width: 22,
                  height: 22,
                  color: PdColors.primary,
                  onTap: () => window.showDetails(null),
                ),
              ],
            ),
            const SizedBox(height: 8),
            SessionCard(
              s,
              ask: false,
              ground: PdColors.high,
              onTap: () => window.openSession(s.ref),
              onMenu: (at) => showMenuAt(context, at, sessionMenu(context, s)),
            ),
            _Pair('Status', _states[s.state]!),
            _Pair('Kind', chat ? 'Chat' : 'Terminal'),
            _Pair('Changed', s.age == 'now' ? 'Now' : '${s.age} ago'),
            if (chat) ...[
              _Pair('Model', s.modelLabel),
              _Pair(
                'Mode',
                const [
                      ...agentModes,
                      ('bypassPermissions', 'Bypass permissions'),
                    ].where((m) => m.$1 == s.mode).firstOrNull?.$2 ??
                    s.mode,
              ),
              _Pair('Context', '${s.contextLeft}% left'),
              _Pair('Tokens', _thousands(s.tokens)),
              _Pair('Cost', '\$${s.cost.toStringAsFixed(2)}'),
            ],
          ],
        ),
      ),
      _Plain(
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Text('Using now', style: Tx.strong),
            const SizedBox(height: 8),
            if (busy) ...[
              const _Pair('claude', '6% · 310 MB'),
              const _Pair('Its tools', '12% · 180 MB'),
              const SectionLabel('Top processes'),
              for (final (name, cpu) in _processes) _Pair(name, '$cpu%'),
            ] else
              const _Pair('claude', '0% · 210 MB'),
            const SectionLabel('CPU, last hour'),
            Sparkline(trend, height: 38, name: 'CPU in the last hour'),
          ],
        ),
      ),
    ]);
  }

  static String _thousands(int n) => n < 1000 ? '$n' : '${(n / 1000).toStringAsFixed(1)}k';
}

class _Plain extends StatelessWidget {
  const _Plain({required this.child});

  final Widget child;

  @override
  Widget build(BuildContext context) => Container(
    width: double.infinity,
    color: PdColors.low,
    padding: const EdgeInsets.fromLTRB(14, 11, 14, 13),
    child: child,
  );
}

class _Pair extends StatelessWidget {
  const _Pair(this.name, this.value);

  final String name, value;

  @override
  Widget build(BuildContext context) => MergeSemantics(
    child: SizedBox(
      height: 22,
      child: Row(
        spacing: 10,
        children: [
          Expanded(
            child: Text(name, style: Tx.rowMuted, maxLines: 1, overflow: TextOverflow.ellipsis),
          ),
          Text(value, style: ui(12.5, w: FontWeight.w500)),
        ],
      ),
    ),
  );
}
