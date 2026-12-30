// The sample of the Agent setup section.

import '../../state/setup.dart';

const _agents = [
  SetupAgent('claude', 'Claude'),
  SetupAgent('codex', 'Codex'),
  SetupAgent('opencode', 'OpenCode'),
  SetupAgent('copilot', 'Copilot'),
  SetupAgent('antigravity', 'Antigravity', short: 'Antigrav.'),
  // Shown with 'Show all agents'.
  SetupAgent('cursor', 'Cursor', present: false),
  SetupAgent('gemini', 'Gemini', present: false),
];

AgentSetup sampleSetup({
  required List<SetupRow> global,
  required List<SetupRow> project,
  required bool inProject,
  List<SetupBackup> backups = const [],
}) => AgentSetup(
  agents: _agents,
  rows: inProject ? project : global,
  managed: const ['general-purpose', 'Explore', 'Plan', 'statusline-setup'],
  backups: backups,
  keepsBackups: true,
  project: 'web-app',
  inProject: inProject,
);

String samplePath(SetupRow r, String agent) {
  final folder = switch (agent) {
    'opencode' => '.config/opencode',
    _ => '.$agent',
  };
  return switch (r.kind) {
    SetupKind.skill => '~/$folder/skills/${r.name}',
    SetupKind.rule => '~/$folder/${agent == 'claude' ? 'CLAUDE.md' : 'AGENTS.md'}',
    SetupKind.subagent => '~/$folder/agents/${r.name}.md',
  };
}

/// A letter for each agent: y reads it, n does not, d a different copy, u not
/// known.
SetupRow _row(SetupKind kind, String name, String text, String marks, {String source = ''}) {
  final row = SetupRow(
    kind: kind,
    name: name,
    marks: {
      for (final (i, a) in _agents.indexed)
        a.id: switch (marks[i]) {
          'y' => SetupMark.on,
          'd' => SetupMark.differs,
          'u' => SetupMark.unknown,
          _ => SetupMark.off,
        },
    },
  );
  return SetupRow(
    kind: kind,
    name: name,
    about: text,
    text: text,
    source: source,
    path: samplePath(row, 'claude'),
    marks: row.marks,
    locked: kind == SetupKind.subagent ? 'Subagents are only shown.' : '',
  );
}

final sampleRows = [
  _row(SetupKind.skill, 'release-notes', 'Write release notes from the changelog.', 'yyynnnn', source: 'acme/skills'),
  _row(SetupKind.skill, 'code-review', 'Read a change and list what could break.', 'ydynnnn'),
  _row(SetupKind.skill, 'sql-style', 'How SQL is written here.', 'ynnnnnn'),
  _row(SetupKind.rule, 'Plain words', 'Write short sentences in plain words.', 'yyyynnn'),
  _row(SetupKind.rule, 'Test before done', 'Run the tests before you say it is done.', 'yyunnnn'),
  _row(SetupKind.subagent, 'test-runner', 'Runs the tests and reports what failed.', 'ynnnnnn'),
];

final sampleProjectRows = [
  _row(SetupKind.skill, 'paging-notes', 'How the cursors of the orders API work.', 'yynnnnn'),
  _row(SetupKind.rule, 'Use pnpm', 'Use pnpm, not npm.', 'yyyynnn'),
];

const sampleRepo = [
  ('release-notes', 'Write release notes from the changelog.'),
  ('changelog', 'Keep CHANGELOG.md up to date.'),
  ('sql-style', 'How SQL is written here.'),
];
