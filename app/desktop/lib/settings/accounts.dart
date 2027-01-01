// One card for each account, with its limits; one choice of who reads those;
// and the other providers that have a login here.

import 'dart:async';

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../data/models.dart' show Limit;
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

  // ---- who reads the limits ----

  /// Whether quota-axi is there, after asking to install it, and Node.js for it.
  Future<bool> _reader() async {
    final accounts = context.read<AccountsCubit>(), window = context.window;
    if (accounts.state.reader) return true;
    if (accounts.state.needsNode) {
      if (!accounts.state.brew) {
        window.toast('quota-axi needs Node.js 22.19 or newer, from nodejs.org', bad: true);
        return false;
      }
      final node = await askFirst(
        window,
        title: 'Install Node.js?',
        text: 'quota-axi needs it. Homebrew installs it.',
        yes: 'Install',
      );
      if (!node || !await window.did(accounts.installNode()) || accounts.state.needsNode) return false;
    }
    final yes = await askFirst(
      window,
      title: 'Install quota-axi?',
      text: 'It reads the limits of your accounts. About 5 MB from npm.',
      yes: 'Install',
    );
    return yes && await window.did(accounts.installReader(on: true)) && accounts.state.reader;
  }

  static int _from(Accounts now) => now.reader && (now.quota?.on ?? false) ? 2 : (now.statusLine ? 1 : 0);

  Future<void> _read(int from) async {
    final accounts = context.read<AccountsCubit>(), window = context.window;
    if (from == _from(accounts.state) || from == 2 && !await _reader()) return;
    final now = accounts.state, quota = now.quota ?? const Provider('claude', 'Claude Code');
    // The new one first: if it cannot, the old one goes on.
    if (from == 2 && !quota.on && !await window.did(accounts.connect(quota, on: true))) return;
    if (from == 1 && !now.statusLine && !await window.did(accounts.connectClaude(on: true))) return;
    if (from != 2 && quota.on && !await window.did(accounts.connect(quota, on: false))) return;
    if (from != 1 && now.statusLine) await window.did(accounts.connectClaude(on: false));
  }

  Future<void> _connect(Provider p, bool on) async {
    final accounts = context.read<AccountsCubit>(), window = context.window;
    if (on && !await _reader()) return;
    await window.did(accounts.connect(p, on: on));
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

  Widget _allow(VoidCallback onTap) => Btn('Allow…', small: true, kind: BtnKind.primary, onTap: onTap);

  Widget _default(Accounts now, List<Limit> limits) {
    final cubit = context.read<AccountsCubit>(), window = context.window, quota = now.quota;
    final locked = now.reader && quota != null && quota.on && quota.locked;
    final (title, note) = switch (now.claude) {
      null => ('Claude Code', 'Checking…'),
      ClaudeState.missing => ('Claude Code', 'Not found on this computer'),
      ClaudeState.signedOut => ('Claude Code', 'Not logged in'),
      ClaudeState.ready => (
        now.account.isEmpty ? 'Claude Code' : now.account,
        locked ? 'Login is in the Keychain' : ['Default account', if (now.plan.isNotEmpty) now.plan].join(' · '),
      ),
    };
    return _Card(
      title,
      note: note,
      limits: now.claude == ClaudeState.ready ? limits : const [],
      menu: [MenuItem('Check again', onTap: _checked)],
      children: [
        if (locked) _allow(() => window.did(cubit.unlock(quota))),
        if (now.claude == ClaudeState.signedOut)
          Btn('Log in', small: true, kind: BtnKind.primary, onTap: () => signIn(context)),
      ],
    );
  }

  Widget _extra(ExtraAccount a, bool reader) => _Card(
    a.name,
    note: a.locked ? 'Login is in the Keychain' : a.folder,
    limits: a.limits,
    menu: [
      MenuItem('Check again', onTap: _checked),
      const MenuLine(),
      MenuItem('Remove', danger: true, onTap: () => _remove(a)),
    ],
    children: [
      if (a.locked)
        _allow(() => context.window.did(context.read<AccountsCubit>().unlockAccount(a)))
      // Without the reader nobody can say who is signed in.
      else if (!a.signedIn)
        Btn('Log in', small: true, kind: reader ? BtnKind.primary : BtnKind.plain, onTap: () => signIn(context, a)),
    ],
  );

  Widget _new(Accounts now) => _Box(
    child: Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: 6,
      children: [
        Row(
          spacing: 6,
          children: [
            Expanded(
              child: Field(controller: _name, name: 'Name or folder', autofocus: true, onSubmitted: (_) => _typed()),
            ),
            Btn('Add', small: true, kind: BtnKind.primary, onTap: _typed),
            Btn('Cancel', small: true, onTap: () => setState(() => _adding = _wrong = false)),
          ],
        ),
        Text(
          _wrong ? 'Use a short name (letters, digits, - or _) or a folder path.' : 'work → ~/.claude-work',
          style: ui(12, line: 16, color: _wrong ? Ink.bad : Ink.muted),
        ),
        for (final folder in now.found)
          Row(
            children: [
              Expanded(child: Text(folder, style: mono(11.5, line: 16))),
              Btn('Add', small: true, onTap: () => _add(folder)),
            ],
          ),
      ],
    ),
  );

  Widget _source(Accounts now) {
    final cubit = context.read<AccountsCubit>(), from = _from(now);
    return _Card(
      'Claude Code limits',
      note: now.busy.isNotEmpty
          ? now.busy
          : switch (from) {
              1 => 'Updated after each answer in a terminal',
              2 => 'quota-axi ${now.readerVersion}'.trim(),
              _ => 'Status line edits ~/.claude/settings.json, and keeps a backup',
            },
      menu: [
        if (now.reader && now.busy.isEmpty)
          MenuItem('Uninstall quota-axi', onTap: () => context.window.did(cubit.installReader(on: false))),
      ],
      children: [
        if (now.busy.isNotEmpty)
          Btn('Stop', small: true, onTap: cubit.stop)
        else
          Seg(
            name: 'Read limits from',
            small: true,
            items: const [SegItem('Off'), SegItem('Status line'), SegItem('quota-axi')],
            index: from,
            onPick: (i) => unawaited(_read(i)),
          ),
      ],
    );
  }

  Widget _provider(Provider p, bool reader) => _Card(
    p.name,
    note: p.on && p.locked
        ? 'Login is in the Keychain'
        : p.on
        ? (p.note.isEmpty ? 'Connected' : p.note)
        : (p.found ? 'Login found' : (reader ? 'No login on this computer' : 'Needs quota-axi')),
    children: [
      if (p.on && p.locked) _allow(() => context.window.did(context.read<AccountsCubit>().unlock(p))),
      if (p.on || p.found || !reader) Switcher(name: p.name, on: p.on, onChanged: (on) => unawaited(_connect(p, on))),
    ],
  );

  @override
  Widget build(BuildContext context) {
    final now = context.watch<AccountsCubit>().state, limits = context.watch<LimitsCubit>().state;
    final here = [
      for (final p in now.providers)
        if (_all || p.on || p.found) p,
    ];
    final more = _all || here.length < now.providers.length;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        _Group(
          'Claude Code',
          first: true,
          link: _adding ? null : ('Add account', () => setState(() => _adding = true)),
        ),
        if (_adding) _new(now),
        _default(now, limits),
        for (final a in now.extra) _extra(a, now.reader),
        const _Group('Read limits from'),
        _source(now),
        _Group(
          'Other providers',
          link: !more
              ? null
              : (_all ? 'Show fewer' : 'Show all ${now.providers.length}', () => setState(() => _all = !_all)),
        ),
        if (here.isEmpty) Text('No login of another provider was found.', style: ui(12.5, color: Ink.muted)),
        for (final p in here) _provider(p, now.reader),
        const SizedBox(height: 10),
        Text('Read on this Mac, kept in memory, sent nowhere.', style: Tx.small),
      ],
    );
  }
}

