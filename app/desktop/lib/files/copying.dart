// Files copied into a folder, here or on another computer: from the menu of the
// tree, with ⌘C and ⌘V, dropped from Finder, and from the page of a computer.

import 'dart:async';

import 'package:playdown_mobile/app/di/di.dart';

import '../data/models.dart';
import '../data/sample/data.dart' show thisNode;
import '../state/files.dart';
import '../state/window.dart';
import '../state/work.dart';
import 'desk.dart';

/// Files that were copied with ⌘C, and the words that are on the clipboard
/// since: once those are others, ⌘V is not about the files any more.
typedef CopiedFiles = ({Place place, List<String> paths, String words});

/// Files as they come from Finder, with their whole paths.
const fromFinder = Place(thisNode, '~');

String _nameOf(String path) => path.substring(path.lastIndexOf('/') + 1);

/// Copies [paths] of [from] into [folder] of [to], one after the other, and
/// says how it goes and how it went. Folders among them stay behind.
Future<void> copyFiles(
  Deps deps,
  WindowCubit window, {
  required Place from,
  required List<String> paths,
  required Place to,
  String folder = '',
}) async {
  final files = deps.read<FilesCubit>(), desk = FilesDesk.from(files);
  final here = window.state.place == to && folder.isNotEmpty;
  final where = here ? _nameOf(folder) : deps.read<DevicesCubit>().placeName(to);
  void say(String words, {bool bad = false}) => window.isClosed ? null : window.toast(words, bad: bad);

  // Said again and again while it takes longer, as what is said goes away.
  var now = paths.first, came = 0, size = 0;
  String mb(int n) => '${(n / 1000000).round()}';
  final slow = Timer.periodic(const Duration(seconds: 1), (_) {
    final far = size < 10000000 ? '' : ' · ${mb(came)} of ${mb(size)} MB';
    say('Copying ${_nameOf(now)} to $where…$far');
  });

  final done = <String>[], failed = <(String, String)>[];
  var folders = 0;
  for (final path in paths) {
    (now, came, size) = (path, 0, 0);
    try {
      if ((await files.lookUp(from, path))?.isFolder ?? false) {
        folders++;
        continue;
      }
      done.add(await files.copyInto(from, path, to, folder, part: (n, all) => (came, size) = (n, all)));
    } on Refused catch (e) {
      failed.add((_nameOf(path), e.words));
    }
  }
  slow.cancel();

  final what = switch (done) {
    [final one] => _nameOf(one),
    _ => '${done.length} files',
  };
  final left = folders == 0 ? '' : 'Folders are not copied';
  if (failed case [(final name, final why), ...]) {
    final some = failed.length == 1 ? '' : ', and ${failed.length - 1} more';
    say('Couldn’t copy $name$some: $why', bad: true);
  } else if (done.isEmpty) {
    say(left, bad: true);
  } else {
    say('Copied $what to $where${left.isEmpty ? '' : '. $left'}');
  }
  if (done.isEmpty || window.isClosed || window.state.place != to) return;
  if (folder.isNotEmpty) desk.toggleFolder(to, folder, true);
  desk.reveal(to, done.last, point: true);
}
