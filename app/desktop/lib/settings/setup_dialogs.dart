// The dialogs of Agent setup: what a removal does, a rule, the backups,
// skills from a repository.

import 'dart:async';

import 'package:flutter/widgets.dart';

import '../kit/kit.dart';
import '../state/window.dart';
import 'setup_state.dart';

/// Shows what taking [r] from an agent does; true to go on.
Future<bool> removeFrom(SetupActions acts, SetupRow r, int agent, String name) {
  final readers = [
    for (final (i, a) in setupAgents.indexed)
      if (i != agent && r.marks[i] == 'y') a,
  ];
  Widget row(String text) => Padding(padding: const EdgeInsets.only(top: 4), child: Text(text));
  return askFirst(
    acts.window,
    title: 'Remove ${r.name} from $name?',
    yes: 'Remove',
    danger: true,
    child: Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Container(
          padding: const EdgeInsets.symmetric(horizontal: 9, vertical: 5),
          decoration: BoxDecoration(color: Ink.pit, borderRadius: BorderRadius.circular(5)),
          child: Text(
            'delete ${r.kind == SetupKind.rule ? 'rule' : 'link'}  ${setupPath(r, agent)}',
            style: mono(11.5),
          ),
        ),
        const SizedBox(height: 6),
        if (readers.isNotEmpty) row('Read by afterwards: ${readers.join(', ')}'),
        row('No longer read by: $name'),
        const SizedBox(height: 6),
        Text('Backup first, in ~/.playdown/backups/agentcfg', style: Tx.small),
      ],
    ),
  );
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
          Text(setupPath(r, 0), style: mono(11.5, color: Ink.muted)),
          Container(
            padding: const EdgeInsets.all(12),
            decoration: BoxDecoration(color: Ink.pit, borderRadius: BorderRadius.circular(6)),
            child: Text(r.text, style: Tx.code),
          ),
        ],
      ),
    ),
  ),
);

