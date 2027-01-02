// What the files area keeps for all windows and longer than its widgets: the
// text and undo of every open file, the notes on it, which folders of the tree
// are open, and the last search.

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';
import 'package:re_editor/re_editor.dart';

import '../state/sources.dart' show withSample;
import '../data/models.dart';
import '../state/files.dart';
import 'copying.dart' show CopiedFiles;
import 'find_hits.dart';
import 'search_model.dart';
import 'tree_model.dart';

/// Words a person put on a part of a file, to be sent to an agent.
class Note {
  Note({required this.line, required this.quote, this.text = ''});

  /// From 1, in the source.
  final int line;
  final String quote;
  String text;
}

/// One open file. Two panes on the same file share it, and so its undo.
class EditorDoc {
  EditorDoc._(this._desk, this.place, this.path, String text) : text = CodeLineEditingController.fromText(text) {
    _lines = this.text.codeLines;
    this.text.addListener(_typed);
  }

  final FilesDesk _desk;
  final Place place;
  String path;
  final CodeLineEditingController text;
  late final hits = FindHits(text);

  /// Of the editor that shows it, to be found by the commands.
  FocusNode? editor;
  late CodeLines _lines;
  bool _loading = false;

  void _typed() {
    if (_loading || identical(_lines, text.codeLines)) return;
    _lines = text.codeLines;
    _desk.files.edit(place, path, text.text);
  }

  /// The text was changed by something else: a replace in all files, a reload.
  void _take(String now) {
    if (now == text.text) return;
    final at = text.selection.extent;
    _loading = true;
    text.runRevocableOp(() => text.text = now);
    _loading = false;
    _lines = text.codeLines;
    final line = at.index.clamp(0, text.lineCount - 1);
    text.selection = CodeLineSelection.collapsed(index: line, offset: at.offset.clamp(0, text.codeLines[line].length));
  }

  /// Puts the caret at a place, from 1, in the middle when it was out of sight.
  void goTo(int line, [int column = 1]) {
    final i = (line - 1).clamp(0, text.lineCount - 1);
    text.selection = CodeLineSelection.collapsed(index: i, offset: (column - 1).clamp(0, text.codeLines[i].length));
    text.makeCursorCenterIfInvisible();
  }
}

enum DiskNews { changed, deleted }

class FilesDesk extends ChangeNotifier {
  FilesDesk._(this.files) {
    // Lives as long as the files do, so nothing is taken off again.
    files.moves.addListener(_moved);
    files.stream.listen((_) => _follow());
    files.onOutside = changedOutside;
    if (files.keep[kept] case final Map<String, Object?> all) {
      for (final MapEntry(:key, value: those) in all.entries) {
        final list = [
          for (final n in those is List ? those : const [])
            if (n case {'line': final int line, 'quote': final String quote, 'text': final String text})
              Note(line: line, quote: quote, text: text),
        ];
        if (list.isNotEmpty) _notes[key] = list..sort((a, b) => a.line.compareTo(b.line));
      }
    }
  }

  static final _all = Expando<FilesDesk>();

  static FilesDesk of(BuildContext context) => from(context.read<FilesCubit>());
  static FilesDesk from(FilesCubit files) => _all[files] ??= FilesDesk._(files);

  final FilesCubit files;
  final Map<(Place, String), EditorDoc> _docs = {};

  /// By computer and whole path, so that they are there from any folder around it.
  final Map<String, List<Note>> _notes = {};
  final Map<(Place, String), DiskNews> _disk = {};
  final Map<Place, SearchState> _searches = {};

  /// Open folders of the tree; the sample opens as in the design.
  final Map<Place, Set<String>> _open = {
    if (withSample) const Place('mac', '~/code/web-app'): {'docs', 'src', 'src/api', 'src/routes'},
  };

  /// The new file or folder whose name is being typed, and in which window:
  /// the menu bar can start it too.
  ({String window, NewEntry entry})? get making => _making;
  ({String window, NewEntry entry})? _making;
  set making(({String window, NewEntry entry})? to) {
    _making = to;
    notifyListeners();
  }

  /// The file picked with 'Select for compare'.
  (Place, String)? toCompare;

  /// What ⌘V in a tree is about.
  CopiedFiles? copied;

  EditorDoc doc(Place place, String path) =>
      _docs[(place, path)] ??= EditorDoc._(this, place, path, files.of(place).text(path) ?? '');

  // ---- the tree ----

  Set<String> openFolders(Place p) => _open[p] ??= {};

  void toggleFolder(Place p, String folder, [bool? to]) {
    final all = openFolders(p);
    if (to ?? !all.contains(folder)) {
      all.add(folder);
    } else {
      all.remove(folder);
    }
    notifyListeners();
  }

