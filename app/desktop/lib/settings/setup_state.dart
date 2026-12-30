// Which agent reads which skill, rule and subagent: the sample of the Agent
// setup section, and what one can do with it.

import '../kit/kit.dart';
import '../state/settings.dart';
import '../state/window.dart';

const setupAgents = ['Claude', 'Codex', 'OpenCode', 'Copilot', 'Antigrav.'];

/// Shown with 'Show all agents'.
const moreAgents = ['Cursor', 'Gemini'];

enum SetupKind { skill, rule, subagent }

/// One row. [marks] is a letter for each agent: y reads it, n does not,
/// d a different copy, u not known.
typedef SetupRow = ({SetupKind kind, String name, String text, String source, String marks});

typedef SetupBackup = ({String when, String what, List<SetupRow> rows});

abstract final class SetupSettings {
  static const project = Setting<bool>('setup.project', false);
  static const allAgents = Setting<bool>('setup.allAgents', false);
  static const global = Setting<List<SetupRow>>('setup.global', [
    (
      kind: SetupKind.skill,
      name: 'release-notes',
      text: 'Write release notes from the changelog.',
      source: 'acme/skills',
      marks: 'yyynnnn',
    ),
    (
      kind: SetupKind.skill,
      name: 'code-review',
      text: 'Read a change and list what could break.',
      source: '',
      marks: 'ydynnnn',
    ),
    (kind: SetupKind.skill, name: 'sql-style', text: 'How SQL is written here.', source: '', marks: 'ynnnnnn'),
    (
      kind: SetupKind.rule,
      name: 'Plain words',
      text: 'Write short sentences in plain words.',
      source: '',
      marks: 'yyyynnn',
    ),
    (
      kind: SetupKind.rule,
      name: 'Test before done',
      text: 'Run the tests before you say it is done.',
      source: '',
      marks: 'yyunnnn',
    ),
    (
      kind: SetupKind.subagent,
      name: 'test-runner',
      text: 'Runs the tests and reports what failed.',
      source: '',
      marks: 'ynnnnnn',
    ),
  ]);
  static const web = Setting<List<SetupRow>>('setup.web', [
    (
      kind: SetupKind.skill,
      name: 'paging-notes',
      text: 'How the cursors of the orders API work.',
      source: '',
      marks: 'yynnnnn',
    ),
    (kind: SetupKind.rule, name: 'Use pnpm', text: 'Use pnpm, not npm.', source: '', marks: 'yyyynnn'),
  ]);
  static const backups = Setting<List<SetupBackup>>('setup.backups', []);
}

String setupPath(SetupRow r, int agent) {
  const folders = ['.claude', '.codex', '.config/opencode', '.copilot', '.antigravity', '.cursor', '.gemini'];
  return switch (r.kind) {
    SetupKind.skill => '~/${folders[agent]}/skills/${r.name}',
    SetupKind.rule => '~/${folders[agent]}/${agent == 0 ? 'CLAUDE.md' : 'AGENTS.md'}',
    SetupKind.subagent => '~/${folders[agent]}/agents/${r.name}.md',
  };
}

/// Changes to the rows; each one keeps a backup first.
class SetupActions {
  const SetupActions(this.settings, this.window);

  final SettingsCubit settings;
  final WindowCubit window;

  Setting<List<SetupRow>> get _list => settings.get(SetupSettings.project) ? SetupSettings.web : SetupSettings.global;
  List<SetupRow> get rows => settings.get(_list);

  void change(String what, List<SetupRow> to) {
    settings
      ..set(SetupSettings.backups, [
        (when: 'Today 10:42', what: what, rows: rows),
        ...settings.get(SetupSettings.backups),
      ])
      ..set(_list, to);
    window.toast('Done. Some agents only notice in a new session.');
  }

  void restore(SetupBackup b) => change('Restored ${b.when}', b.rows);

  SetupRow _marked(SetupRow r, int agent, String mark) =>
      (kind: r.kind, name: r.name, text: r.text, source: r.source, marks: r.marks.replaceRange(agent, agent + 1, mark));

  void mark(SetupRow r, int agent, String mark, String what) =>
      change(what, [for (final x in rows) x == r ? _marked(r, agent, mark) : x]);

  void add(SetupRow r) => change('Added “${r.name}”', [
    for (final x in rows)
      if (x.kind != r.kind || x.name != r.name) x,
    r,
  ]);

  Future<void> delete(SetupRow r) async {
    final yes = await askFirst(
      window,
      title: 'Delete ${r.name}?',
      text: r.kind == SetupKind.rule
          ? 'No agent reads it afterwards.'
          : 'No agent reads it afterwards. The folder goes to the Trash.',
      yes: r.kind == SetupKind.rule ? 'Delete' : 'Move to Trash',
      danger: true,
    );
    if (yes) change('Deleted ${r.name}', [...rows]..remove(r));
  }
}
