// Saving for a person: what the disk refuses is said, and stays unsaved.

import '../data/models.dart';
import '../state/files.dart';
import '../state/window.dart';

/// Whether nothing is left to save.
Future<bool> saveFile(FilesCubit files, WindowCubit window, Place place, String path) async {
  final why = switch (await files.save(place, path)) {
    SaveResult.saved || SaveResult.nothing => null,
    SaveResult.denied => 'permission denied',
    // The strip over the file says what can be done.
    SaveResult.conflict => 'it was changed on disk',
  };
  if (why == null) return true;
  window.toast('Couldn’t save ${path.substring(path.lastIndexOf('/') + 1)}: $why', bad: true);
  return false;
}
