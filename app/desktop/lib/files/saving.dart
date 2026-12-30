// Saving for a person: what the disk refuses is said, and stays unsaved.

import '../data/models.dart';
import '../state/files.dart';
import '../state/window.dart';

/// Whether nothing is left to save.
bool saveFile(FilesCubit files, WindowCubit window, Place place, String path) {
  if (files.save(place, path) != SaveResult.denied) return true;
  window.toast('Couldn’t save ${path.substring(path.lastIndexOf('/') + 1)}: permission denied', bad: true);
  return false;
}
