// Editor, Terminal and Updates.

import 'dart:async';

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../data/models.dart';
import '../dialogs/dialogs.dart';
import '../kit/kit.dart';
import '../state/settings.dart';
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
  static const cli = Setting<bool>('cli.installed', true);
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
    final settings = context.watch<SettingsCubit>(), cli = settings.get(ToolSettings.cli);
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
        const SetSwitch('Meters in the status bar', ToolSettings.meters),
        SetRow(
          'playdown command',
          note: cli ? '/opt/homebrew/bin/playdown' : 'Open a folder from any terminal',
          noteIsCode: cli,
          value: cli ? 'Installed' : null,
          children: [
            Btn(cli ? 'Uninstall' : 'Install', small: true, onTap: () => settings.set(ToolSettings.cli, !cli)),
          ],
        ),
      ],
    );
  }
}

enum _Update { none, checking, found, loading, ready }

/// Kept over a change of section: a download goes on.
const _update = Setting<_Update>('updates.step', _Update.none);
const _version = Setting<String>('updates.version', '1.0.0');

class UpdatesSection extends StatelessWidget {
  const UpdatesSection({super.key});

  @override
  Widget build(BuildContext context) {
    final settings = context.watch<SettingsCubit>(), step = settings.get(_update), version = settings.get(_version);
    final engine = context.watch<EngineCubit>(), window = context.window, deps = context.deps;
    void later(int ms, _Update to) => Timer(Duration(milliseconds: ms), () {
      if (!settings.isClosed) settings.set(_update, to);
    });
    void check() {
      settings.set(_update, _Update.checking);
      later(900, version == '1.0.0' ? _Update.found : _Update.none);
    }

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        switch (step) {
          _Update.none => SetRow(
            'Playdown $version',
            note: 'Checks only when you click',
            value: 'Up to date',
            children: [Btn('Check for update', small: true, onTap: check)],
          ),
          _Update.checking => SetRow(
            'Playdown $version',
            children: [Text('Checking…', style: ui(12, color: Ink.muted))],
          ),
          _Update.found => SetRow(
            '1.1.0 is available',
            note: 'Sessions keep running; a restart finishes it',
            children: [
              Btn(
                'Update to 1.1.0',
                small: true,
                kind: BtnKind.primary,
                onTap: () {
                  settings.set(_update, _Update.loading);
                  later(1500, _Update.ready);
                },
              ),
            ],
          ),
          _Update.loading => const SetRow(
            'Downloading 1.1.0',
            children: [
              SizedBox(width: 150, child: Bar(.62)),
              Btn('Updating…', small: true, onTap: null),
            ],
          ),
          _Update.ready => SetRow(
            '1.1.0 is installed',
            note: 'The engine keeps your sessions running',
            children: [
              Btn(
                'Restart to finish',
                small: true,
                kind: BtnKind.primary,
                onTap: () async {
                  if (!await restartApp(window, '1.1.0')) return;
                  settings
                    ..set(_version, '1.1.0')
                    ..set(_update, _Update.none);
                  // The new app brings a new engine, which waits its turn.
                  engine.show(EngineState.updateWaiting);
                },
              ),
            ],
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
