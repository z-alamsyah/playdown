import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../dialogs/start.dart';
import '../kit/kit.dart';
import '../state/settings.dart';
import '../state/window.dart';
import '../state/work.dart';
import 'parts.dart';

abstract final class AccountSettings {
  static const statusLine = Setting<bool>('accounts.statusLine', true, keep: true);

  /// Name, folder, whether a login is there.
  static const extra = Setting<List<(String, String, bool)>>('accounts.extra', [('work', '~/.claude-work', true)]);
  static const providers = Setting<List<String>>('accounts.providers', []);
  static const reader = Setting<bool>('accounts.reader', true, keep: true);
}

const _others = [
  'Amp', 'Aider', 'Augment', 'Cline', 'Copilot', 'Continue', 'Crush', 'Droid', 'Gemini', 'Goose', 'Grok', //
  'Kilo', 'Kimi', 'OpenCode', 'Qwen', 'Roo', 'Warp',
];

class AccountsSection extends StatefulWidget {
  const AccountsSection({super.key});

  @override
  State<AccountsSection> createState() => _AccountsSectionState();
}

class _AccountsSectionState extends State<AccountsSection> {
  final _name = TextEditingController();
  bool _adding = false, _wrong = false, _all = false;

  static const _found = ('client', '~/.claude-client');

  @override
  void dispose() {
    _name.dispose();
    super.dispose();
  }

  void _checked() => context.window.toast('Checked just now');

  void _add(String name, String folder) {
    final settings = context.read<SettingsCubit>(), now = settings.get(AccountSettings.extra);
    if (now.every((a) => a.$2 != folder)) settings.set(AccountSettings.extra, [...now, (name, folder, false)]);
    _name.clear();
    setState(() => _adding = _wrong = false);
  }

  void _typed() {
    final v = _name.text.trim();
    if (RegExp(r'^[A-Za-z0-9_-]{1,24}$').hasMatch(v)) return _add(v, '~/.claude-$v');
    if (RegExp(r'^[~/][^\s]*[^\s/]$').hasMatch(v)) return _add(v.split('/').last, v);
    setState(() => _wrong = true);
  }

  Future<void> _remove((String, String, bool) a) async {
    final settings = context.read<SettingsCubit>();
    final yes = await askFirst(
      context.window,
      title: 'Remove “${a.$1}”?',
      text: 'Playdown forgets the account. ${a.$2} stays.',
      yes: 'Remove',
      danger: true,
    );
    if (!yes) return;
    settings.set(AccountSettings.extra, [
      for (final x in settings.get(AccountSettings.extra))
        if (x != a) x,
    ]);
  }

  Widget _provider(SettingsCubit settings, String name, {required bool found}) {
    final on = settings.get(AccountSettings.providers), connected = on.contains(name);
    return SetRow(
      name,
      value: connected ? 'Connected' : (found ? 'Login found' : 'Not set up on this computer'),
      children: [
        if (found)
          Btn(
            connected ? 'Disconnect' : 'Connect',
            small: true,
            onTap: () => settings.set(AccountSettings.providers, [
              for (final x in on)
                if (x != name) x,
              if (!connected) name,
            ]),
          ),
      ],
    );
  }

