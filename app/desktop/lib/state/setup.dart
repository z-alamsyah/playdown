// Which agent reads which skill, rule and subagent. This one is the sample;
// the engine's is in lib/engine/setup.dart.
//
// A change is planned first, so that a person can read what it does.

import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../data/sample/setup.dart';
import 'sources.dart';

enum SetupKind { skill, rule, subagent }

/// Whether an agent reads it.
enum SetupMark { on, off, differs, unknown }

@immutable
class SetupAgent {
  const SetupAgent(this.id, this.name, {this.short = '', this.present = true});

  final String id, name;

  /// For the head of a narrow column, when [name] is too long.
  final String short;

  /// It is on this computer.
  final bool present;

  String get head => short.isEmpty ? name : short;
}

@immutable
class SetupRow {
  const SetupRow({
    required this.kind,
    required this.name,
    this.about = '',
    this.text = '',
    this.source = '',
    this.path = '',
    required this.marks,
    this.locked = '',
  });

  final SetupKind kind;
  final String name;

  /// One line, and all of it where that is known.
  final String about, text;

  /// The repository or the plugin it came from.
  final String source;

  /// Where the main text is: '~/.claude/skills/sql-style'.
  final String path;

  /// By the id of the agent.
  final Map<String, SetupMark> marks;

  /// Why it cannot be changed, or ''.
  final String locked;

  /// How many different texts there are.
  bool get isDivided => marks.containsValue(SetupMark.differs);

  SetupRow copyWith({String? name, String? text, Map<String, SetupMark>? marks}) => SetupRow(
    kind: kind,
    name: name ?? this.name,
    about: text ?? about,
    text: text ?? this.text,
    source: source,
    path: path,
    marks: marks ?? this.marks,
    locked: locked,
  );
}

/// What was there before a change. [rows]: of the sample, which has no files.
typedef SetupBackup = ({String id, String when, String what, List<String> files, List<SetupRow> rows});

@immutable
class AgentSetup {
  const AgentSetup({
    this.agents = const [],
    this.rows = const [],
    this.managed = const [],
    this.backups = const [],
    this.keepsBackups = false,
    this.project = '',
    this.inProject = false,
    this.trouble = '',
  });

  final List<SetupAgent> agents;
  final List<SetupRow> rows;

  /// Subagents that come with Claude Code.
  final List<String> managed;
  final List<SetupBackup> backups;

  /// Whether there is a list of them to go back to.
  final bool keepsBackups;

  /// Name of the folder that is open, '' when there is none.
  final String project;

  /// The rows are those of [project].
  final bool inProject;

  /// Why there is no table, for a person.
  final String trouble;
}

/// A change that a person asks for.
sealed class SetupChange {
  const SetupChange();
}

class GiveTo extends SetupChange {
  const GiveTo(this.row, this.agent, {required this.on});

  final SetupRow row;
  final SetupAgent agent;
  final bool on;
}

/// All agents of the table get it.
class GiveAll extends SetupChange {
  const GiveAll(this.row);

  final SetupRow row;
}

/// One text for all who have it: the main one.
class KeepMain extends SetupChange {
  const KeepMain(this.row);

  final SetupRow row;
}

class DeleteRow extends SetupChange {
  const DeleteRow(this.row);

  final SetupRow row;
}

/// A new rule, or a new text of [old].
class PutRule extends SetupChange {
  const PutRule(this.title, this.text, this.agents, [this.old]);

  final String title, text;
  final List<String> agents;
  final SetupRow? old;
}

/// What a change does.
@immutable
class SetupPlan {
  const SetupPlan(
    this.change, {
    this.steps = const [],
    this.after = const [],
    this.lost = const [],
    this.warnings = const [],
    this.blocked = '',
    this.simple = false,
    this.destructive = false,
    this.yes = 'Continue',
    this.token = '',
  });

  final SetupChange change;

  /// 'delete link  ~/.codex/skills/sql-style'
  final List<String> steps;

  /// Names of the agents that read it afterwards, and that no longer do.
  final List<String> after, lost;
  final List<String> warnings;

  /// Why it cannot be done, or ''.
  final String blocked;

  /// Nothing to ask.
  final bool simple;
  final bool destructive;

  /// The word on the button.
  final String yes;
  final String token;
}

@immutable
class RepoSkill {
  const RepoSkill(this.name, this.about, {this.isThere = false, this.blocked = ''});

  final String name, about;

  /// Installed already: it gets replaced.
  final bool isThere;
  final String blocked;
}

/// All of them throw [Refused].
class SetupCubit extends AppCubit<AgentSetup> {
  SetupCubit() : super(sampleSetup(global: sampleRows, project: sampleProjectRows, inProject: false));
  SetupCubit.of(super.first);

  var _global = sampleRows, _project = sampleProjectRows;
  final _backups = <SetupBackup>[];

