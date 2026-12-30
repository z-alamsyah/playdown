// Web addresses open in the Mac's browser, files in Finder or their app.

import 'package:playdown_mobile/app/di/di.dart';

import '../data/models.dart';
import '../data/sample/data.dart' show thisNode;
import 'files.dart';
import 'window.dart';
import 'windows.dart';
import 'work.dart';

Future<void> openInBrowser(Deps deps, WindowCubit window, String url) async {
  if (!await deps.read<NativeWindows>().openUrl(url)) window.toast("Couldn't open $url", bad: true);
}

/// Shows [path] of [place] in Finder; the folder itself with ''.
Future<void> revealInFinder(Deps deps, WindowCubit window, Place place, String path) =>
    _onThisMac(deps, window, place, path, deps.read<NativeWindows>().reveal);

/// Opens [path] of [place] in the app the Mac uses for it: a page in the browser.
Future<void> openInItsApp(Deps deps, WindowCubit window, Place place, String path) =>
    _onThisMac(deps, window, place, path, deps.read<NativeWindows>().openFile);

Future<void> _onThisMac(
  Deps deps,
  WindowCubit window,
  Place place,
  String path,
  Future<bool> Function(String path) act,
) async {
  if (place.node != thisNode) {
    return window.toast('This file is on ${deps.read<DevicesCubit>().nameOf(place.node)}');
  }
  // The sample files are only in memory.
  if (!await act(deps.read<FilesCubit>().diskPath(place, path))) {
    window.toast('Sample file: it is not on this disk');
  }
}
