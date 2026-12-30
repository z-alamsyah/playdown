// The sessions of before the engine ended: a band that offers them, and the
// list to choose from.

import 'dart:async';

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../data/models.dart';
import '../data/sample/data.dart' show thisNode;
import '../kit/kit.dart';
import '../state/lost.dart';
import '../state/terminals.dart';
import '../state/window.dart';
import '../state/work.dart';
import 'engine_views.dart' show Band;

/// Under the title bar while there are some; no height else.
class LostBand extends StatelessWidget {
  const LostBand({super.key});

  @override
  Widget build(BuildContext context) {
    final lost = context.watch<LostCubit>(), now = lost.state, n = now.sessions.length, window = context.window;
    if (n == 0) return const SizedBox.shrink();
    final open = n == 1 ? '1 session was open' : '$n sessions were open';
    return Band(
      now.crashed ? 'The engine stopped unexpectedly. $open.' : '$open the last time.',
      warns: now.crashed,
      children: [
        Btn(
          'Open again…',
          small: true,
          onTap: () => window.open(Popup('lost', dim: true, (_) => _Choose(now.sessions))),
        ),
        IconBtn(
          Ic.close,
          'Do not open them',
          size: 13,
          width: 22,
          height: 22,
          onTap: () => window.did(lost.reopen(const [])),
        ),
      ],
    );
  }
}

class _Choose extends StatefulWidget {
  const _Choose(this.all);

  final List<LostSession> all;

  @override
  State<_Choose> createState() => _ChooseState();
}

class _ChooseState extends State<_Choose> {
  late final Set<String> _picked = {for (final s in widget.all) s.id};

  Future<void> _open() async {
    final window = context.window, deps = context.deps;
    final ids = [
      for (final s in widget.all)
        if (_picked.contains(s.id)) s,
    ];
    window.closePopup();
    if (!await window.did(deps.read<LostCubit>().reopen([for (final s in ids) s.id]))) return;
    // Those of this window's folder are shown in it, once they are there.
    final here = [
      for (final s in ids)
        if (s.place == window.state.place) s,
    ];
    final sessions = deps.read<SessionsCubit>(), terms = deps.read<TerminalsCubit>();
    bool isThere(LostSession s) => terms.find(s.id) != null || sessions.find(SessionRef(thisNode, s.id)) != null;
    for (var i = 0; i < 60 && !here.every(isThere); i++) {
      await Future<void>.delayed(const Duration(milliseconds: 50));
    }
    if (window.isClosed) return;
    for (final s in here.where(isThere)) {
      s.kind == SessionKind.chat ? window.openSession(SessionRef(thisNode, s.id)) : window.showTerminal(s.id);
    }
  }

  @override
  Widget build(BuildContext context) {
    final devices = context.read<DevicesCubit>(), n = _picked.length;
    return DialogFrame(
      title: 'Open again',
      actions: [
        Btn('Cancel', small: true, onTap: context.window.closePopup),
        Btn(
          n == 1 ? 'Open 1' : 'Open $n',
          small: true,
          kind: BtnKind.primary,
          autofocus: true,
          onTap: n == 0 ? null : () => unawaited(_open()),
        ),
      ],
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Text('Chats go on where they were. Terminals get a new shell.', style: Tx.rowMuted),
          const SizedBox(height: 8),
          Flexible(
            child: ListView(
              shrinkWrap: true,
              children: [
                for (final s in widget.all)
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
      ),
    );
  }
}
