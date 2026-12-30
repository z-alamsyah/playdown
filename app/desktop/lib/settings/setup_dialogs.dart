// The dialogs of Agent setup: what a removal does, a rule, the backups,
// skills from a repository.

import 'package:flutter/widgets.dart';

import '../kit/kit.dart';
import '../state/setup.dart';
import '../state/sources.dart' show Refused;
import '../state/window.dart';

/// Plans [change], shows what it does when that is not simple, and does it.
Future<void> changeSetup(
  WindowCubit window,
  SetupCubit setup,
  SetupChange change, {
  required String title,
  String text = '',
}) async {
  final plan = await window.orSay(setup.plan(change));
  if (plan == null) return;
  if (plan.blocked.isNotEmpty) return window.toast(plan.blocked, bad: true);
  if (!plan.simple) {
    final yes = await askFirst(window, title: title, yes: plan.yes, danger: plan.destructive, child: _Plan(plan, text));
    if (!yes) return;
  }
  final said = await window.orSay(setup.apply(plan));
  if (said != null) window.toast(said);
}

class _Plan extends StatelessWidget {
  const _Plan(this.plan, this.text);

  final SetupPlan plan;
  final String text;

  @override
  Widget build(BuildContext context) {
    Widget row(String text, [TextStyle? style]) => Padding(
      padding: const EdgeInsets.only(top: 4),
      child: Text(text, style: style),
    );
    return Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        if (text.isNotEmpty) row(text),
        if (plan.steps.isNotEmpty) ...[
          if (text.isNotEmpty) const SizedBox(height: 8),
          Container(
            padding: const EdgeInsets.symmetric(horizontal: 9, vertical: 5),
            constraints: const BoxConstraints(maxHeight: 180),
            decoration: BoxDecoration(color: Ink.pit, borderRadius: BorderRadius.circular(5)),
            child: SingleChildScrollView(child: Text(plan.steps.join('\n'), style: mono(11.5))),
          ),
          const SizedBox(height: 6),
        ],
        if (plan.after.isNotEmpty) row('Read by afterwards: ${plan.after.join(', ')}'),
        if (plan.lost.isNotEmpty) row('No longer read by: ${plan.lost.join(', ')}'),
        for (final w in plan.warnings) row(w, ui(12.5, color: Ink.warn)),
        const SizedBox(height: 6),
        Text('Backup first, in ~/.playdown/backups/agentcfg', style: Tx.small),
      ],
    );
  }
}

void showSetupText(WindowCubit window, SetupRow r) => window.open(
  Popup(
    'setupText',
    dim: true,
    (context) => DialogFrame(
      title: r.name,
      width: 520,
      actions: [Btn('Close', small: true, autofocus: true, onTap: context.window.closePopup)],
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: 8,
        children: [
          Text(r.path, style: mono(11.5, color: Ink.muted)),
          Container(
            padding: const EdgeInsets.all(12),
            constraints: const BoxConstraints(maxHeight: 420),
            decoration: BoxDecoration(color: Ink.pit, borderRadius: BorderRadius.circular(6)),
            child: SingleChildScrollView(child: Text(r.text.isEmpty ? r.about : r.text, style: Tx.code)),
          ),
        ],
      ),
    ),
  ),
);

void showBackups(WindowCubit window, SetupCubit setup) => window.open(
  Popup('backups', dim: true, (context) {
    final all = setup.state.backups;
    return DialogFrame(
      title: 'Backups',
      width: 520,
      actions: [Btn('Close', small: true, autofocus: true, onTap: window.closePopup)],
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          if (all.isEmpty) const Text('None yet. Every change here makes one.'),
          Flexible(
            child: ListView(
              shrinkWrap: true,
              children: [
                for (final b in all)
                  Container(
                    height: 36,
                    decoration: BoxDecoration(
                      border: Border(bottom: BorderSide(color: Ink.line)),
                    ),
                    child: Row(
                      spacing: 10,
                      children: [
                        SizedBox(width: 90, child: Text(b.when, style: Tx.rowMuted)),
                        Expanded(
                          child: Text(b.what, style: Tx.row, maxLines: 1, overflow: TextOverflow.ellipsis),
                        ),
                        Btn(
                          'Restore',
                          small: true,
                          onTap: () async {
                            final yes = await askFirst(
                              window,
                              title: 'Restore ${b.when}?',
                              text: 'As it was before: ${b.what}. The current files are backed up first.',
                              yes: 'Restore',
                            );
                            if (yes) {
                              await window.did(setup.restore(b), 'Done. Some agents only notice in a new session.');
                            }
                          },
                        ),
                      ],
                    ),
                  ),
              ],
            ),
          ),
          const SizedBox(height: 8),
          Text('Last 50 are kept', style: Tx.small),
        ],
      ),
    );
  }),
);