/// 'CLAUDE CODE', and what can be done there at the end of the line.
class _Group extends StatelessWidget {
  const _Group(this.text, {this.first = false, this.link});

  final String text;
  final bool first;
  final (String, VoidCallback)? link;

  @override
  Widget build(BuildContext context) => Row(
    crossAxisAlignment: CrossAxisAlignment.end,
    children: [
      Expanded(child: SetGroup(text, first: first)),
      if (link case (final words, final onTap))
        Padding(
          padding: const EdgeInsets.only(bottom: 5),
          child: Tap(
            onTap: onTap,
            builder: (context, s) => Text(
              words,
              style: ui(
                12,
                color: context.accent.main,
              ).copyWith(decoration: s.hovered ? TextDecoration.underline : null),
            ),
          ),
        ),
    ],
  );
}

class _Box extends StatelessWidget {
  const _Box({required this.child});

  final Widget child;

  @override
  Widget build(BuildContext context) => Container(
    margin: const EdgeInsets.only(bottom: 6),
    padding: const EdgeInsets.fromLTRB(12, 9, 8, 9),
    decoration: BoxDecoration(
      color: PdColors.elev,
      border: Border.all(color: Ink.line),
      borderRadius: BorderRadius.circular(8),
    ),
    child: child,
  );
}

/// One account: who, how much is used, and the rest behind •••.
class _Card extends StatelessWidget {
  const _Card(this.title, {this.note = '', this.limits = const [], this.menu = const [], this.children = const []});

  final String title, note;
  final List<Limit> limits;
  final List<MenuEntry> menu;
  final List<Widget> children;

  @override
  Widget build(BuildContext context) => _Box(
    child: Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Row(
          spacing: 8,
          children: [
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(title, style: Tx.strong, maxLines: 1, overflow: TextOverflow.ellipsis),
                  if (note.isNotEmpty) Text(note, style: ui(12, line: 16, color: Ink.muted)),
                ],
              ),
            ),
            ...children,
            if (menu.isNotEmpty)
              Builder(
                builder: (context) =>
                    IconBtn(Ic.dots, 'More of $title', onTap: () => showMenuUnder(context, menu, end: true)),
              ),
          ],
        ),
        if (limits.isNotEmpty)
          Padding(
            padding: const EdgeInsets.only(top: 9, right: 4, bottom: 2),
            child: Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              spacing: 18,
              children: [for (final l in limits) Expanded(child: _Used(l))],
            ),
          ),
      ],
    ),
  );
}

class _Used extends StatelessWidget {
  const _Used(this.limit);

  final Limit limit;

  @override
  Widget build(BuildContext context) => Column(
    crossAxisAlignment: CrossAxisAlignment.stretch,
    spacing: 4,
    children: [
      Row(
        children: [
          Expanded(
            child: Text(limit.name, style: Tx.row, maxLines: 1, overflow: TextOverflow.ellipsis),
          ),
          Text('${limit.used}% used', style: Tx.row),
        ],
      ),
      Bar(limit.used / 100),
      if (limit.note.isNotEmpty) Text(limit.note, style: ui(12, color: Ink.muted)),
    ],
  );
}
