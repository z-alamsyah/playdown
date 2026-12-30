// Skills, subagents and commands of Claude Code, for the palette. This is the
// sample; the engine's is in lib/engine/setup.dart.

import 'package:playdown_mobile/app/di/di.dart';

import '../data/models.dart';

/// [kind]: 'Skill', 'Agent' or 'Command'. [path] is '' when it is not known.
typedef SkillItem = ({String kind, String name, String text, String scope, String path});

class SkillsCubit extends AppCubit<List<SkillItem>> {
  SkillsCubit() : super(_sample);
  SkillsCubit.of(super.first);

  /// Reads them again: those of the person, and of [place].
  Future<void> look(Place? place) async {}

  static const _sample = <SkillItem>[
    (kind: 'Skill', name: 'release-notes', text: 'Write release notes from the changelog', scope: 'project', path: ''),
    (kind: 'Agent', name: 'test-runner', text: 'Runs the tests and reports what failed', scope: 'project', path: ''),
    (kind: 'Command', name: '/deploy', text: 'Build and put on the test server', scope: 'project', path: ''),
    (kind: 'Skill', name: 'db-migrate', text: 'Write and check a migration', scope: 'user', path: ''),
    (kind: 'Agent', name: 'reviewer', text: 'Reads a change before it is done', scope: 'user', path: ''),
    (kind: 'Command', name: '/standup', text: 'What was done since yesterday', scope: 'user', path: ''),
    (kind: 'Skill', name: 'figma-check', text: 'Compare a screen with its design', scope: 'design-kit', path: ''),
  ];
}