  /// Opens every folder above [path]. [point]: the tree picks it too and
  /// scrolls to it.
  void reveal(Place p, String path, {bool point = false}) {
    final all = openFolders(p), before = all.length;
    if (point) _pointed = (p, path);
    for (var i = path.indexOf('/'); i > 0; i = path.indexOf('/', i + 1)) {
      all.add(path.substring(0, i));
    }
    if (point || all.length != before) notifyListeners();
  }

  (Place, String)? _pointed;

  /// What the tree of [p] is to pick, once.
  String? takePointed(Place p) {
    final at = _pointed;
    if (at == null || at.$1 != p) return null;
    _pointed = null;
    return at.$2;
  }

  // ---- notes ----

  static const kept = 'notes';
  static String _whole(Place p, String path) => '${p.node} ${isElsewhere(path) ? path : '${p.path}/$path'}';

  List<Note> notes(Place p, String path) => _notes[_whole(p, path)] ?? const [];

  void _keepNotes() {
    final all = {
      for (final MapEntry(:key, :value) in _notes.entries)
        if (value.any((n) => n.text.isNotEmpty))
          key: [
            for (final n in value)
              if (n.text.isNotEmpty) {'line': n.line, 'quote': n.quote, 'text': n.text},
          ],
    };
    files.keep[kept] = all.isEmpty ? null : all;
  }

  Note addNote(Place p, String path, {required int line, required String quote}) {
    final all = _notes[_whole(p, path)] ??= [];
    final there = all.where((n) => n.line == line && n.quote == quote).firstOrNull;
    if (there != null) return there;
    final note = Note(line: line, quote: quote);
    all
      ..add(note)
      ..sort((a, b) => a.line.compareTo(b.line));
    notifyListeners();
    return note;
  }

  void changeNote(Note n, String text) {
    n.text = text.trim();
    // A note without words is no note.
    if (n.text.isEmpty) return removeNote(n);
    _keepNotes();
    notifyListeners();
  }

  void removeNote(Note n) {
    for (final l in _notes.values) {
      l.remove(n);
    }
    _keepNotes();
    notifyListeners();
  }

  void clearNotes(Place p, String path) {
    _notes.remove(_whole(p, path));
    _keepNotes();
    notifyListeners();
  }

  /// The notes as a message to an agent.
  String prompt(Place p, String path) => [
    'Notes on $path:',
    for (final (i, n) in notes(p, path).indexed)
      if (n.text.isNotEmpty) '${i + 1}. Line ${n.line}, “${n.quote}”: ${n.text}',
  ].join('\n');

  // ---- changed on disk ----

  DiskNews? news(Place p, String path) => _disk[(p, path)];

  /// What the file is on disk now, when that differs from what was opened.
  final Map<(Place, String), String> _onDisk = {};
  String? onDisk(Place p, String path) => _onDisk[(p, path)];

  /// Something outside changed a file: it is shown at once, unless there are
  /// edits that would be lost.
  void changedOutside(Place p, String path, String? now) {
    final f = files.of(p);
    if (f.isUnsaved(path)) {
      _disk[(p, path)] = now == null ? DiskNews.deleted : DiskNews.changed;
      if (now != null) _onDisk[(p, path)] = now;
      notifyListeners();
    } else if (now == null) {
      files.delete(p, path);
    } else {
      files.took(p, path, now);
    }
  }

  void reload(Place p, String path) {
    final now = _onDisk[(p, path)];
    settled(p, path);
    if (now == null) return;
    files.took(p, path, now);
  }

  /// The person decided; nothing more to say about it.
  void settled(Place p, String path) {
    _disk.remove((p, path));
    _onDisk.remove((p, path));
    notifyListeners();
  }

  // ---- search ----

  SearchState search(Place p) => _searches[p] ??= SearchState();

  void searchChanged() => notifyListeners();

  // ---- following the files ----

  void _follow() {
    for (final d in _docs.values) {
      final now = files.of(d.place).text(d.path);
      if (now != null) d._take(now);
    }
  }

  void _moved() {
    final (place, at) = files.moves.value!;
    void move<T>(Map<(Place, String), T> all, [void Function(T value, String to)? tell]) {
      for (final key in all.keys.toList()) {
        if (key.$1 != place) continue;
        final to = at(key.$2);
        if (to == key.$2) continue;
        final value = all.remove(key) as T;
        if (to == null) continue;
        all[(place, to)] = value;
        tell?.call(value, to);
      }
    }

    move(_docs, (d, to) => d.path = to);
    final above = _whole(place, '');
    for (final key in _notes.keys.where((k) => k.startsWith(above)).toList()) {
      final to = at(key.substring(above.length));
      final those = _notes.remove(key)!;
      if (to != null) _notes[_whole(place, to)] = those;
    }
    _keepNotes();
    move(_disk);
    move(_onDisk);
    final open = _open[place];
    if (open != null) _open[place] = {for (final f in open) ?at(f)};
    notifyListeners();
  }
}
