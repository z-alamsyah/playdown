// Area 4: the Settings window. Owner: the devices and settings agent.

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../data/caps.dart';
import '../kit/kit.dart';
import '../shell/title_bar.dart' show WindowDragArea;
import '../state/window.dart';
import '../state/windows.dart';
import 'accounts.dart';
import 'agent_setup.dart';
import 'general.dart';
import 'shortcuts.dart';
import 'tools.dart';
import 'voice.dart';

export 'commands.dart';
export 'general.dart' show GeneralSettings;
export 'tools.dart' show ToolSettings;

/// What the engine has to have for a section, and for a row of one.
const _needs = {
  'Editor': Cap.files,
  'Updates': Cap.update,
  'Accounts and limits': Cap.limits,
  'Agent setup': Cap.setup,
  'Voice': Cap.voice,
  'Files column': Cap.files,
  'Keep this Mac awake': Cap.awake,
  'CPU and memory history': Cap.load,
  'Meters in the status bar': Cap.load,
};

bool _has(BuildContext context, String name) => _needs[name] == null || context.can(_needs[name]!);

/// All sections are shown, by group; one that the engine cannot do yet says so.
List<(String, List<_Section>)> _sectionsIn(BuildContext context) => [
  for (final (group, list) in _sections)
    (
      group,
      [
        for (final (name, icon, rows, view) in list)
          (name, icon, rows.where((r) => _has(context, r)).toList(), _has(context, name) ? view : _Soon(rows)),
      ],
    ),
];

/// What will be in a section, while the engine has nothing of it.
class _Soon extends StatelessWidget {
  const _Soon(this.rows);

  final List<String> rows;

  @override
  Widget build(BuildContext context) => Column(
    crossAxisAlignment: CrossAxisAlignment.stretch,
    children: [
      Padding(
        padding: const EdgeInsets.only(bottom: 8),
        child: Text('Comes with a later version of the engine.', style: Tx.rowMuted),
      ),
      for (final r in rows)
        Container(
          height: 40,
          alignment: Alignment.centerLeft,
          decoration: BoxDecoration(
            border: Border(bottom: BorderSide(color: Ink.line)),
          ),
          child: Text(r, style: Tx.rowMuted),
        ),
    ],
  );
}

/// Name, icon, what is in it (for the search), what shows it.
typedef _Section = (String name, String icon, List<String> rows, Widget view);

const List<(String, List<_Section>)> _sections = [
  (
    'App',
    [
      (
        'General',
        Ic.gear,
        [
          'Theme', 'Colour of this window', 'Zoom', 'Files column', 'Terminal dock', 'Keep this Mac awake', //
          'Notify when an agent needs you', 'Notify when an agent finishes', 'Notify when a terminal exits',
          'A new window opens', 'Quitting while agents work', 'Engine', 'Keep running after quitting',
          'Start at login', 'CPU and memory history',
        ],
        GeneralSection(),
      ),
      ('Editor', Ic.edit, ['Text size', 'Wrap long lines', 'Sort keys on format and minify JSON'], EditorSection()),
      (
        'Terminal',
        Ic.term,
        [
          'Text size', 'Command for a new agent', 'Mark failed commands', 'Meters in the status bar', //
          'playdown command',
        ],
        TerminalSection(),
      ),
      ('Shortcuts', Ic.kbd, ['Keyboard shortcuts', 'Reset all shortcuts'], ShortcutsSection()),
      ('Updates', Ic.update, ['Check for update', 'Engine update'], UpdatesSection()),
    ],
  ),
  (
    'Agents',
    [
      (
        'Accounts and limits',
        Ic.robot,
        [
          'Claude Code account',
          '5-hour limit',
          'Weekly limit',
          'Plan limits in the status line',
          'Plan limits with quota-axi', //
          'Extra accounts', 'Codex', 'Cursor', 'Other providers', 'Limit reader',
        ],
        AccountsSection(),
      ),
      (
        'Agent setup',
        Ic.tune,
        ['Skills', 'Rules', 'Subagents', 'Install skills', 'Backups', 'Show all agents'],
        AgentSetupSection(),
      ),
      (
        'Voice',
        Ic.mic,
        ['Hold right Option to talk', 'Speech engine', 'Speech model', 'Spoken language'],
        VoiceSection(),
      ),
    ],
  ),
];

/// Everything in the Settings window. It is a window of its own (WindowScope
/// id 'settings'); the traffic lights are at its top left, so its side begins
/// 40 lower. [section] is the one to show: 'General', 'Editor', 'Terminal',
/// 'Shortcuts', 'Updates', 'Accounts and limits', 'Agent setup', 'Voice'.
/// Picking another: WindowsCubit.openSettings(section).
class SettingsWindow extends StatefulWidget {
  const SettingsWindow({super.key, required this.section});

  final String section;

  @override
  State<SettingsWindow> createState() => _SettingsWindowState();
}

