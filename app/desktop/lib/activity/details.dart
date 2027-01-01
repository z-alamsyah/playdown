// One session closely, in place of the right column.

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../data/models.dart';
import '../kit/kit.dart';
import '../sessions/actions.dart';
import '../state/window.dart';
import '../state/work.dart';
import 'block.dart';

/// The modes as the chat names them.
const _modes = [('default', 'Ask first'), ('acceptEdits', 'Accept edits'), ('plan', 'Plan')];

/// In its place while WindowState.details is set.
class SessionDetails extends StatefulWidget {
  const SessionDetails({super.key, required this.session});

  final SessionRef session;

  @override
  State<SessionDetails> createState() => _SessionDetailsState();
}

class _SessionDetailsState extends State<SessionDetails> {
  late void Function() _stop = context.read<SessionsCubit>().watchUse(widget.session);

  @override
  void initState() {
    super.initState();
    _stop;
  }

  @override
  void didUpdateWidget(SessionDetails old) {
    super.didUpdateWidget(old);
    if (old.session == widget.session) return;
    _stop();
    _stop = context.read<SessionsCubit>().watchUse(widget.session);
  }

  @override
  void dispose() {
    _stop();
    super.dispose();
  }

  static const _states = {
    SessionState.ask: 'Needs you',
    SessionState.work: 'Working',
    SessionState.done: 'Done',
    SessionState.idle: 'Idle',
    SessionState.err: 'Failed',
    SessionState.off: 'Off',
  };

  @override
  Widget build(BuildContext context) {
    final session = widget.session, sessions = context.watch<SessionsCubit>();
    final s = sessions.find(session), window = context.window;
    if (s == null) return const SizedBox.shrink();
    final use = sessions.useOf(session);
    final peak = use.trend.fold(-1.0, (a, b) => a > b ? a : b);
    final chat = s.kind == SessionKind.chat;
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
                  color: context.accent.main,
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
            if (s.modelLabel.isNotEmpty) _Pair('Model', s.modelLabel),
            if (chat)
              _Pair(
                'Mode',
                const [
                      ..._modes,
                      ('bypassPermissions', 'Bypass permissions'),
                    ].where((m) => m.$1 == s.mode).firstOrNull?.$2 ??
                    s.mode,
              ),
            if (s.contextLeft case final left?) _Pair('Context', '${100 - left}% used'),
            if (s.tokens case final tokens?) _Pair('Tokens', _thousands(tokens)),
            if (s.cost case final cost?) _Pair('Cost', '\$${cost.toStringAsFixed(2)}'),
          ],
        ),
      ),
      _Plain(
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Text('Using now', style: Tx.strong),
            const SizedBox(height: 8),
            for (final (name, words) in use.parts) _Pair(name, words),
            if (use.top.isNotEmpty) const SectionLabel('Top processes'),
            for (final (name, cpu) in use.top) _Pair(name, '$cpu%'),
            if (peak >= 0) ...[
              const SizedBox(height: 8),
              _Pair('CPU, last hour', 'Peak ${(peak * 100).round()}%'),
              // Up to its peak: of the whole computer it would be a flat line.
              Sparkline(
                [for (final v in use.trend) v < 0 ? v : v / (peak < .05 ? .05 : peak)],
                height: 38,
                name: 'CPU in the last hour',
              ),
            ],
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
