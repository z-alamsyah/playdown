// The form that starts an agent.

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../data/models.dart';
import '../dialogs/pointed.dart';
import '../kit/kit.dart';
import '../state/terminals.dart';
import '../state/window.dart';
import '../state/work.dart';

/// What to do, folder, model, mode. It starts the agent with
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
  final _prompt = TextEditingController();
  late bool _terminal = widget.inTerminal;
  late Place? _place = context.window.state.place;
  String _model = 'Opus 5.5', _mode = 'default';

  @override
  void dispose() {
    _prompt.dispose();
    super.dispose();
  }

  void _start() {
    final place = _place, window = context.window;
    if (place == null) return;
    final prompt = _prompt.text.trim(), sessions = context.read<SessionsCubit>();
    final term = _terminal ? context.read<TerminalsCubit>().open(place, name: 'claude') : null;
    final ref = sessions.start(
      place: place,
      // A terminal session has no chat to send the prompt to.
      prompt: _terminal ? '' : prompt,
      name: _terminal ? (prompt.isEmpty ? 'claude' : prompt.split('\n').first) : null,
      model: _model,
      effort: _model.startsWith('Haiku') ? '' : 'High',
      mode: _mode,
      kind: _terminal ? SessionKind.terminal : SessionKind.chat,
      terminal: term,
    );
    window.closePopup();
    window.openSession(ref);
  }

  @override
  Widget build(BuildContext context) {
    final devices = context.watch<DevicesCubit>(), onPage = context.win((w) => w.view == MainView.sessions);
    final places = [
      for (final p in context.watch<PlacesCubit>().state)
        if (devices.find(p.node)?.isUp ?? false) p,
    ];
    _place ??= places.firstOrNull;
    Widget label(String text) => Padding(
      padding: const EdgeInsets.only(bottom: 4),
      child: Text(text, style: ui(12, color: Ink.muted)),
    );
    return CallbackShortcuts(
      bindings: {const SingleActivator(LogicalKeyboardKey.enter, meta: true): _start},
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
            const SizedBox(height: 10),
            Row(
              spacing: 8,
              children: [
                for (final field in [
                  (
                    'Model',
                    _model,
                    const [('Opus 5.5', 'Opus'), ('Sonnet 5.5', 'Sonnet'), ('Haiku 5.5', 'Haiku')],
                    (String v) => _model = v,
                  ),
                  ('Mode', _mode, agentModes, (String v) => _mode = v),
                ])
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.stretch,
                      children: [
                        label(field.$1),
                        SelectField<String>(
                          name: field.$1,
                          width: double.infinity,
                          value: field.$2,
                          choices: field.$3,
                          onPick: (v) => setState(() => field.$4(v)),
                        ),
                      ],
                    ),
                  ),
              ],
            ),
            const SizedBox(height: 10),
            label('First message'),
            Field(
              controller: _prompt,
              hint: 'What should Claude do?',
              name: 'First message',
              lines: 3,
              autofocus: true,
            ),
            const SizedBox(height: 10),
            Row(
              children: [
                Text('Open as', style: ui(12, color: Ink.muted)),
                const SizedBox(width: 9),
                Seg(
                  small: true,
                  name: 'Open as',
                  items: const [SegItem('Chat'), SegItem('Terminal')],
                  index: _terminal ? 1 : 0,
                  onPick: (i) => setState(() => _terminal = i == 1),
                ),
              ],
            ),
            const SizedBox(height: 14),
            Row(
              mainAxisAlignment: MainAxisAlignment.end,
              spacing: 8,
              children: [
                Btn('Cancel', onTap: context.window.closePopup),
                Btn('Start', keys: '⌘↩', kind: BtnKind.primary, onTap: _place == null ? null : _start),
              ],
            ),
          ],
        ),
      ),
    );
  }
}
