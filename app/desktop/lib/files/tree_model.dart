// The rows of the file tree, flat, as they are drawn from top to bottom.

import 'package:flutter/foundation.dart';

import '../state/files.dart';

@immutable
class TreeRow {
  const TreeRow(this.path, this.depth, {this.isFolder = false, this.isOpen = false, this.isField = false});

  /// The path; of a [isField] row the folder it is made in.
  final String path;
  final int depth;
  final bool isFolder, isOpen;

  /// A name being typed, for a new file or folder.
  final bool isField;

  String get name => path.substring(path.lastIndexOf('/') + 1);
  String get parent => parentOf(path);
}

String parentOf(String path) => path.contains('/') ? path.substring(0, path.lastIndexOf('/')) : '';
String joined(String folder, String name) => folder.isEmpty ? name : '$folder/$name';

/// Something being made: in which folder, and what.
@immutable
class NewEntry {
  const NewEntry(this.folder, {required this.isFolder});

  final String folder;
  final bool isFolder;
}

List<TreeRow> treeRows(FolderFiles files, Set<String> open, {String filter = '', NewEntry? making}) {
  final words = filter.trim().toLowerCase(), rows = <TreeRow>[];
  // With a filter: the files that match, in their folders, all of them open.
  final kept = words.isEmpty
      ? null
      : {
          for (final p in files.saved.keys)
            if (p.toLowerCase().contains(words)) p,
        };
  void add(String folder, int depth) {
    if (making != null && making.folder == folder) {
      rows.add(TreeRow(folder, depth, isFolder: making.isFolder, isField: true));
    }
    for (final e in files.children(folder)) {
      if (!e.isFolder) {
        if (kept == null || kept.contains(e.path)) rows.add(TreeRow(e.path, depth));
        continue;
      }
      if (kept != null && !kept.any((p) => p.startsWith('${e.path}/'))) continue;
      final isOpen = kept != null || open.contains(e.path);
      rows.add(TreeRow(e.path, depth, isFolder: true, isOpen: isOpen));
      if (isOpen) add(e.path, depth + 1);
    }
  }

  add('', 0);
  return rows;
}

/// Only the outermost of [paths]: a folder brings what is in it.
List<String> outermost(Iterable<String> paths) => [
  for (final p in paths)
    if (!paths.any((o) => o != p && p.startsWith('$o/'))) p,
];
