// Editor, Terminal and Updates.

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../data/caps.dart';
import '../data/models.dart';
import '../dialogs/dialogs.dart';
import '../kit/kit.dart';
import '../state/links.dart';
import '../state/settings.dart';
import '../state/shell_command.dart';
import '../state/tools.dart';
import '../state/window.dart';
import '../state/work.dart';
import 'parts.dart';

abstract final class ToolSettings {
  /// Format JSON and Minify JSON read it.
  static const sortKeys = Setting<bool>('editor.sortKeys', false, keep: true);
  static const command = Setting<String>('terminal.command', 'claude', keep: true);
  static const markFailed = Setting<bool>('terminal.markFailed', true, keep: true);

  /// CPU and memory in the status bar.
  static const meters = Setting<bool>('status.meters', false, keep: true);
}

class EditorSection extends StatelessWidget {
  const EditorSection({super.key});

  @override
  Widget build(BuildContext context) => const Column(
    crossAxisAlignment: CrossAxisAlignment.stretch,
    children: [
      SetSize('Text size', Settings.editorSize),
      SetSwitch('Wrap long lines', Settings.wordWrap),
      SetSwitch('Sort keys on format and minify JSON', ToolSettings.sortKeys),
    ],
  );
}

class TerminalSection extends StatefulWidget {
  const TerminalSection({super.key});

  @override
  State<TerminalSection> createState() => _TerminalSectionState();
}

class _TerminalSectionState extends State<TerminalSection> {
  late final _command = TextEditingController(text: context.read<SettingsCubit>().get(ToolSettings.command));

  @override
  void dispose() {
    _command.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final settings = context.watch<SettingsCubit>(), cli = context.watch<ShellCommand>().state, on = cli.isNotEmpty;
    final command = context.read<ShellCommand>(), window = context.window;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        const SetSize('Text size', Settings.terminalSize),
        SetRow(
          'Command for a new agent',
          note: 'Empty goes back to claude',
          children: [
            SizedBox(
              width: 240,
              child: Field(
                controller: _command,
                name: 'Command for a new agent',
                hint: 'claude',
                code: true,
                onChanged: (v) => settings.set(ToolSettings.command, v.trim().isEmpty ? 'claude' : v.trim()),
              ),
            ),
          ],
        ),
        const SetSwitch('Mark failed commands', ToolSettings.markFailed, note: 'New terminals only'),
        if (context.can(Cap.load)) const SetSwitch('Meters in the status bar', ToolSettings.meters),
        SetRow(
          'playdown command',
          note: on ? cli : 'Open a folder from any terminal: playdown .',
          noteIsCode: on,
          value: on ? 'Installed' : null,
          children: [
            Btn(
              on ? 'Uninstall' : 'Install',
              small: true,
              onTap: () => window.did(on ? command.uninstall() : command.install()),
            ),
          ],
        ),
      ],
    );
  }
}

class UpdatesSection extends StatelessWidget {
  const UpdatesSection({super.key});

  Future<void> _restart(BuildContext context) async {
    final window = context.window, updates = context.read<UpdatesCubit>(), engine = context.read<EngineCubit>();
    final sessions = context.read<SessionsCubit>();
    if (!await restartApp(window, updates.state.latest, updates.restartNote)) return;
    final busy = await window.orSay(updates.restart().then((ids) => (ids,)));
    if (busy == null) return;
    if (busy.$1 case final ids?) {
      final n = ids.length;
      final yes = await askFirst(
        window,
        title: 'Agents are still working',
        text: '$n ${n == 1 ? 'session stops' : 'sessions stop'}. Chats can be resumed.',
        yes: 'Stop and restart',
        danger: true,
      );
      if (yes) await window.did(updates.restart(force: true));
      return;
    }
    // The new app brings a new engine, which waits its turn.
    if (sessions.state.isNotEmpty) engine.newer();
  }

  @override
  Widget build(BuildContext context) {
    final updates = context.watch<UpdatesCubit>(), now = updates.state, latest = now.latest;
    final engine = context.watch<EngineCubit>(), window = context.window, deps = context.deps;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        switch (now.step) {
          UpdateStep.none => SetRow(
            'Playdown ${now.version}',
            note: 'Checks only when you click',
            value: now.checked ? 'Up to date' : null,
            children: [Btn('Check for update', small: true, onTap: () => window.did(updates.check()))],
          ),
          UpdateStep.checking => SetRow(
            'Playdown ${now.version}',
            children: [Text('Checking…', style: ui(12, color: Ink.muted))],
          ),
          UpdateStep.found => SetRow(
            '$latest is available',
            note: now.byHand ? 'This copy has to be replaced by hand' : 'A restart finishes it',
            children: [
              if (now.byHand)
                Btn(
                  'Open the download page',
                  small: true,
                  onTap: () => openInBrowser(deps, window, 'https://github.com/z-alamsyah/playdown/releases/latest'),
                )
              else
                Btn(
                  'Update to $latest',
                  small: true,
                  kind: BtnKind.primary,
                  onTap: () => window.did(updates.install()),
                ),
            ],
          ),
          UpdateStep.loading => SetRow(
            'Downloading $latest',
            children: const [Btn('Updating…', small: true, onTap: null)],
          ),
          UpdateStep.ready => SetRow(
            '$latest is installed',
            note: updates.restartNote,
            children: [Btn('Restart to finish', small: true, kind: BtnKind.primary, onTap: () => _restart(context))],
          ),
        },
        if (engine.state == EngineState.updateWaiting)
          SetRow(
            'Engine update',
            note: 'Waits until no sessions are open',
            children: [
              Btn(
                'Restart engine',
                small: true,
                onTap: () async {
                  final n = context.read<SessionsCubit>().state.where((s) => s.state == SessionState.work).length;
                  final yes = await askFirst(
                    window,
                    title: 'Restart the engine?',
                    text: n == 0 ? 'Chats can be resumed.' : '$n working sessions stop. Chats can be resumed.',
                    yes: 'Restart',
                    danger: true,
                  );
                  if (yes) startEngine(deps);
                },
              ),
            ],
          ),
      ],
    );
  }
}
