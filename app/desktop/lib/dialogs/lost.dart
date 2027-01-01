// The sessions of before the engine ended: a popup asks whether to open them
// again. Closed without an answer, a band is left that asks later.

import 'dart:async';

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';
import 'package:playdown_mobile/data/sync/chat_sync.dart' show ChatSyncHub;

import '../data/models.dart';
import '../data/sample/data.dart' show thisNode;
import '../kit/kit.dart';
import '../state/lost.dart';
import '../state/terminals.dart';
import '../state/panes.dart';
import '../state/window.dart';
import '../state/windows.dart';
import '../state/work.dart';
import 'engine_views.dart' show Band;

/// Asks in the front window when there are some; the band is under the title
/// bar, with no height else.
class LostSessions extends StatefulWidget {
  const LostSessions({super.key});

  @override
  State<LostSessions> createState() => _LostSessionsState();
}

class _LostSessionsState extends State<LostSessions> with Listens {
  bool _asked = false;

  @override
  void initState() {
    super.initState();
    listen((LostCubit c) => c.state, (_, now) => _ask(now), now: true);
  }

  void _ask(Lost now) {
    if (now.sessions.isEmpty) {
      _asked = false;
      return;
    }
    if (_asked || context.read<WindowsCubit>().frontWork != context.windowId) return;
    _asked = true;
    // Not over something that was opened first.
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted && context.window.state.popup == null) _open(context.read<LostCubit>().state);
    });
  }

  void _open(Lost now) {
    if (now.sessions.isNotEmpty) context.window.open(Popup('lost', dim: true, (_) => _Choose(now)));
  }

  @override
  Widget build(BuildContext context) {
    final now = context.watch<LostCubit>().state, n = now.sessions.length;
    final asks = context.win((w) => w.popup?.id == 'lost');
    if (n == 0 || asks || !_asked) return const SizedBox.shrink();
    return Band(
      n == 1 ? '1 session was open the last time.' : '$n sessions were open the last time.',
      warns: now.crashed,
      children: [
        Btn('Open again…', small: true, onTap: () => _open(now)),
        IconBtn(
          Ic.close,
          'Do not open them',
          size: 13,
          width: 22,
          height: 22,
          onTap: () => context.window.did(context.read<LostCubit>().reopen(const [])),
        ),
      ],
    );
  }
}

/// Opens [ids] again, each where it was.
Future<void> reopenLost(Deps deps, WindowCubit window, List<LostSession> which) async {
  if (!await window.did(deps.read<LostCubit>().reopen([for (final s in which) s.id])) || which.isEmpty) return;
  final sessions = deps.read<SessionsCubit>(), terms = deps.read<TerminalsCubit>();
  SessionRef refOf(LostSession s) => SessionRef(thisNode, s.id);
  bool isThere(LostSession s) => terms.find(s.id) != null || sessions.find(refOf(s)) != null;
  for (var i = 0; i < 60 && !which.every(isThere); i++) {
    await Future<void>.delayed(const Duration(milliseconds: 50));
  }
  for (final w in deps.read<WindowsCubit>().state.work) {
    deps.read<WindowCubit>(w.id).backAgain();
  }
  // Those still in memory asked for their turns when the engine had no such chat.
  final hub = deps.read<ChatSyncHub>();
  for (final s in which) {
    hub.held(refOf(s).chat)?.resync();
  }
  // Those of this folder had no tab: a folder without one would look empty.
  if (window.isClosed || window.state.panes.allTabs.any((t) => t is! FileTab)) return;
  for (final s in which.where((s) => s.place == window.state.place && isThere(s))) {
    s.kind == SessionKind.chat ? window.openSession(refOf(s)) : window.showTerminal(s.id);
  }
}

class _Choose extends StatefulWidget {
  const _Choose(this.lost);

  final Lost lost;

  @override
  State<_Choose> createState() => _ChooseState();
}

class _ChooseState extends State<_Choose> {
  late final _all = widget.lost.sessions;
  late final Set<String> _picked = {for (final s in _all) s.id};
  bool _choosing = false;

  void _answer(List<LostSession> which) {
    final window = context.window, deps = context.deps;
    window.closePopup();
    unawaited(reopenLost(deps, window, which));
  }

  @override
  Widget build(BuildContext context) {
    final devices = context.read<DevicesCubit>(), n = _picked.length, all = _all.length;
    return DialogFrame(
      title: 'Open your last sessions?',
      width: _choosing ? 448 : 380,
      actions: [
        if (!_choosing && all > 1) Btn('Choose…', small: true, onTap: () => setState(() => _choosing = true)),
        Btn('No', small: true, onTap: () => _answer(const [])),
        Btn(
          _choosing ? 'Open $n' : 'Yes',
          small: true,
          kind: BtnKind.primary,
          autofocus: true,
          onTap: n == 0
              ? null
              : () => _answer([
                  for (final s in _all)
                    if (_picked.contains(s.id)) s,
                ]),
        ),
      ],
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Text(
            '${widget.lost.crashed ? 'The engine stopped unexpectedly. ' : ''}'
            '${all == 1 ? '“${_all.single.name}” was open.' : '$all sessions were open.'}',
          ),
          if (_choosing) ...[
            const SizedBox(height: 8),
            Flexible(
              child: ListView(
                shrinkWrap: true,
                children: [
                  for (final s in _all)
                    Row(
                      spacing: 10,
                      children: [
                        Expanded(
                          child: Align(
                            alignment: Alignment.centerLeft,
                            child: CheckLine(
                              s.name,
                              _picked.contains(s.id),
                              () => setState(() => _picked.contains(s.id) ? _picked.remove(s.id) : _picked.add(s.id)),
                            ),
                          ),
                        ),
                        Text(
                          '${s.kind == SessionKind.chat ? 'Chat' : 'Terminal'} · ${devices.placeName(s.place)}',
                          style: Tx.rowMuted,
                        ),
                      ],
                    ),
                ],
              ),
            ),
          ],
        ],
      ),
    );
  }
}