/// Adds a rule, or changes [old].
void editRule(WindowCubit window, SetupCubit setup, [SetupRow? old]) =>
    window.open(Popup('rule', dim: true, stays: true, (_) => _RuleForm(setup, old)));

class _RuleForm extends StatefulWidget {
  const _RuleForm(this.setup, this.old);

  final SetupCubit setup;
  final SetupRow? old;

  @override
  State<_RuleForm> createState() => _RuleFormState();
}

class _RuleFormState extends State<_RuleForm> {
  late final _title = TextEditingController(text: widget.old?.name);
  late final _text = TextEditingController(text: widget.old?.text);
  late final _agents = [
    for (final a in widget.setup.state.agents)
      if (a.present) a,
  ];
  late final _for = {
    for (final (i, a) in _agents.indexed)
      if (widget.old == null ? i < 3 : const {SetupMark.on, SetupMark.differs}.contains(widget.old!.marks[a.id])) a.id,
  };
  bool _leaving = false;

  @override
  void dispose() {
    _title.dispose();
    _text.dispose();
    super.dispose();
  }

  bool get _ok => _title.text.trim().isNotEmpty && _text.text.trim().isNotEmpty && _for.isNotEmpty;
  bool get _changed => _title.text != (widget.old?.name ?? '') || _text.text != (widget.old?.text ?? '');

  void _cancel() => _changed && !_leaving ? setState(() => _leaving = true) : context.window.closePopup();

  Future<void> _save() async {
    final window = context.window, old = widget.old, title = _title.text.trim();
    // Those that are not in the table keep it.
    final others = [
      for (final MapEntry(:key, :value) in old?.marks.entries ?? const <MapEntry<String, SetupMark>>[])
        if (value == SetupMark.on && _agents.every((a) => a.id != key)) key,
    ];
    window.closePopup();
    await changeSetup(
      window,
      widget.setup,
      PutRule(title, _text.text.trim(), [..._for, ...others], old),
      title: old == null ? 'Add “$title”?' : 'Change “${old.name}”?',
    );
  }

  @override
  Widget build(BuildContext context) => DialogFrame(
    title: _leaving ? 'Discard what you typed?' : (widget.old == null ? 'Add a rule' : 'Edit the rule'),
    actions: [
      if (_leaving) ...[
        Btn('Cancel', small: true, onTap: () => setState(() => _leaving = false)),
        Btn('Discard', small: true, kind: BtnKind.danger, onTap: _cancel),
      ] else ...[
        Btn('Cancel', small: true, onTap: _cancel),
        Btn('Save', small: true, kind: BtnKind.primary, onTap: _ok ? _save : null),
      ],
    ],
    child: _leaving
        ? null
        : Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Text('Title', style: Tx.small),
              const SizedBox(height: 4),
              Field(controller: _title, name: 'Title', autofocus: true, onChanged: (_) => setState(() {})),
              const SizedBox(height: 10),
              Text('Text', style: Tx.small),
              const SizedBox(height: 4),
              Field(
                controller: _text,
                name: 'Text',
                hint: 'Start with a verb. One line, under 60 characters.',
                lines: 3,
                onChanged: (_) => setState(() {}),
              ),
              const SizedBox(height: 10),
              Text('For', style: Tx.small),
              const SizedBox(height: 4),
              Wrap(
                spacing: 14,
                runSpacing: 4,
                children: [
                  for (final a in _agents)
                    _Check(
                      a.name,
                      _for.contains(a.id),
                      () => setState(() => _for.contains(a.id) ? _for.remove(a.id) : _for.add(a.id)),
                    ),
                ],
              ),
            ],
          ),
  );
}

class _Check extends StatelessWidget {
  const _Check(this.text, this.on, this.onTap, {this.note = ''});

  final String text, note;
  final bool on;
  final VoidCallback? onTap;

