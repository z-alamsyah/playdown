// What can be done with files in the tree, and its right-click menu.

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../data/models.dart';
import '../kit/kit.dart';
import '../state/links.dart';
import '../state/files.dart';
import '../state/panes.dart';
import '../state/window.dart';
import 'compare.dart';
import 'desk.dart';
import 'tree_model.dart';

/// Copies words and says so.
void copyText(WindowCubit window, String text, [String said = 'Copied']) {
  Clipboard.setData(ClipboardData(text: text));
  window.toast(said);
}

class TreeActions {
  TreeActions(this.context, this.place);

  final BuildContext context;
  final Place place;

  FilesDesk get _desk => FilesDesk.of(context);
  FilesCubit get _files => _desk.files;
  WindowCubit get _window => context.window;

  /// Next to the file in front, or in [folder].
  static void startNew(WindowCubit window, FilesDesk desk, {required bool isFolder, String? folder}) {
    final place = window.state.place;
    if (place == null) return;
    final front = window.state.file;
    final f = desk.files.of(place);
    final into = folder ?? (front != null && f.exists(front) ? parentOf(front) : '');
    window.showLeft(LeftTab.files);
    if (into.isNotEmpty) {
      desk
        ..reveal(place, into)
        ..toggleFolder(place, into, true);
    }
    desk.making = (window: window.id, entry: NewEntry(into, isFolder: isFolder));
  }

  String? problem(String folder, String name) {
    if (name.contains('/')) return 'A name cannot have “/” in it.';
    return _files.of(place).exists(joined(folder, name)) ? '“$name” already exists here.' : null;
  }

  void make(String? name) {
    final entry = _desk.making?.entry;
    _desk.making = null;
    if (entry == null || name == null) return;
    final path = joined(entry.folder, name);
    if (entry.isFolder) {
      _files.createFolder(place, path);
      _desk.toggleFolder(place, path, true);
    } else {
      _files.create(place, path);
      _window.openTab(FileTab(path));
    }
  }

  void copyPaths(Iterable<String> paths) => copyText(
    _window,
    [for (final p in paths) _files.diskPath(place, p)].join('\n'),
    paths.length == 1 ? 'Path copied' : '${paths.length} paths copied',
  );

  Future<void> moveTo(List<String> paths, String folder) async {
    for (final p in paths) {
      final name = p.substring(p.lastIndexOf('/') + 1);
      if (parentOf(p) == folder || _files.move(place, p, joined(folder, name))) continue;
      final where = folder.isEmpty ? place.name : folder.substring(folder.lastIndexOf('/') + 1);
      await askChoice(
        _window,
        title: 'Couldn’t move $name',
        text: '$where already has a file with that name.',
        choices: const ['OK'],
      );
      return;
    }
    if (folder.isNotEmpty) _desk.toggleFolder(place, folder, true);
  }

  Future<void> delete(List<String> paths) async {
    final f = _files.of(place), folders = f.allFolders;
    final name = paths.first.substring(paths.first.lastIndexOf('/') + 1);
    final yes = await askFirst(
      _window,
      title: paths.length == 1 ? 'Move $name to Trash?' : 'Move ${paths.length} items to Trash?',
      yes: 'Move to Trash',
      danger: true,
      child: Container(
        constraints: const BoxConstraints(maxHeight: 240),
        clipBehavior: Clip.antiAlias,
        decoration: BoxDecoration(
          border: Border.all(color: Ink.line),
          borderRadius: BorderRadius.circular(6),
        ),
        child: ListView(
          shrinkWrap: true,
          children: [
            for (final (i, p) in paths.indexed)
              Container(
                height: 31,
                padding: const EdgeInsets.symmetric(horizontal: 11),
                decoration: BoxDecoration(
                  border: i == 0 ? null : Border(top: BorderSide(color: Ink.line)),
                ),
                child: Row(
                  spacing: 8,
                  children: [
                    folders.contains(p) ? FolderIcon(p) : FileIcon(p),
                    Expanded(
                      child: Text(p, style: Tx.row, maxLines: 1, overflow: TextOverflow.ellipsis),
                    ),
                  ],
                ),
              ),
          ],
        ),
      ),
    );
    if (!yes) return;
    for (final p in paths) {
      _files.delete(place, p);
    }
  }

  List<MenuEntry> menu(TreeRow r, Set<String> picked, {required VoidCallback rename}) {
    if (picked.length > 1) {
      return [
        MenuItem('Copy ${picked.length} paths', keys: '⌥⌘C', onTap: () => copyPaths(picked)),
        const MenuLine(),
        MenuItem('Delete ${picked.length} items', keys: '⌘⌫', onTap: () => delete(outermost(picked))),
      ];
    }
    final into = r.isFolder ? r.path : r.parent, other = _desk.toCompare;
    return [
      if (fileType(r.path) == FileType.html && !r.isFolder)
        MenuItem('Open in browser', onTap: () => openInItsApp(context.deps, _window, place, r.path)),
      MenuItem('Reveal in Finder', onTap: () => revealInFinder(context.deps, _window, place, r.path)),
      MenuItem('Copy path', keys: '⌥⌘C', onTap: () => copyPaths([r.path])),
      MenuItem('Copy relative path', onTap: () => copyText(_window, r.path, 'Path copied')),
      const MenuLine(),
      MenuItem('Rename…', keys: '↵', onTap: rename),
      MenuItem('New file…', onTap: () => startNew(_window, _desk, isFolder: false, folder: into)),
      MenuItem('New folder…', onTap: () => startNew(_window, _desk, isFolder: true, folder: into)),
      if (!r.isFolder) ...[
        const MenuLine(),
        MenuItem('Select for compare', onTap: () => _desk.toCompare = (place, r.path)),
        MenuItem(
          'Compare with selected',
          onTap: other == null || other.$1 != place || other.$2 == r.path
              ? null
              : () => openComparison(_window, Comparison.files(other.$2, r.path)),
        ),
      ],
      const MenuLine(),
      MenuItem('Delete', keys: '⌘⌫', onTap: () => delete([r.path])),
    ];
  }
}
