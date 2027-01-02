// The files of every folder: what is saved and what is typed but not saved.
// One truth for the tree, the open files, the palette and the search.

import 'dart:async';
import 'dart:convert';

import 'package:flutter/foundation.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../data/models.dart';
import '../data/sample/files.dart';
import 'keep.dart';
import 'sources.dart' show Refused;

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
  /// More than the engine opens: 16 MB of text, a picture of 25 MB.
  tooLarge,

  /// Not text, and no picture.
  notText,

  /// A page that is too large to preview; its text opens.
  noPreview,
  readOnly,

  /// A file of another folder that is not there any more.
  gone,

  /// Looks like any other, but the disk refuses it when it is saved.
  locked;

  /// There is nothing to edit.
  bool get closed => this == tooLarge || this == notText;
}

/// Whether [path] is of another folder than the one of the window: a whole path.
bool isElsewhere(String path) => path.startsWith('/');

enum SaveResult { saved, nothing, denied, conflict }

/// A line with the words of a search, as the engine finds it.
typedef FoundLine = ({String path, int line, String text});

@immutable
class FolderFiles {
  FolderFiles({
    this.saved = const {},
    this.drafts = const {},
    this.folders = const {},
    this.facts = const {},
    this.known = true,
  });

  /// Null: there, but not read yet (FilesCubit.load).
  /// A file of another folder that was opened here has its whole path.
  final Map<String, String?> saved;

  /// The files of the folder itself.
  Iterable<String> get paths => saved.keys.where((p) => !isElsewhere(p));

  /// What is in it has been listed.
  final bool known;

  /// Typed but not saved.
  final Map<String, String> drafts;

  /// Folders made here; the ones with files in them follow from [saved].
  final Set<String> folders;
  final Map<String, FileFact> facts;

  FolderFiles copyWith({
    Map<String, String?>? saved,
    Map<String, String>? drafts,
    Set<String>? folders,
    Map<String, FileFact>? facts,
    bool? known,
  }) => FolderFiles(
    saved: saved ?? this.saved,
    drafts: drafts ?? this.drafts,
    folders: folders ?? this.folders,
    facts: facts ?? this.facts,
    known: known ?? this.known,
  );

  String? text(String path) => drafts[path] ?? saved[path];
  bool isUnsaved(String path) => drafts.containsKey(path);
  bool exists(String path) => saved.containsKey(path) || allFolders.contains(path);

  late final Set<String> allFolders = {
    for (final p in [...saved.keys, for (final f in folders) '$f/'])
      for (var i = p.indexOf('/'); i > 0; i = p.indexOf('/', i + 1)) p.substring(0, i),
  };

  /// What is in [folder] ('' = the top): folders first, by name.
  List<FileEntry> children([String folder = '']) => _in[folder] ?? const [];

  /// Worked out once: a folder may have thousands of files.
  late final Map<String, List<FileEntry>> _in = () {
    final all = <String, List<FileEntry>>{};
    void add(Iterable<String> paths, {required bool isFolder}) {
      final sorted = [for (final p in paths) (p.toLowerCase(), p)]..sort((a, b) => a.$1.compareTo(b.$1));
      for (final (_, p) in sorted) {
        final cut = p.lastIndexOf('/');
        (all[cut < 0 ? '' : p.substring(0, cut)] ??= []).add(FileEntry(p, isFolder: isFolder));
      }
    }

    add(allFolders, isFolder: true);
    add(paths, isFolder: false);
    return all;
  }();
}

class FilesCubit extends AppCubit<Map<Place, FolderFiles>> {
  FilesCubit()
    : super({
        for (final MapEntry(:key, :value) in sampleFiles.entries)
          key: FolderFiles(saved: value, drafts: sampleDrafts[key] ?? const {}, facts: _facts(value)),
      });

  FilesCubit.of(super.all);

  /// Where the notes on files stay (FilesDesk).
  Keep keep = Keep();

  static final _none = FolderFiles();

  /// The sample names its files after what they show.
  static Map<String, FileFact> _facts(Map<String, String> files) => {
    for (final path in files.keys) path: ?sampleFacts[path],
  };

  FolderFiles of(Place? p) => state[p] ?? _none;

  /// Whether [path] is there, as far as is known.
  bool mayHave(Place p, String path) => isElsewhere(path) || !of(p).known || of(p).exists(path);

  /// Reads a file that is listed but not read. Nothing to do for the sample.
  Future<void> load(Place p, String path) async {}

  /// The whole path, for Finder and the clipboard.
  String diskPath(Place p, [String path = '']) =>
      path.isEmpty ? p.path : (isElsewhere(path) ? path : '${p.path}/$path');

  /// [path] as it is written in [p]: '' for the folder itself, the whole path
  /// when it is somewhere else.
  String within(Place p, String path) {
    final root = diskPath(p), at = path.length > 1 && path.endsWith('/') ? path.substring(0, path.length - 1) : path;
    if (at == root) return '';
    return at.startsWith('$root/') ? at.substring(root.length + 1) : at;
  }