class _SettingsWindowState extends State<SettingsWindow> {
  final _search = TextEditingController();
  final _scroll = ScrollController();

  @override
  void didUpdateWidget(SettingsWindow old) {
    super.didUpdateWidget(old);
    if (old.section != widget.section && _scroll.hasClients) _scroll.jumpTo(0);
  }

  @override
  void dispose() {
    _search.dispose();
    _scroll.dispose();
    super.dispose();
  }

  void _show(String section) {
    setState(_search.clear);
    context.read<WindowsCubit>().openSettings(section);
  }

  @override
  Widget build(BuildContext context) {
    final all = [for (final (_, list) in _sectionsIn(context)) ...list];
    final shown = all.firstWhere((s) => s.$1 == widget.section, orElse: () => all.first);
    final q = _search.text.trim().toLowerCase(), toast = context.win((w) => w.toast);
    return ColoredBox(
      color: PdColors.bg,
      child: Stack(
        children: [
          Row(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              _side(q.isEmpty ? shown.$1 : ''),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    WindowDragArea(
                      child: Container(
                        height: 50,
                        padding: const EdgeInsets.symmetric(horizontal: 32),
                        alignment: Alignment.centerLeft,
                        child: Semantics(
                          header: true,
                          child: Text(q.isEmpty ? shown.$1 : 'Search', style: ui(16, w: FontWeight.w600, line: 22)),
                        ),
                      ),
                    ),
                    Expanded(
                      child: SingleChildScrollView(
                        controller: _scroll,
                        padding: const EdgeInsets.fromLTRB(32, 0, 32, 32),
                        child: q.isEmpty
                            ? KeyedSubtree(key: ValueKey(shown.$1), child: shown.$4)
                            : _Found(q, onPick: _show),
                      ),
                    ),
                  ],
                ),
              ),
            ],
          ),
          if (toast != null) Positioned(left: 0, right: 0, bottom: 24, child: Center(child: ToastView(toast))),
        ],
      ),
    );
  }

  Widget _side(String current) => Container(
    width: 228,
    decoration: BoxDecoration(
      color: PdColors.low,
      border: Border(right: BorderSide(color: Ink.line)),
    ),
    child: Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        // The room of the traffic lights moves the window.
        const WindowDragArea(child: SizedBox(height: 42)),
        Padding(
          padding: const EdgeInsets.symmetric(horizontal: 12),
          child: Field(
            controller: _search,
            icon: Ic.search,
            hint: 'Search settings',
            name: 'Search settings',
            pit: true,
            onChanged: (_) => setState(() {}),
          ),
        ),
        Expanded(
          child: ListView(
            children: [
              for (final (group, list) in _sectionsIn(context)) ...[
                SectionLabel(group, padding: const EdgeInsets.fromLTRB(16, 15, 0, 6)),
                for (final (name, icon, _, _) in list)
                  Padding(
                    padding: const EdgeInsets.fromLTRB(8, 0, 8, 1),
                    child: Tap(
                      onTap: () => _show(name),
                      selected: name == current,
                      radius: 6,
                      builder: (_, s) => Container(
                        height: 30,
                        padding: const EdgeInsets.symmetric(horizontal: 8),
                        decoration: BoxDecoration(
                          color: name == current ? context.accent.soft : (s.hovered ? Ink.hover : null),
                          borderRadius: BorderRadius.circular(6),
                        ),
                        child: Row(
                          spacing: 9,
                          children: [
                            PdIcon(icon, size: 16, color: name == current ? context.accent.onSoft : Ink.muted),
                            Expanded(child: Text(name, style: Tx.body)),
                            if (!_has(context, name)) Text('Soon', style: Tx.small),
                          ],
                        ),
                      ),
                    ),
                  ),
              ],
            ],
          ),
        ),
      ],
    ),
  );
}

/// Settings with [query] in their name, and the section they are in.
class _Found extends StatelessWidget {
  const _Found(this.query, {required this.onPick});

  final String query;
  final ValueChanged<String> onPick;

  @override
  Widget build(BuildContext context) {
    final found = [
      for (final (_, list) in _sectionsIn(context))
        for (final (name, _, rows, _) in list)
          for (final row in rows)
            if ('$row $name'.toLowerCase().contains(query)) (row, name),
    ];
    if (found.isEmpty) return Text('No setting matches.', style: Tx.rowMuted);
    return Column(
      children: [
        for (final (row, section) in found)
          Tap(
            onTap: () => onPick(section),
            radius: 4,
            builder: (_, s) => Container(
              height: 40,
              decoration: BoxDecoration(
                color: s.hovered ? Ink.hover : null,
                border: Border(bottom: BorderSide(color: Ink.line)),
              ),
              child: Row(
                children: [
                  Expanded(child: Text(row, style: Tx.body)),
                  Text(section, style: ui(12, color: Ink.muted)),
                ],
              ),
            ),
          ),
      ],
    );
  }
}
