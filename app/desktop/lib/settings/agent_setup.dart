// Agent setup: a table of what every agent reads. A click on a mark gives or
// takes it; a click on a name opens the row.

import 'dart:async';

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../kit/kit.dart';
import '../state/settings.dart';
import '../state/setup.dart';
import '../state/window.dart';
import 'parts.dart';
import 'setup_dialogs.dart';

abstract final class SetupSettings {
  static const allAgents = Setting<bool>('setup.allAgents', false);
}

class AgentSetupSection extends StatefulWidget {
  const AgentSetupSection({super.key});

  @override
  State<AgentSetupSection> createState() => _AgentSetupSectionState();
}

class _AgentSetupSectionState extends State<AgentSetupSection> {
  String? _open;
  bool _managed = false;

  @override
  void initState() {
    super.initState();
    unawaited(context.read<SetupCubit>().refresh().then((_) {}, onError: (_) {}));
  }

  @override
  Widget build(BuildContext context) {
    final settings = context.watch<SettingsCubit>(), window = context.window;
    final setup = context.watch<SetupCubit>(), now = setup.state;
    final all = settings.get(SetupSettings.allAgents);
    final agents = [
      for (final a in now.agents)
        if (all || a.present) a,
    ];

    List<Widget> table(String title, SetupKind kind) {
      final own = [
        for (final r in now.rows)
          if (r.kind == kind) r,
      ];
      return [
        _TableHead(title, agents),
        for (final r in own) ...[
          _TableRow(
            r,
            agents: agents,
            open: _open == '$kind${r.name}',
            onOpen: () => setState(() => _open = _open == '$kind${r.name}' ? null : '$kind${r.name}'),
            onMark: (agent) => _mark(setup, r, agent),
          ),
          if (_open == '$kind${r.name}') _RowDetails(r, setup),
        ],
        if (own.isEmpty)
          SizedBox(
            height: 34,
            child: Align(
              alignment: Alignment.centerLeft,
              child: Text('None in the folders these agents read.', style: Tx.rowMuted),
            ),
          ),
      ];
    }

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Container(
          padding: const EdgeInsets.symmetric(vertical: 6),
          decoration: BoxDecoration(
            border: Border(bottom: BorderSide(color: Ink.line)),
          ),
          child: Row(
            spacing: 10,
            children: [
              if (now.project.isNotEmpty)
                Seg(
                  name: 'Where',
                  items: [const SegItem('Global'), SegItem('Project: ${now.project}')],
                  index: now.inProject ? 1 : 0,
                  onPick: (i) => window.did(setup.look(project: i == 1)),
                ),
              const Spacer(),
              Text('beta', style: ui(12, color: Ink.muted)),
              Btn('Refresh', small: true, onTap: () => window.did(setup.refresh(), 'Read the folders again')),
              Btn('Install skills…', small: true, kind: BtnKind.primary, onTap: () => installSkills(window, setup)),
            ],
          ),
        ),
        if (now.trouble.isNotEmpty)
          Padding(
            padding: const EdgeInsets.symmetric(vertical: 14),
            child: Text(now.trouble, style: Tx.rowMuted),
          ),
        if (now.trouble.isEmpty) ...[
          const SetSwitch('Show all agents', SetupSettings.allAgents),
          const SizedBox(height: 18),
          ...table('Skills', SetupKind.skill),
          ...table('Rules', SetupKind.rule),
          Container(
            constraints: const BoxConstraints(minHeight: 40),
            decoration: BoxDecoration(
              border: Border(bottom: BorderSide(color: Ink.line)),
            ),
            child: Row(
              children: [
                Expanded(child: Text('● reads it   ○ does not   ≠ different copy   ? not known', style: Tx.rowMuted)),
                Btn('Add a rule', small: true, onTap: () => editRule(window, setup)),
              ],
            ),
          ),
          ...table('Subagents', SetupKind.subagent),
          Row(
            children: [
              Expanded(
                child: now.managed.isEmpty
                    ? const SizedBox(height: 40)
                    : Tap(
                        onTap: () => setState(() => _managed = !_managed),
                        radius: 4,
                        builder: (_, _) => SizedBox(
                          height: 40,
                          child: Row(
                            spacing: 9,
                            children: [
                              PdIcon(_managed ? Ic.down : Ic.right, size: 14, color: PdColors.text),
                              Text('Managed by Claude Code (${now.managed.length})', style: Tx.body),
                            ],
                          ),
                        ),
                      ),
              ),
              if (now.keepsBackups) Btn('Backups…', small: true, onTap: () => showBackups(window, setup)),
            ],
          ),
          if (_managed)
            for (final name in now.managed)
              Container(
                height: 30,
                padding: const EdgeInsets.only(left: 23),
                alignment: Alignment.centerLeft,
                child: Text(name, style: Tx.rowMuted),
              ),
        ],
      ],
    );
  }

  Future<void> _mark(SetupCubit setup, SetupRow r, SetupAgent agent) => switch (r.marks[agent.id]) {
    SetupMark.on => changeSetup(
      context.window,
      setup,
      GiveTo(r, agent, on: false),
      title: 'Remove ${r.name} from ${agent.name}?',
    ),
    SetupMark.differs => changeSetup(
      context.window,
      setup,
      KeepMain(r),
      title: 'Keep one copy?',
      text: '${agent.name} has a copy of ${r.name} with other content. It gets the main copy.',
    ),
    _ => changeSetup(context.window, setup, GiveTo(r, agent, on: true), title: 'Give ${r.name} to ${agent.name}?'),
  };
}