void showBackups(WindowCubit window, SetupActions acts) => window.open(
  Popup('backups', dim: true, (context) {
    final all = acts.settings.get(SetupSettings.backups);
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
                            if (yes) acts.restore(b);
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
void editRule(WindowCubit window, SetupActions acts, [SetupRow? old]) =>
    window.open(Popup('rule', dim: true, stays: true, (_) => _RuleForm(acts, old)));

class _RuleForm extends StatefulWidget {
  const _RuleForm(this.acts, this.old);

  final SetupActions acts;
  final SetupRow? old;

  @override
  State<_RuleForm> createState() => _RuleFormState();
}

class _RuleFormState extends State<_RuleForm> {
  late final _title = TextEditingController(text: widget.old?.name);
  late final _text = TextEditingController(text: widget.old?.text);
  late final List<bool> _for = [
    for (var i = 0; i < setupAgents.length; i++) widget.old == null ? i < 3 : widget.old!.marks[i] == 'y',
  ];
  bool _leaving = false;

  @override
  void dispose() {
    _title.dispose();
    _text.dispose();
    super.dispose();
  }

  bool get _ok => _title.text.trim().isNotEmpty && _text.text.trim().isNotEmpty && _for.contains(true);
  bool get _changed => _title.text != (widget.old?.name ?? '') || _text.text != (widget.old?.text ?? '');

  void _cancel() => _changed && !_leaving ? setState(() => _leaving = true) : context.window.closePopup();

  void _save() {
    final old = widget.old, acts = widget.acts;
    final row = (
      kind: SetupKind.rule,
      name: _title.text.trim(),
      text: _text.text.trim(),
      source: '',
      marks: '${[for (final on in _for) on ? 'y' : 'n'].join()}${old?.marks.substring(setupAgents.length) ?? 'nn'}',
    );
    context.window.closePopup();
    old == null
        ? acts.add(row)
        : acts.change('Edited the rule “${old.name}”', [for (final x in acts.rows) x == old ? row : x]);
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
                  for (final (i, a) in setupAgents.indexed)
                    _Check(a.replaceAll('Antigrav.', 'Antigravity'), _for[i], () => setState(() => _for[i] = !_for[i])),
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
void installSkills(WindowCubit window, SetupActions acts, {String from = ''}) =>
    window.open(Popup('install', dim: true, stays: true, (_) => _InstallForm(acts, from)));

class _InstallForm extends StatefulWidget {
  const _InstallForm(this.acts, this.from);

  final SetupActions acts;
  final String from;

  @override
  State<_InstallForm> createState() => _InstallFormState();
}

class _InstallFormState extends State<_InstallForm> {
  late final _from = TextEditingController(text: widget.from);
  Timer? _fetching;
  bool _fetched = false, _none = false;
  final _picked = <String>{};

  static const _skills = [
    ('release-notes', 'Write release notes from the changelog.'),
    ('changelog', 'Keep CHANGELOG.md up to date.'),
    ('sql-style', 'How SQL is written here.'),
  ];

  @override
  void dispose() {
    _fetching?.cancel();
    _from.dispose();
    super.dispose();
  }

  void _fetch() => setState(() {
    _none = false;
    _fetching = Timer(const Duration(milliseconds: 1200), () {
      setState(() {
        _fetching = null;
        _none = !_from.text.contains('/');
        _fetched = !_none;
        if (_fetched) _picked.add('changelog');
      });
    });
  });

  void _install() {
    final acts = widget.acts, n = _picked.length;
    acts.change('Installed $n ${n == 1 ? 'skill' : 'skills'}', [
      for (final r in acts.rows)
        if (r.kind != SetupKind.skill || !_picked.contains(r.name)) r,
      for (final (name, text) in _skills)
        if (_picked.contains(name))
          (kind: SetupKind.skill, name: name, text: text, source: _from.text.trim(), marks: 'yyynnnn'),
    ]);
    context.window.closePopup();
  }

  @override
  Widget build(BuildContext context) {
    final there = {
      for (final r in widget.acts.rows)
        if (r.kind == SetupKind.skill) r.name,
    };
    final n = _picked.length;
    return DialogFrame(
      title: _fetched ? 'Choose skills' : 'Install skills',
      actions: [
        Btn('Cancel', small: true, onTap: context.window.closePopup),
        if (_fetched)
          Btn(
            n == 1 ? 'Install' : 'Install $n skills',
            small: true,
            kind: BtnKind.primary,
            onTap: n == 0 ? null : _install,
          )
        else
          Btn(
            _fetching == null ? 'Fetch' : 'Fetching…',
            small: true,
            kind: BtnKind.primary,
            onTap: _fetching != null || _from.text.trim().isEmpty ? null : _fetch,
          ),
      ],
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          if (!_fetched) ...[
            Field(
              controller: _from,
              name: 'Where the skills are',
              hint: 'acme/skills or a link',
              autofocus: true,
              onChanged: (_) => setState(() => _none = false),
              onSubmitted: (_) => _from.text.trim().isEmpty ? null : _fetch(),
            ),
            const SizedBox(height: 8),
            if (_none)
              Text('No skill was found there: no folder with a SKILL.md.', style: ui(12.5, color: Ink.bad))
            else
              Text(
                'Skills are instructions and scripts your agents run. Playdown does not scan them.',
                style: Tx.rowMuted,
              ),
          ] else
            for (final (name, text) in _skills) ...[
              Align(
                alignment: Alignment.centerLeft,
                child: _Check(
                  name,
                  _picked.contains(name),
                  () => setState(() => _picked.contains(name) ? _picked.remove(name) : _picked.add(name)),
                  note: there.contains(name) ? 'installed, gets replaced' : 'new',
                ),
              ),
              Padding(
                padding: const EdgeInsets.only(left: 22, bottom: 6),
                child: Text(text, style: Tx.small),
              ),
            ],
        ],
      ),
    );
  }
}
