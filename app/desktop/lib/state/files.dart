// The files of every folder: what is saved and what is typed but not saved.
// One truth for the tree, the open files, the palette and the search.

import 'package:flutter/foundation.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../data/models.dart';
import '../data/sample/files.dart';

@immutable
class FileEntry {
  const FileEntry(this.path, {required this.isFolder});

  /// From the folder of the window: 'src/api/paging.ts'
  final String path;
  final bool isFolder;

  String get name => path.substring(path.lastIndexOf('/') + 1);
}

/// Why a file is not shown, or not changed, like the others.
enum FileFact {
  /// Over 10 MB.
  tooLarge,

  /// Not text, and no picture.
  notText,

  /// A page that is too large to preview; its text opens.
  noPreview,
  readOnly,

  /// Looks like any other, but the disk refuses it when it is saved.
  locked;

  /// There is nothing to edit.
  bool get closed => this == tooLarge || this == notText;
}

enum SaveResult { saved, nothing, denied }

@immutable
class FolderFiles {
  const FolderFiles({this.saved = const {}, this.drafts = const {}, this.folders = const {}, this.facts = const {}});

  final Map<String, String> saved;

  /// Typed but not saved.
  final Map<String, String> drafts;

  /// Folders made here; the ones with files in them follow from [saved].
  final Set<String> folders;
  final Map<String, FileFact> facts;

  FolderFiles copyWith({
    Map<String, String>? saved,
    Map<String, String>? drafts,
    Set<String>? folders,
    Map<String, FileFact>? facts,
  }) => FolderFiles(
    saved: saved ?? this.saved,
    drafts: drafts ?? this.drafts,
    folders: folders ?? this.folders,
    facts: facts ?? this.facts,
  );

  String? text(String path) => drafts[path] ?? saved[path];
  bool isUnsaved(String path) => drafts.containsKey(path);
  bool exists(String path) => saved.containsKey(path) || allFolders.contains(path);

  Set<String> get allFolders => {
    for (final p in [...saved.keys, for (final f in folders) '$f/'])
      for (var i = p.indexOf('/'); i > 0; i = p.indexOf('/', i + 1)) p.substring(0, i),
  };

  /// What is in [folder] ('' = the top): folders first, by name.
  List<FileEntry> children([String folder = '']) {
    bool here(String p) =>
        folder.isEmpty ? !p.contains('/') : p.startsWith('$folder/') && !p.substring(folder.length + 1).contains('/');
    List<String> sorted(Iterable<String> all) =>
        all.where(here).toList()..sort((a, b) => a.toLowerCase().compareTo(b.toLowerCase()));
    return [
      for (final p in sorted(allFolders)) FileEntry(p, isFolder: true),
      for (final p in sorted(saved.keys)) FileEntry(p, isFolder: false),
    ];
  }
}

class FilesCubit extends AppCubit<Map<Place, FolderFiles>> {
  FilesCubit()
    : super({
        for (final MapEntry(:key, :value) in sampleFiles.entries)
          key: FolderFiles(saved: value, drafts: sampleDrafts[key] ?? const {}, facts: _facts(value)),
      });

  static const _none = FolderFiles();

  /// The sample names its files after what they show.
  static Map<String, FileFact> _facts(Map<String, String> files) => {
    for (final path in files.keys) path: ?sampleFacts[path],
  };

  FolderFiles of(Place? p) => state[p] ?? _none;

  void _set(Place p, FolderFiles Function(FolderFiles f) how) => emit({...state, p: how(of(p))});

  /// Typed text; back to the saved text means nothing to save.
  void edit(Place p, String path, String text) {
    final f = of(p);
    if (f.text(path) == text || f.facts[path] == FileFact.readOnly) return;
    _set(
      p,
      (f) => f.copyWith(drafts: f.saved[path] == text ? ({...f.drafts}..remove(path)) : {...f.drafts, path: text}),
    );
  }

  /// What could not be saved stays as typed. For a person: `saveFile`
  /// (lib/files/saving.dart), which also says so.
  SaveResult save(Place p, String path) {
    final text = of(p).drafts[path];
    if (text == null) return SaveResult.nothing;
    if (of(p).facts[path] == FileFact.locked) return SaveResult.denied;
    _set(p, (f) => f.copyWith(saved: {...f.saved, path: text}, drafts: {...f.drafts}..remove(path)));
    return SaveResult.saved;
  }

  void discard(Place p, String path) => _set(p, (f) => f.copyWith(drafts: {...f.drafts}..remove(path)));

  /// False when something with that name is there.
  bool create(Place p, String path, {String text = ''}) {
    if (of(p).exists(path)) return false;
    _set(p, (f) => f.copyWith(saved: {...f.saved, path: text}));
    return true;
  }

  bool createFolder(Place p, String path) {
    if (of(p).exists(path)) return false;
    _set(p, (f) => f.copyWith(folders: {...f.folders, path}));
    return true;
  }

  /// Renames or moves a file, or a folder with everything in it. Open tabs
  /// follow by themselves (WindowCubit listens to [moves]).
  bool move(Place p, String from, String to) {
    if (from == to || of(p).exists(to) || to.startsWith('$from/')) return false;
    String at(String path) =>
        path == from ? to : (path.startsWith('$from/') ? '$to${path.substring(from.length)}' : path);
    _set(
      p,
      (f) => f.copyWith(
        saved: {for (final e in f.saved.entries) at(e.key): e.value},
        drafts: {for (final e in f.drafts.entries) at(e.key): e.value},
        folders: {for (final d in f.folders) at(d)},
        facts: {for (final e in f.facts.entries) at(e.key): e.value},
      ),
    );
    moves.value = (p, at);
    return true;
  }

  void delete(Place p, String path) {
    bool gone(String x) => x == path || x.startsWith('$path/');
    _set(
      p,
      (f) => f.copyWith(
        saved: {...f.saved}..removeWhere((k, _) => gone(k)),
        drafts: {...f.drafts}..removeWhere((k, _) => gone(k)),
        facts: {...f.facts}..removeWhere((k, _) => gone(k)),
        folders: {
          for (final d in f.folders)
            if (!gone(d)) d,
        },
      ),
    );
    moves.value = (p, (x) => gone(x) ? null : x);
  }

  /// The last move or delete: the new path of an old one, null when it is gone.
  final moves = ValueNotifier<(Place, String? Function(String path))?>(null);

  @override
  Future<void> close() {
    moves.dispose();
    return super.close();
  }
}