double _column(int agents) => agents > 5 ? 56 : 74;

class _TableHead extends StatelessWidget {
  const _TableHead(this.title, this.agents);

  final String title;
  final List<SetupAgent> agents;

  @override
  Widget build(BuildContext context) => Container(
    height: 28,
    decoration: BoxDecoration(
      border: Border(bottom: BorderSide(color: Ink.line)),
    ),
    child: Row(
      children: [
        Expanded(
          child: Text(title, style: ui(11.5, color: Ink.muted)),
        ),
        for (final a in agents)
          SizedBox(
            width: _column(agents.length),
            child: Text(
              a.head,
              style: ui(11.5, color: Ink.muted),
              textAlign: TextAlign.center,
              softWrap: false,
            ),
          ),
      ],
    ),
  );
}

class _TableRow extends StatelessWidget {
  const _TableRow(this.row, {required this.agents, required this.open, required this.onOpen, required this.onMark});

  final SetupRow row;
  final List<SetupAgent> agents;
  final bool open;
  final VoidCallback onOpen;
  final ValueChanged<SetupAgent> onMark;

  static const _words = {
    SetupMark.on: 'reads it',
    SetupMark.off: 'does not read it',
    SetupMark.differs: 'has a different copy',
    SetupMark.unknown: 'not known',
  };

  @override
  Widget build(BuildContext context) => Container(
    height: 34,
    decoration: BoxDecoration(
      color: open ? context.accent.soft : null,
      border: Border(bottom: BorderSide(color: Ink.line)),
    ),
    child: Row(
      children: [
        Expanded(
          child: Tap(
            onTap: onOpen,
            selected: open,
            radius: 4,
            builder: (_, s) => SizedBox(
              height: 33,
              child: Row(
                spacing: 6,
                children: [
                  Flexible(
                    child: Text(
                      row.name,
                      style: Tx.body.copyWith(decoration: s.hovered ? TextDecoration.underline : null),
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                    ),
                  ),
                  if (row.isDivided) Text('2 copies', style: ui(12, color: Ink.muted)),
                  if (row.locked.isNotEmpty) Text('read only', style: ui(12, color: Ink.muted)),
                ],
              ),
            ),
          ),
        ),
        for (final a in agents)
          SizedBox(
            width: _column(agents.length),
            child: Center(
              child: Tap(
                onTap: row.locked.isEmpty ? () => onMark(a) : null,
                label: '${a.name} ${_words[row.marks[a.id] ?? SetupMark.unknown]}: ${row.name}',
                radius: 12,
                builder: (_, s) => Container(
                  width: 24,
                  height: 24,
                  alignment: Alignment.center,
                  decoration: s.hovered && s.enabled ? BoxDecoration(color: Ink.hover, shape: BoxShape.circle) : null,
                  child: ExcludeSemantics(child: _Mark(row.marks[a.id] ?? SetupMark.unknown)),
                ),
              ),
            ),
          ),
      ],
    ),
  );
}