  /// Where a path leads that stands in a text of [p]; null: nothing is there.
  Future<({String path, bool isFolder})?> lookUp(Place p, String path) async {
    var at = within(p, path);
    if (at.startsWith('./')) at = at.substring(2);
    final f = of(p);
    if (at.isEmpty) return (path: at, isFolder: true);
    return f.exists(at) ? (path: at, isFolder: f.allFolders.contains(at)) : null;
  }

  /// Whether there is something to see in it here: text, or a picture.
  Future<bool> canShow(Place p, String path) async => !(of(p).facts[path]?.closed ?? false);

  /// [part] of the HTML page [page], from the folder of that page. Null: it is
  /// not there, or nothing that a page may have.
  Future<({String mime, String base64})?> partOf(Place p, String page, String part) async {
    final at = '${page.substring(0, page.lastIndexOf('/') + 1)}$part', text = of(p).text(at);
    final mime = const {'css': 'text/css', 'js': 'text/javascript', 'svg': 'image/svg+xml'}[at.split('.').last];
    return text == null || mime == null ? null : (mime: mime, base64: base64Encode(utf8.encode(text)));
  }

  /// Files that changed on disk, also those that nobody has opened.
  final touched = StreamController<(Place, String)>.broadcast();

  /// Not everything is in memory: [linesWith] looks through the disk.
  bool get onDisk => false;

  /// Lines with [words], capitals or not. With [regex] they are an expression.
  Future<List<FoundLine>> linesWith(Place p, String words, {bool regex = false}) async => const [];

  /// Told by the disk; null: gone. The one that shows the files listens.
  void Function(Place p, String path, String? now)? onOutside;

  /// Something could not be done after all, in words for a person.
  final troubles = StreamController<String>.broadcast();

  /// [path] is [text] on disk now, whatever was typed.
  void took(Place p, String path, String text) =>
      change(p, (f) => f.copyWith(saved: {...f.saved, path: text}, drafts: {...f.drafts}..remove(path)));

  @protected
  void change(Place p, FolderFiles Function(FolderFiles f) how) => emit({...state, p: how(of(p))});

  /// Typed text; back to the saved text means nothing to save.
  void edit(Place p, String path, String text) {
    final f = of(p);
    if (f.text(path) == text || f.facts[path] == FileFact.readOnly) return;
    change(
      p,
      (f) => f.copyWith(drafts: f.saved[path] == text ? ({...f.drafts}..remove(path)) : {...f.drafts, path: text}),
    );
  }

  /// What could not be saved stays as typed. For a person: `saveFile`
  /// (lib/files/saving.dart), which also says so.
  Future<SaveResult> save(Place p, String path) async {
    final text = of(p).drafts[path];
    if (text == null) return SaveResult.nothing;
    if (of(p).facts[path] == FileFact.locked) return SaveResult.denied;
    change(p, (f) => f.copyWith(saved: {...f.saved, path: text}, drafts: {...f.drafts}..remove(path)));
    return SaveResult.saved;
  }

  void discard(Place p, String path) => change(p, (f) => f.copyWith(drafts: {...f.drafts}..remove(path)));

  /// False when something with that name is there.
  bool create(Place p, String path, {String text = ''}) {
    if (of(p).exists(path)) return false;
    change(p, (f) => f.copyWith(saved: {...f.saved, path: text}));
    return true;
  }

  bool createFolder(Place p, String path) {
    if (of(p).exists(path)) return false;
    change(p, (f) => f.copyWith(folders: {...f.folders, path}));
    return true;
  }

  /// Renames or moves a file, or a folder with everything in it. Open tabs
  /// follow by themselves (WindowCubit listens to [moves]).
  bool move(Place p, String from, String to) {
    if (from == to || of(p).exists(to) || to.startsWith('$from/')) return false;
    String at(String path) =>
        path == from ? to : (path.startsWith('$from/') ? '$to${path.substring(from.length)}' : path);
    change(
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

  /// Copies the file [path] of [from] into [folder] of [to], also when that is
  /// on another computer, and gives the path it has there: a name that is taken
  /// gets a number. [part] hears how many bytes of how many have come.
  Future<String> copyInto(
    Place from,
    String path,
    Place to,
    String folder, {
    void Function(int now, int all)? part,
  }) async {
    final text = of(from).saved[path];
    if (text == null) throw const Refused('No such file');
    final cut = path.lastIndexOf('/') + 1, dot = path.lastIndexOf('.');
    final end = dot > cut ? dot : path.length, into = folder.isEmpty ? '' : '$folder/';
    String name(int n) => '$into${path.substring(cut, end)}${n == 0 ? '' : ' ($n)'}${path.substring(end)}';
    var n = 0;
    while (of(to).exists(name(n))) {
      n++;
    }
    change(to, (f) => f.copyWith(saved: {...f.saved, name(n): text}));
    return name(n);
  }

  void delete(Place p, String path) {
    bool gone(String x) => x == path || x.startsWith('$path/');
    change(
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
    unawaited(troubles.close());
    unawaited(touched.close());
    return super.close();
  }
}
