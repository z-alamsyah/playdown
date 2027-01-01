// Skills, rules and subagents, from the engine (contract, K6.6: "setup").

import 'dart:async';

import 'package:playdown_mobile/data/sync/models.dart' show Json;

import '../data/models.dart' show Place;
import '../data/sample/data.dart' show thisNode;
import '../state/setup.dart';
import '../state/skills.dart';
import '../state/sources.dart' show Refused;
import 'group.dart';
import 'lists.dart' show dayOfTime;
import 'local.dart';

const _long = Duration(minutes: 10);

class LiveSetup extends SetupCubit {
  LiveSetup(this._engine, this._place, this._isUnsaved) : super.of(const AgentSetup());

  final LocalEngine _engine;

  /// The folder of the front window.
  final Place? Function() _place;

  /// Whether the file at this full path is open with changes.
  final bool Function(String path) _isUnsaved;
  bool _inProject = false;
  Place? _project;

  Json get _root => _inProject && _project != null ? {'root': _engine.pathOf(_project!)} : const {};

  static List<Json> _rows(Object? all) => all is List ? all.whereType<Map<String, dynamic>>().toList() : const [];

  @override
  Future<void> refresh() async {
    final front = _place();
    // Of this computer only: the page is about what is installed here.
    _project = front?.node == thisNode ? front : null;
    if (_project == null) _inProject = false;
    final scan = await _engine.call<Json>('agentcfg_scan', _root);
    await _readBackups();
    _show(scan);
  }

  List<SetupBackup>? _backups;

  Future<void> _readBackups() async {
    try {
      final all = await _engine.call<List<dynamic>>('agentcfg_backups');
      _backups = [
        for (final b in _rows(all))
          (
            id: '${b['id']}',
            when: _time(DateTime.fromMillisecondsSinceEpoch((b['when'] as num).toInt())),
            what: '${b['what']}',
            files: [for (final f in b['files'] as List? ?? const []) '$f'],
            rows: const [],
          ),
      ];
    } on Refused {
      _backups = null; // An engine that keeps none.
    }
  }

  /// 'Today 10:42'
  static String _time(DateTime t) => '${dayOfTime(t)} ${t.hour}:${t.minute.toString().padLeft(2, '0')}';

  @override
  Future<String> restore(SetupBackup b) async {
    final open = b.files.where(_isUnsaved).firstOrNull;
    if (open != null) throw Refused('${open.split('/').last} is open with changes that are not saved');
    return _done('agentcfg_restore', {'id': b.id});
  }

  @override
  Future<void> look({required bool project}) {
    _inProject = project;
    return refresh();
  }

  void _show(Json scan) {
    if (isClosed) return;
    final agents = [
      for (final a in _rows(scan['agents']))
        SetupAgent(
          '${a['id']}',
          '${a['name']}',
          short: const {'claude': 'Claude', 'copilot': 'Copilot', 'antigravity': 'Antigrav.'}[a['id']] ?? '',
          present: a['present'] == true,
        ),
    ];
    emit(
      AgentSetup(
        agents: agents,
        rows: [
          for (final r in _rows(scan['skills'])) _row(SetupKind.skill, r, agents),
          for (final r in _rows(scan['rules'])) _row(SetupKind.rule, r, agents),
          for (final r in _rows(scan['subagents'])) _row(SetupKind.subagent, r, agents),
        ],
        backups: _backups ?? const [],
        keepsBackups: _backups != null,
        project: _project?.name ?? '',
        inProject: _inProject,
        trouble: scan['supported'] == false ? 'Agent setup does not work on this computer.' : '',
      ),
    );
  }

  /// The marks of the texts of a rule: its main one first.
  final _texts = <String, List<String>>{};

  SetupRow _row(SetupKind kind, Json r, List<SetupAgent> agents) {
    final cells = _rows(r['cells']), places = _rows(r['places']), name = '${r['name']}', body = '${r['body'] ?? ''}';
    places.sort((a, b) => (a['variant'] as int? ?? 0) - (b['variant'] as int? ?? 0));
    if (kind == SetupKind.rule) {
      _texts[name] = {
        for (final p in places)
          if (p['mark'] is String) p['mark'] as String,
      }.toList();
    }
    final about = '${r['description'] ?? ''}';
    return SetupRow(
      kind: kind,
      name: name,
      about: about.isEmpty ? body.split('\n').first : about,
      text: body,
      source: '${(r['source'] as Map?)?['label'] ?? ''}',
      path: places.isEmpty ? '' : _engine.placeOf('${places.first['path']}').path,
      marks: {
        for (final (i, a) in agents.indexed)
          a.id: switch (i < cells.length ? cells[i]['state'] : null) {
            'on' => SetupMark.on,
            'off' => SetupMark.off,
            'differs' => SetupMark.differs,
            _ => SetupMark.unknown,
          },
      },
      locked: '${r['read_only'] ?? ''}',
    );
  }