class _Mark extends StatelessWidget {
  const _Mark(this.mark);

  final SetupMark mark;

  @override
  Widget build(BuildContext context) => switch (mark) {
    SetupMark.differs => Text(
      '≠',
      style: ui(13, w: FontWeight.w600, color: Ink.warn),
    ),
    SetupMark.unknown => Text('?', style: ui(13, color: Ink.muted)),
    final m => Container(
      width: 11,
      height: 11,
      decoration: BoxDecoration(
        shape: BoxShape.circle,
        color: m == SetupMark.on ? PdColors.ok : null,
        border: m == SetupMark.on ? null : Border.all(color: Ink.muted, width: 1.3),
      ),
    ),
  };
}

/// Under a row: where it is, where it came from, what it says.
class _RowDetails extends StatelessWidget {
  const _RowDetails(this.row, this.setup);

  final SetupRow row;
  final SetupCubit setup;

  @override
  Widget build(BuildContext context) {
    final r = row, window = context.window, path = r.path, rule = r.kind == SetupKind.rule;
    Widget line(String name, String text, List<Widget> buttons) => SizedBox(
      height: 30,
      child: Row(
        spacing: 6,
        children: [
          SizedBox(width: 58, child: Text(name, style: Tx.rowMuted)),
          Expanded(
            child: Text(text, style: Tx.row, maxLines: 1, overflow: TextOverflow.ellipsis),
          ),
          ...buttons,
        ],
      ),
    );
    return Container(
      padding: const EdgeInsets.fromLTRB(12, 8, 12, 10),
      decoration: BoxDecoration(
        color: PdColors.low,
        border: Border(bottom: BorderSide(color: Ink.line)),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            spacing: 6,
            children: [
              Expanded(
                child: Text(
                  path,
                  style: mono(11.5, color: Ink.muted),
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                ),
              ),
              if (rule && r.locked.isEmpty) ...[
                Btn('Edit…', small: true, onTap: () => editRule(window, setup, r)),
                Btn(
                  'Give to all',
                  small: true,
                  tip: 'Every agent in the table gets this rule',
                  onTap: () => changeSetup(window, setup, GiveAll(r), title: 'Give ${r.name} to all?'),
                ),
              ],
              if (r.locked.isEmpty)
                Btn(
                  'Delete…',
                  small: true,
                  kind: BtnKind.danger,
                  onTap: () => changeSetup(
                    window,
                    setup,
                    DeleteRow(r),
                    title: 'Delete ${r.name}?',
                    text: rule
                        ? 'No agent reads it afterwards.'
                        : 'No agent reads it afterwards. The folder goes to the Trash.',
                  ),
                ),
            ],
          ),
          if (r.source.isNotEmpty)
            line('Source', r.locked.isEmpty ? 'Installed from ${r.source}' : r.locked, [
              if (r.locked.isEmpty)
                Btn('Update…', small: true, onTap: () => installSkills(window, setup, from: r.source)),
            ]),
          line('Text', r.about, [Btn('Open', small: true, onTap: () => showSetupText(window, r))]),
        ],
      ),
    );
  }
}