  @override
  Widget build(BuildContext context) => Semantics(
    checked: on,
    child: Tap(
      onTap: onTap,
      radius: 4,
      builder: (_, s) => SizedBox(
        height: 26,
        child: Row(
          mainAxisSize: MainAxisSize.min,
          spacing: 6,
          children: [
            PdIcon(on ? Ic.checkbox : Ic.checkoff, size: 16, color: on ? PdColors.primary : Ink.muted),
            Text(text, style: s.enabled ? Tx.row : Tx.rowMuted),
            if (note.isNotEmpty) Text(note, style: ui(12, color: Ink.muted)),
          ],
        ),
      ),
    ),
  );
}

/// Skills from a repository: address, fetch, choose, install.
void installSkills(WindowCubit window, SetupCubit setup, {String from = ''}) =>
    window.open(Popup('install', dim: true, stays: true, (_) => _InstallForm(setup, from)));

class _InstallForm extends StatefulWidget {
  const _InstallForm(this.setup, this.from);

  final SetupCubit setup;
  final String from;

  @override
  State<_InstallForm> createState() => _InstallFormState();
}

class _InstallFormState extends State<_InstallForm> {
  late final _from = TextEditingController(text: widget.from);
  late final _setup = widget.setup;
  List<RepoSkill>? _skills;
  bool _fetching = false, _installed = false;
  String _trouble = '';
  final _picked = <String>{};

  @override
  void dispose() {
    if (!_installed) _setup.forgetFetch();
    _from.dispose();
    super.dispose();
  }

  Future<void> _fetch() async {
    setState(() {
      _trouble = '';
      _fetching = true;
    });
    List<RepoSkill>? got;
    var trouble = '';
    try {
      got = await _setup.fetch(_from.text.trim());
      if (got.isEmpty) trouble = 'No skill was found there: no folder with a SKILL.md.';
    } on Refused catch (e) {
      trouble = e.words;
    }
    if (!mounted) return;
    setState(() {
      _fetching = false;
      _trouble = trouble;
      if (trouble.isNotEmpty) return;
      _skills = got;
      _picked.addAll([
        for (final s in got!)
          if (!s.isThere && s.blocked.isEmpty) s.name,
      ]);
    });
  }

  Future<void> _install() async {
    final window = context.window;
    final picks = [
      for (final s in _skills!)
        if (_picked.contains(s.name)) s,
    ];
    _installed = true;
    window.closePopup();
    final said = await window.orSay(_setup.install(picks));
    if (said != null) window.toast(said);
  }

  @override
  Widget build(BuildContext context) {
    final n = _picked.length, skills = _skills;
    return DialogFrame(
      title: skills != null ? 'Choose skills' : 'Install skills',
      actions: [
        Btn('Cancel', small: true, onTap: context.window.closePopup),
        if (skills != null)
          Btn(
            n == 1 ? 'Install' : 'Install $n skills',
            small: true,
            kind: BtnKind.primary,
            onTap: n == 0 ? null : _install,
          )
        else
          Btn(
            _fetching ? 'Fetching…' : 'Fetch',
            small: true,
            kind: BtnKind.primary,
            onTap: _fetching || _from.text.trim().isEmpty ? null : _fetch,
          ),
      ],
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          if (skills == null) ...[
            Field(
              controller: _from,
              name: 'Where the skills are',
              hint: 'acme/skills or a link',
              autofocus: true,
              onChanged: (_) => setState(() => _trouble = ''),
              onSubmitted: (_) => _from.text.trim().isEmpty ? null : _fetch(),
            ),
            const SizedBox(height: 8),
            if (_trouble.isNotEmpty)
              Text(_trouble, style: ui(12.5, color: Ink.bad))
            else
              Text(
                'Skills are instructions and scripts your agents run. Playdown does not scan them.',
                style: Tx.rowMuted,
              ),
          ] else
            Flexible(
              child: ListView(
                shrinkWrap: true,
                children: [
                  for (final s in skills) ...[
                    Align(
                      alignment: Alignment.centerLeft,
                      child: _Check(
                        s.name,
                        _picked.contains(s.name),
                        s.blocked.isEmpty
                            ? () => setState(
                                () => _picked.contains(s.name) ? _picked.remove(s.name) : _picked.add(s.name),
                              )
                            : null,
                        note: s.blocked.isNotEmpty
                            ? 'cannot be installed'
                            : (s.isThere ? 'installed, gets replaced' : 'new'),
                      ),
                    ),
                    Padding(
                      padding: const EdgeInsets.only(left: 22, bottom: 6),
                      child: Text(s.blocked.isEmpty ? s.about : s.blocked, style: Tx.small),
                    ),
                  ],
                ],
              ),
            ),
        ],
      ),
    );
  }
}