  /// One that the engine knows as one step.
  Json _intent(SetupChange c) => switch (c) {
    GiveTo(:final row, :final agent, :final on) when row.kind == SetupKind.rule => {
      'do': 'rule_set',
      'title': row.name,
      'agent': agent.id,
      'on': on,
    },
    GiveTo(:final row, :final agent, :final on) => {'do': 'skill_set', 'name': row.name, 'agent': agent.id, 'on': on},
    // A rule is written for all agents of the table at once.
    GiveAll(:final row) => {
      'do': 'rule_put',
      'title': row.name,
      'body': row.text,
      'agents': [
        for (final a in state.agents)
          if (a.present || row.marks[a.id] == SetupMark.on) a.id,
      ],
    },
    KeepMain(:final row) when row.kind == SetupKind.rule => {
      'do': 'rule_keep',
      'title': row.name,
      'text': _texts[row.name]?.firstOrNull ?? '',
    },
    KeepMain(:final row) => {'do': 'skill_keep', 'name': row.name, 'keep': 0},
    DeleteRow(:final row) when row.kind == SetupKind.rule => {'do': 'rule_delete', 'title': row.name},
    DeleteRow(:final row) => {'do': 'skill_delete', 'name': row.name},
    PutRule(:final title, :final text, :final agents) => {
      'do': 'rule_put',
      'title': title,
      'body': text,
      'agents': agents,
    },
  };

  @override
  Future<SetupPlan> plan(SetupChange c) async {
    final p = await _engine.call<Json>('agentcfg_plan', {..._root, 'intent': _intent(c)});
    List<String> words(String key) => [for (final w in p[key] as List? ?? const []) '$w'];
    final open = words('writes').where(_isUnsaved);
    return SetupPlan(
      c,
      steps: words('steps'),
      after: words('after'),
      lost: words('lost'),
      warnings: [
        ...words('warnings'),
        for (final f in open) '${f.split('/').last} is open with changes that are not saved.',
      ],
      blocked: '${p['blocked'] ?? ''}',
      simple: p['simple'] == true && open.isEmpty,
      destructive: p['destructive'] == true,
      yes: '${p['ok'] ?? 'Continue'}',
      token: '${p['token']}',
    );
  }

  Future<String> _done(String cmd, Json args) async {
    final Json got;
    try {
      got = await _engine.call<Json>(cmd, {..._root, ...args}, _long);
    } on Refused catch (e) {
      if (!e.words.toLowerCase().contains('changed-on-disk')) rethrow;
      await refresh();
      throw const Refused('The files changed in the meantime. Look again and repeat it.');
    }
    await _readBackups();
    if (got['scan'] is Map<String, dynamic>) _show(got['scan'] as Json);
    return '${got['message']}';
  }

  @override
  Future<String> apply(SetupPlan p) async {
    final said = await _done('agentcfg_apply', {'intent': _intent(p.change), 'token': p.token});
    // A rule with another title is a new one: the old one goes.
    if (p.change case PutRule(:final title, :final old?) when old.name != title) {
      return apply(await plan(DeleteRow(old)));
    }
    return said;
  }

  // ---- skills from a repository ----

  String? _session;
  bool _fetching = false;

  @override
  Future<List<RepoSkill>> fetch(String from) async {
    _fetching = true;
    try {
      final got = await _engine.call<Json>('agentcfg_repo_fetch', {..._root, 'source': from}, _long);
      _session = '${got['session']}';
      return [
        for (final s in _rows(got['skills']))
          RepoSkill(
            '${s['name']}',
            '${s['description'] ?? ''}',
            isThere: s['installed'] != null,
            blocked: '${s['blocked'] ?? ''}',
          ),
      ];
    } finally {
      _fetching = false;
    }
  }

  @override
  Future<String> install(List<RepoSkill> picks) {
    final session = _session;
    _session = null;
    return _done('agentcfg_repo_install', {
      'session': session,
      'picks': [for (final p in picks) p.name],
      'replace': picks.any((p) => p.isThere),
    });
  }

  @override
  void forgetFetch() {
    if (_session == null && !_fetching) return;
    _engine.tell('agentcfg_repo_cancel', {'session': ?_session});
    _session = null;
  }
}

class LiveSkills extends SkillsCubit {
  LiveSkills(this._engines) : super.of(const []);

  final Engines _engines;

  @override
  Future<void> look(Place? place) async {
    final on = _engines.of(place?.node ?? thisNode);
    final all = await on.call<List<dynamic>>('list_skills', {if (place != null) 'root': on.pathOf(place)});
    if (isClosed) return;
    emit([
      for (final s in all.whereType<Map<String, dynamic>>())
        (
          kind: switch (s['kind']) {
            'agent' => 'Agent',
            'command' => 'Command',
            _ => 'Skill',
          },
          name: s['kind'] == 'command' ? '/${'${s['name']}'.replaceFirst('/', '')}' : '${s['name']}',
          text: '${s['description'] ?? ''}',
          scope: '${s['scope']}'.replaceFirst('plugin:', ''),
          path: on.placeOf('${s['path']}').path,
        ),
    ]);
  }
}