  @override
  Widget build(BuildContext context) {
    final settings = context.watch<SettingsCubit>(), limits = context.watch<LimitsCubit>();
    final claude = settings.get(claudeState), line = settings.get(AccountSettings.statusLine);
    final extra = settings.get(AccountSettings.extra), reader = settings.get(AccountSettings.reader);
    void ok() => settings.set(claudeState, ClaudeState.ready);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        const SetGroup('Claude Code', first: true),
        switch (claude) {
          ClaudeState.ready => SetRow(
            'dina@example.com · ${limits.plan}',
            note: 'Default account, ~/.claude',
            value: 'Logged in',
            children: [Btn('Check again', small: true, onTap: _checked)],
          ),
          ClaudeState.signedOut => SetRow(
            'Claude Code',
            value: 'Not logged in',
            children: [Btn('Log in', small: true, kind: BtnKind.primary, onTap: ok)],
          ),
          ClaudeState.missing => SetRow(
            'Claude Code',
            note: 'Claude Code was not found on this computer.',
            children: [Btn('Check again', small: true, onTap: ok)],
          ),
        },
        if (claude == ClaudeState.ready) ...[
          if (line)
            for (final l in limits.state)
              SetRow(
                l.name,
                value: l.note,
                children: [
                  SizedBox(width: 180, child: Bar(l.left / 100, low: l.left < 20)),
                  SizedBox(
                    width: 62,
                    child: Text('${l.left}% left', style: Tx.row, textAlign: TextAlign.right),
                  ),
                ],
              ),
          SetRow(
            'Plan limits in the status line',
            note: 'Edits ~/.claude/settings.json, keeps a backup',
            children: [
              Btn(
                line ? 'Disconnect' : 'Connect',
                small: true,
                onTap: () => settings.set(AccountSettings.statusLine, !line),
              ),
            ],
          ),
        ],
        const SetGroup('Extra accounts'),
        for (final a in extra)
          SetRow(
            a.$1,
            note: a.$2,
            noteIsCode: true,
            value: a.$3 ? 'Login found' : 'No login yet',
            children: [
              if (!a.$3)
                Btn(
                  'Log in',
                  small: true,
                  kind: BtnKind.primary,
                  onTap: () =>
                      settings.set(AccountSettings.extra, [for (final x in extra) x == a ? (a.$1, a.$2, true) : x]),
                ),
              Btn('Remove', small: true, kind: BtnKind.danger, onTap: () => _remove(a)),
            ],
          ),
        if (!_adding)
          SetRow(
            'Another Claude Code account',
            children: [Btn('Add account', small: true, onTap: () => setState(() => _adding = true))],
          )
        else ...[
          SetRow(
            'Name or folder',
            note: _wrong ? 'Use a short name (letters, digits, - or _) or a folder path.' : 'work → ~/.claude-work',
            bad: _wrong,
            children: [
              SizedBox(
                width: 180,
                child: Field(controller: _name, name: 'Name or folder', autofocus: true, onSubmitted: (_) => _typed()),
              ),
              Btn('Add', small: true, kind: BtnKind.primary, onTap: _typed),
              Btn('Cancel', small: true, onTap: () => setState(() => _adding = _wrong = false)),
            ],
          ),
          if (extra.every((a) => a.$2 != _found.$2))
            SetRow(
              'Found on this computer',
              note: _found.$2,
              noteIsCode: true,
              children: [Btn('Add', small: true, onTap: () => _add(_found.$1, _found.$2))],
            ),
        ],
        const SetGroup('Other providers'),
        _provider(settings, 'Codex', found: true),
        _provider(settings, 'Cursor', found: false),
        if (_all)
          for (final p in _others) _provider(settings, p, found: false),
        SetRow(
          '${_others.length + 2} providers',
          children: [
            Btn(
              _all ? 'Show fewer' : 'Show all ${_others.length + 2}',
              small: true,
              onTap: () => setState(() => _all = !_all),
            ),
            Btn('Check again', small: true, onTap: _checked),
          ],
        ),
        const SetGroup('Limit reader'),
        SetRow(
          'quota-axi 0.1.74',
          note: reader ? 'Reads plan limits. In ~/.playdown/tools' : 'About 5 MB from npm',
          value: reader ? 'Installed' : null,
          children: [
            Btn(
              reader ? 'Uninstall' : 'Install',
              small: true,
              onTap: () => settings.set(AccountSettings.reader, !reader),
            ),
          ],
        ),
        const SizedBox(height: 14),
        Text('Read on this Mac, kept in memory, sent nowhere. Only connected providers are read.', style: Tx.small),
      ],
    );
  }
}
