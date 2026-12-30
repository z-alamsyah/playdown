// What happens on the sample's disk by itself, until the engine tells of real
// changes: an agent that finishes has written a file, and there is a picture.

import 'package:playdown_mobile/app/di/di.dart';

import '../data/models.dart';
import '../data/sample/data.dart';
import '../state/terminals.dart';
import '../state/work.dart';
import 'desk.dart';

final _following = Expando<bool>();

void followSampleDisk(Deps deps, FilesDesk desk) {
  // The engine tells of real changes.
  if (!deps.read<TerminalsCubit>().pretend || (_following[desk] ?? false)) return;
  _following[desk] = true;
  desk.files.create(webApp, 'public/diagram.png', text: _diagram);
  final sessions = deps.read<SessionsCubit>();
  final was = {for (final s in sessions.state) s.ref: s.state};
  sessions.stream.listen((all) {
    for (final s in all) {
      if (was[s.ref] == SessionState.work && s.state == SessionState.done) _wrote(desk, s.ref);
      was[s.ref] = s.state;
    }
  });
}

void _wrote(FilesDesk desk, SessionRef by) {
  void add(Place place, String path, String text) {
    final saved = desk.files.of(place).saved[path];
    if (saved != null && !saved.contains(text)) desk.changedOutside(place, path, '$saved\n$text');
  }

  if (by == intro) add(docsSite, 'docs/intro.md', '\nStart with [Install](install.md).');
  if (by == fixPaging) {
    add(webApp, 'src/api/paging.test.ts', '\ntest("no row twice", async () => {\n  await noRepeats(listOrders);\n});');
  }
}

const _diagram =
    'data:image/png;base64,'
    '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';
