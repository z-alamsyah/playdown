// Agent setup: a table of what every agent reads. A click on a mark gives or
// takes it; a click on a name opens the row.

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../kit/kit.dart';
import '../state/settings.dart';
import '../state/window.dart';
import 'parts.dart';
import 'setup_dialogs.dart';
import 'setup_state.dart';

class AgentSetupSection extends StatefulWidget {
  const AgentSetupSection({super.key});

  @override
  State<AgentSetupSection> createState() => _AgentSetupSectionState();
}

class _AgentSetupSectionState extends State<AgentSetupSection> {
  String? _open;
  bool _managed = false;

  @override
  Widget build(BuildContext context) {
    final settings = context.watch<SettingsCubit>(), window = context.window;
    final acts = SetupActions(settings, window), rows = acts.rows;
    final project = settings.get(SetupSettings.project);
    final agents = [...setupAgents, if (settings.get(SetupSettings.allAgents)) ...moreAgents];

    List<Widget> table(String title, SetupKind kind) {
      final own = [
        for (final r in rows)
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
            onMark: (agent) => _mark(acts, r, agent),
          ),
          if (_open == '$kind${r.name}') _RowDetails(r, acts),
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
              Seg(
                name: 'Where',
                items: const [SegItem('Global'), SegItem('Project: web-app')],
                index: project ? 1 : 0,
                onPick: (i) => settings.set(SetupSettings.project, i == 1),
              ),
              const Spacer(),
              Text('beta', style: ui(12, color: Ink.muted)),
              Btn('Refresh', small: true, onTap: () => window.toast('Read the folders again')),
              Btn('Install skills…', small: true, kind: BtnKind.primary, onTap: () => installSkills(window, acts)),
            ],
          ),
        ),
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
              Btn('Add a rule', small: true, onTap: () => editRule(window, acts)),
            ],
          ),
        ),
        ...table('Subagents', SetupKind.subagent),
        Row(
          children: [
            Expanded(
              child: Tap(
                onTap: () => setState(() => _managed = !_managed),
                radius: 4,
                builder: (_, _) => SizedBox(
                  height: 40,
                  child: Row(
                    spacing: 9,
                    children: [
                      PdIcon(_managed ? Ic.down : Ic.right, size: 14, color: PdColors.text),
                      Text('Managed by Claude Code (4)', style: Tx.body),
                    ],
                  ),
                ),
              ),
            ),
            Btn('Backups…', small: true, onTap: () => showBackups(window, acts)),
          ],
        ),
        if (_managed)
          for (final name in const ['general-purpose', 'Explore', 'Plan', 'statusline-setup'])
            Container(
              height: 30,
              padding: const EdgeInsets.only(left: 23),
              alignment: Alignment.centerLeft,
              child: Text(name, style: Tx.rowMuted),
            ),
      ],
    );
  }

  Future<void> _mark(SetupActions acts, SetupRow r, int agent) async {
    final name = [...setupAgents, ...moreAgents][agent].replaceAll('Antigrav.', 'Antigravity');
    switch (r.marks[agent]) {
      case 'y':
        if (await removeFrom(acts, r, agent, name)) acts.mark(r, agent, 'n', 'Removed ${r.name} from $name');
      case 'd':
        final yes = await askFirst(
          acts.window,
          title: 'Keep one copy?',
          text: '$name has a copy of ${r.name} with other content. It gets the main copy.',
          yes: 'Use the main copy',
        );
        if (yes) acts.mark(r, agent, 'y', 'One copy of ${r.name}');
      default:
        acts.mark(r, agent, 'y', 'Gave ${r.name} to $name');
    }
  }
}

double _column(int agents) => agents > 5 ? 56 : 74;

class _TableHead extends StatelessWidget {
  const _TableHead(this.title, this.agents);

  final String title;
  final List<String> agents;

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
              a,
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
  final List<String> agents;
  final bool open;
  final VoidCallback onOpen;
  final ValueChanged<int> onMark;

  static const _words = {'y': 'reads it', 'n': 'does not read it', 'd': 'has a different copy', 'u': 'not known'};

  @override
  Widget build(BuildContext context) => Container(
    height: 34,
    decoration: BoxDecoration(
      color: open ? PdColors.sc : null,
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
                  if (row.marks.contains('d')) Text('2 copies', style: ui(12, color: Ink.muted)),
                  if (row.kind == SetupKind.subagent) Text('read only', style: ui(12, color: Ink.muted)),
                ],
              ),
            ),
          ),
        ),
        for (final (i, name) in agents.indexed)
          SizedBox(
            width: _column(agents.length),
            child: Center(
              child: Tap(
                // Subagents belong to Claude Code alone.
                onTap: row.kind == SetupKind.subagent ? null : () => onMark(i),
                label: '$name ${_words[row.marks[i]]}: ${row.name}',
                radius: 12,
                builder: (_, s) => Container(
                  width: 24,
                  height: 24,
                  alignment: Alignment.center,
                  decoration: s.hovered && s.enabled ? BoxDecoration(color: Ink.hover, shape: BoxShape.circle) : null,
                  child: ExcludeSemantics(child: _Mark(row.marks[i])),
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

  final String mark;

  @override
  Widget build(BuildContext context) => switch (mark) {
    'd' => Text(
      '≠',
      style: ui(13, w: FontWeight.w600, color: Ink.warn),
    ),
    'u' => Text('?', style: ui(13, color: Ink.muted)),
    final m => Container(
      width: 11,
      height: 11,
      decoration: BoxDecoration(
        shape: BoxShape.circle,
        color: m == 'y' ? PdColors.ok : null,
        border: m == 'y' ? null : Border.all(color: Ink.muted, width: 1.3),
      ),
    ),
  };
}

/// Under a row: where it is, where it came from, what it says.
class _RowDetails extends StatelessWidget {
  const _RowDetails(this.row, this.acts);

  final SetupRow row;
  final SetupActions acts;

  @override
  Widget build(BuildContext context) {
    final r = row, window = context.window, path = setupPath(r, 0), rule = r.kind == SetupKind.rule;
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
              if (rule) ...[
                Btn('Edit…', small: true, onTap: () => editRule(window, acts, r)),
                Btn(
                  'Give to all',
                  small: true,
                  tip: 'Every agent in the table gets this rule',
                  onTap: () => acts.change('Gave ${r.name} to all', [
                    for (final x in acts.rows)
                      x == r ? (kind: r.kind, name: r.name, text: r.text, source: r.source, marks: 'yyyyyyy') : x,
                  ]),
                ),
              ],
              if (r.kind != SetupKind.subagent)
                Btn('Delete…', small: true, kind: BtnKind.danger, onTap: () => acts.delete(r)),
            ],
          ),
          if (r.source.isNotEmpty)
            line('Source', 'Installed from ${r.source}', [
              Btn('Update…', small: true, onTap: () => installSkills(window, acts, from: r.source)),
            ]),
          line('Text', r.text, [Btn('Open', small: true, onTap: () => showSetupText(window, r))]),
        ],
      ),
    );
  }
}
