// The form that starts an agent.

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../data/caps.dart';
import '../data/models.dart';
import '../dialogs/pointed.dart';
import '../kit/kit.dart';
import '../state/terminals.dart';
import '../state/window.dart';
import '../state/work.dart';

/// Folder, mode, chat or terminal. The rest is said in the chat. It starts the agent with
/// SessionsCubit.start and opens it with WindowCubit.openSession.
class NewAgentPopover extends StatefulWidget {
  const NewAgentPopover({super.key, this.inTerminal = false});

  /// Claude Code in a terminal instead of a chat.
  final bool inTerminal;

  @override
  State<NewAgentPopover> createState() => _NewAgentPopoverState();
}

/// The modes as the chat names them.
const agentModes = [('default', 'Ask first'), ('acceptEdits', 'Accept edits'), ('plan', 'Plan')];

class _NewAgentPopoverState extends State<NewAgentPopover> {
  late bool _asTerminal = widget.inTerminal;
  late Place? _place = context.window.state.place;
  String _mode = 'default';

  /// An engine without chats has them in a terminal only.
  bool get _terminal => _asTerminal || !context.read<Caps>().has(Cap.chat, _place?.node);

  Future<void> _start() async {
    final place = _place, window = context.window, sessions = context.read<SessionsCubit>();
    final terms = context.read<TerminalsCubit>();
    if (place == null) return;
    window.closePopup();
    final term = _terminal ? await window.orSay(terms.open(place, name: 'claude', agent: true)) : null;
    if (_terminal && term == null) return;
    final ref = await window.orSay(
      sessions.start(
        place: place,
        name: _terminal ? 'claude' : null,
        mode: _mode,
        kind: _terminal ? SessionKind.terminal : SessionKind.chat,
        terminal: term,
      ),
    );
    if (ref != null) window.openSession(ref);
  }

  @override
  Widget build(BuildContext context) {
    final devices = context.watch<DevicesCubit>(), onPage = context.win((w) => w.view == MainView.sessions);
    final places = [
      for (final p in context.watch<PlacesCubit>().state)
        if (devices.find(p.node)?.isUp ?? false) p,
    ];
    _place ??= places.firstOrNull;
    final chats = context.can(Cap.chat, _place?.node);
    Widget label(String text) => Padding(
      padding: const EdgeInsets.only(bottom: 4),
      child: Text(text, style: ui(12, color: Ink.muted)),
    );
    return CallbackShortcuts(
      bindings: {
        for (final meta in [false, true]) SingleActivator(LogicalKeyboardKey.enter, meta: meta): _start,
      },
      child: PointedBox(
        side: onPage ? PointSide.above : PointSide.below,
        width: onPage ? 264 : 300,
        title: 'New agent',
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            label('Folder'),
            SelectField<Place?>(
              name: 'Folder',
              width: double.infinity,
              value: _place,
              choices: [for (final p in places) (p, devices.placeName(p))],
              onPick: (p) => setState(() => _place = p),
            ),
            if (chats) ...[
              const SizedBox(height: 10),
              label('Mode'),
              SelectField<String>(
                name: 'Mode',
                width: double.infinity,
                value: _mode,
                choices: agentModes,
                onPick: (v) => setState(() => _mode = v),
              ),
              const SizedBox(height: 12),
              Row(
                children: [
                  Text('Open as', style: ui(12, color: Ink.muted)),
                  const SizedBox(width: 9),
                  Seg(
                    small: true,
                    name: 'Open as',
                    items: const [SegItem('Chat'), SegItem('Terminal')],
                    index: _terminal ? 1 : 0,
                    onPick: (i) => setState(() => _asTerminal = i == 1),
                  ),
                ],
              ),
            ],
            const SizedBox(height: 14),
            Row(
              mainAxisAlignment: MainAxisAlignment.end,
              spacing: 8,
              children: [
                Btn('Cancel', onTap: context.window.closePopup),
                Btn('Start', keys: '↵', kind: BtnKind.primary, autofocus: true, onTap: _place == null ? null : _start),
              ],
            ),
          ],
        ),
      ),
    );
  }
}