  /// Reads the folders again.
  Future<void> refresh() async {}

  /// Everywhere, or only the folder that is open.
  Future<void> look({required bool project}) async => _show(inProject: project);

  void _show({bool? inProject}) => emit(
    sampleSetup(global: _global, project: _project, inProject: inProject ?? state.inProject, backups: [..._backups]),
  );

  void _keep(String what, List<SetupRow> rows) {
    _backups.insert(0, (id: '', when: 'Today 10:42', what: what, files: const [], rows: state.rows));
    state.inProject ? _project = rows : _global = rows;
    _show();
  }

  Future<SetupPlan> plan(SetupChange c) async {
    List<String> readers(SetupRow r, [String but = '']) => [
      for (final a in state.agents.take(5))
        if (a.id != but && r.marks[a.id] == SetupMark.on) a.name,
    ];
    return switch (c) {
      GiveTo(on: false, :final row, :final agent) => SetupPlan(
        c,
        steps: ['delete ${row.kind == SetupKind.rule ? 'rule' : 'link'}  ${samplePath(row, agent.id)}'],
        after: readers(row, agent.id),
        lost: [agent.name],
        destructive: true,
        yes: 'Remove',
      ),
      DeleteRow(:final row) => SetupPlan(
        c,
        lost: readers(row),
        destructive: true,
        yes: row.kind == SetupKind.rule ? 'Delete' : 'Move to Trash',
      ),
      KeepMain() => SetupPlan(c, yes: 'Use the main copy'),
      _ => SetupPlan(c, simple: true),
    };
  }

  /// Does what was planned; words for a person.
  Future<String> apply(SetupPlan p) async {
    SetupRow marked(SetupRow r, Map<String, SetupMark> to) => r.copyWith(marks: {...r.marks, ...to});
    List<SetupRow> with_(SetupRow old, SetupRow now) => [for (final x in state.rows) x == old ? now : x];
    switch (p.change) {
      case GiveTo(:final row, :final agent, :final on):
        final to = marked(row, {agent.id: on ? SetupMark.on : SetupMark.off});
        _keep(on ? 'Gave ${row.name} to ${agent.name}' : 'Removed ${row.name} from ${agent.name}', with_(row, to));
      case GiveAll(:final row):
        _keep('Gave ${row.name} to all', with_(row, marked(row, {for (final a in state.agents) a.id: SetupMark.on})));
      case KeepMain(:final row):
        _keep(
          'One copy of ${row.name}',
          with_(
            row,
            row.copyWith(marks: row.marks.map((a, m) => MapEntry(a, m == SetupMark.differs ? SetupMark.on : m))),
          ),
        );
      case DeleteRow(:final row):
        _keep('Deleted ${row.name}', [...state.rows]..remove(row));
      case PutRule(:final title, :final text, :final agents, :final old):
        final marks = {for (final a in state.agents) a.id: agents.contains(a.id) ? SetupMark.on : SetupMark.off};
        final row = SetupRow(kind: SetupKind.rule, name: title, about: text, text: text, marks: marks);
        _keep(
          old == null ? 'Added “$title”' : 'Edited the rule “${old.name}”',
          old == null
              ? [
                  for (final x in state.rows)
                    if (x.kind != SetupKind.rule || x.name != title) x,
                  row,
                ]
              : with_(old, row),
        );
    }
    return 'Done. Some agents only notice in a new session.';
  }

  Future<String> restore(SetupBackup b) async {
    _keep('Restored ${b.when}', b.rows);
    return 'Restored ${b.when}';
  }

  // ---- skills from a repository ----

  String _from = '';

  /// The skills at [from]: 'acme/skills' or a link.
  Future<List<RepoSkill>> fetch(String from) async {
    await Future<void>.delayed(const Duration(milliseconds: 1200));
    if (!from.contains('/')) throw const Refused('No skill was found there: no folder with a SKILL.md.');
    _from = from;
    final there = {
      for (final r in state.rows)
        if (r.kind == SetupKind.skill) r.name,
    };
    return [for (final (name, about) in sampleRepo) RepoSkill(name, about, isThere: there.contains(name))];
  }

  Future<String> install(List<RepoSkill> picks) async {
    final names = {for (final p in picks) p.name}, n = picks.length;
    _keep('Installed $n ${n == 1 ? 'skill' : 'skills'}', [
      for (final r in state.rows)
        if (r.kind != SetupKind.skill || !names.contains(r.name)) r,
      for (final p in picks)
        SetupRow(
          kind: SetupKind.skill,
          name: p.name,
          about: p.about,
          text: p.about,
          source: _from,
          marks: {for (final (i, a) in state.agents.indexed) a.id: i < 3 ? SetupMark.on : SetupMark.off},
        ),
    ]);
    return 'Done. Some agents only notice in a new session.';
  }

  /// The fetch, or the list that it gave, is not wanted any more.
  void forgetFetch() {}
}
