// What a link in a chat or a terminal offers on a right click: the same for
// every kind, as in the first Playdown.

import 'package:playdown_mobile/app/di/di.dart';

import '../data/models.dart';
import '../data/sample/data.dart' show thisNode;
import '../kit/kit.dart';
import '../state/files.dart';
import '../state/links.dart';
import '../state/window.dart';
import 'desk.dart';
import 'tree_actions.dart' show copyText;

List<MenuEntry> webMenu(Deps deps, WindowCubit window, String url) => [
  MenuItem('Open in browser', onTap: () => openInBrowser(deps, window, url)),
  MenuItem('Copy link', onTap: () => copyText(window, url, 'Link copied')),
];

/// For a file or a folder that is there. [path]: in the folder [place], or a
/// whole one. [shows]: it is text or a picture.
List<MenuEntry> fileMenu(
  Deps deps,
  WindowCubit window,
  Place place,
  String path, {
  bool shows = true,
  int? line,
  void Function()? onOpen,
}) {
  final files = deps.read<FilesCubit>();
  return [
    if (shows)
      MenuItem('Open in Playdown', onTap: onOpen ?? () => openPath(deps, window, place, path, line: line))
    else if (path.isEmpty || files.of(place).exists(path))
      MenuItem('Show in file tree', onTap: () => openPath(deps, window, place, path, shows: false)),
    if (place.node == thisNode) MenuItem('Reveal in Finder', onTap: () => revealInFinder(deps, window, place, path)),
    MenuItem('Copy path', onTap: () => copyText(window, files.diskPath(place, path), 'Path copied')),
  ];
}

/// Opens what can be shown; anything else is pointed at in the tree, or in
/// Finder when it is not in this folder.
void openPath(Deps deps, WindowCubit window, Place place, String path, {bool shows = true, int? line}) {
  if (shows) return window.openFile(path, line: line);
  final files = deps.read<FilesCubit>();
  if (path.isEmpty || files.of(place).exists(path)) {
    window.showLeft(LeftTab.files);
    if (path.isNotEmpty) FilesDesk.from(files).reveal(place, path, point: true);
    return;
  }
  revealInFinder(deps, window, place, path);
}
