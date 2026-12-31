import 'dart:async';

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../kit/kit.dart';
import '../sessions/actions.dart' show signIn;
import '../state/accounts.dart';
import '../state/window.dart';
import '../state/work.dart';
import 'parts.dart';

class AccountsSection extends StatefulWidget {
  const AccountsSection({super.key});

  @override
  State<AccountsSection> createState() => _AccountsSectionState();
}

class _AccountsSectionState extends State<AccountsSection> {
  final _name = TextEditingController();
  bool _adding = false, _wrong = false, _all = false;

  @override
  void dispose() {
    _name.dispose();
    super.dispose();
  }

  @override
  void initState() {
    super.initState();
    // What the engine says may take a moment, so it is asked for only here.
    unawaited(context.read<AccountsCubit>().check().then((_) {}, onError: (_) {}));
  }

  void _checked() => context.window.did(context.read<AccountsCubit>().check(), 'Checked just now');

  Future<void> _add(String folder) async {
    final ok = await context.window.did(context.read<AccountsCubit>().add(folder));
    if (!ok || !mounted) return;
    _name.clear();
    setState(() => _adding = _wrong = false);
  }

  void _typed() {
    final folder = accountFolder(_name.text);
    folder == null ? setState(() => _wrong = true) : _add(folder);
  }

  Future<void> _remove(ExtraAccount a) async {
    final accounts = context.read<AccountsCubit>(), window = context.window;
    final yes = await askFirst(
      window,
      title: 'Remove “${a.name}”?',
      text: 'Playdown forgets the account. ${a.folder} stays.',
      yes: 'Remove',
      danger: true,
    );
    if (yes) await window.did(accounts.remove(a));
  }

  Widget _provider(Provider p, [String? name]) => SetRow(
    name ?? p.name,
    value: p.on && p.locked
        ? 'Login is in the Keychain'
        : p.on
        ? (p.note.isEmpty ? 'Connected' : p.note)
        : (p.found
              ? 'Login found'
              : (context.read<AccountsCubit>().state.reader ? 'Not set up on this computer' : 'Not known yet')),
    children: [
      if (p.on && p.locked)
        Btn(
          'Allow…',
          small: true,
          kind: BtnKind.primary,
          onTap: () => context.window.did(context.read<AccountsCubit>().unlock(p)),
        ),
      if (p.found || p.on)
        Btn(
          p.on ? 'Disconnect' : 'Connect',
          small: true,
          onTap: () => context.window.did(context.read<AccountsCubit>().connect(p, on: !p.on)),
        ),
    ],
  );

  @override
  Widget build(BuildContext context) {
    final cubit = context.watch<AccountsCubit>(), now = cubit.state, limits = context.watch<LimitsCubit>();
    final claude = now.claude, line = now.statusLine, reader = now.reader, window = context.window;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        const SetGroup('Claude Code', first: true),
        switch (claude) {
          null => const SetRow('Claude Code', value: 'Checking…'),
          ClaudeState.ready => SetRow(
            [now.account, now.plan].where((t) => t.isNotEmpty).join(' · '),
            note: 'Default account, ~/.claude',
            value: 'Logged in',
            children: [Btn('Check again', small: true, onTap: _checked)],
          ),
          ClaudeState.signedOut => SetRow(
            'Claude Code',
            value: 'Not logged in',
            children: [
              Btn('Check again', small: true, onTap: _checked),
              Btn('Log in', small: true, kind: BtnKind.primary, onTap: () => signIn(context)),
            ],
          ),
          ClaudeState.missing => SetRow(
            'Claude Code',
            note: 'Claude Code was not found on this computer.',
            children: [Btn('Check again', small: true, onTap: _checked)],
          ),
        },
        if (claude == ClaudeState.ready) ...[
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
          if (reader)
            if (now.quota case final quota?) _provider(quota, 'Plan limits with quota-axi'),
          SetRow(
            'Plan limits in the status line',
            note: 'Edits ~/.claude/settings.json, keeps a backup',
            children: [
              Btn(
                line ? 'Disconnect' : 'Connect',
                small: true,
                onTap: () => window.did(cubit.connectClaude(on: !line)),
              ),
            ],
          ),
        ],
        const SetGroup('Extra accounts'),
        for (final a in now.extra)
          SetRow(
            a.name,
            note: a.folder,
            noteIsCode: true,
            value: a.locked ? 'Login is in the Keychain' : (a.signedIn ? 'Login found' : 'No login yet'),
            children: [
              if (a.locked)
                Btn('Allow…', small: true, kind: BtnKind.primary, onTap: () => window.did(cubit.unlockAccount(a)))
              else if (!a.signedIn)
                Btn('Log in', small: true, kind: BtnKind.primary, onTap: () => signIn(context, a)),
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
          for (final folder in now.found)
            SetRow(
              'Found on this computer',
              note: folder,
              noteIsCode: true,
              children: [Btn('Add', small: true, onTap: () => _add(folder))],
            ),
        ],
        const SetGroup('Other providers'),
        for (final p in _all ? now.providers : now.providers.take(2)) _provider(p),
        SetRow(
          '${now.providers.length} providers',
          children: [
            if (now.providers.length > 2)
              Btn(
                _all ? 'Show fewer' : 'Show all ${now.providers.length}',
                small: true,
                onTap: () => setState(() => _all = !_all),
              ),
            Btn('Check again', small: true, onTap: _checked),
          ],
        ),
        const SetGroup('Limit reader'),
        SetRow(
          'quota-axi ${now.readerVersion}'.trim(),
          note: reader
              ? 'Reads plan limits'
              : (now.needsNode
                    ? 'Needs Node.js 22.19 or newer${now.brew ? '' : ', from nodejs.org'}'
                    : 'About 5 MB from npm'),
          value: now.busy.isNotEmpty ? now.busy : (reader ? 'Installed' : null),
          children: [
            if (now.busy.isNotEmpty)
              Btn('Stop', small: true, onTap: cubit.stop)
            else if (!reader && now.needsNode && now.brew)
              Btn('Install Node.js', small: true, onTap: () => window.did(cubit.installNode()))
            else
              Btn(
                reader ? 'Uninstall' : 'Install',
                small: true,
                onTap: !reader && now.needsNode ? null : () => window.did(cubit.installReader(on: !reader)),
              ),
          ],
        ),
        const SizedBox(height: 14),
        Text('Read on this Mac, kept in memory, sent nowhere. Only connected providers are read.', style: Tx.small),
      ],
    );
  }
}
