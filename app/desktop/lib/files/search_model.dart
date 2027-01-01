// Finding words in text: the options, and the search over a whole folder.

import 'package:flutter/foundation.dart';

import '../state/files.dart';

/// Aa  ab  .*
@immutable
class FindOptions {
  const FindOptions({this.matchCase = false, this.wholeWord = false, this.regex = false});

  final bool matchCase, wholeWord, regex;

  FindOptions copyWith({bool? matchCase, bool? wholeWord, bool? regex}) => FindOptions(
    matchCase: matchCase ?? this.matchCase,
    wholeWord: wholeWord ?? this.wholeWord,
    regex: regex ?? this.regex,
  );

  /// What the engine is asked for. It only knows whole words in an expression.
  String sent(String query) => regex && wholeWord ? '\\b(?:$query)\\b' : query;

  /// Null: nothing to look for, or an expression that cannot be read.
  RegExp? pattern(String query) {
    if (query.isEmpty) return null;
    final p = regex ? query : RegExp.escape(query);
    try {
      return RegExp(wholeWord ? '\\b(?:$p)\\b' : p, caseSensitive: matchCase);
    } on FormatException {
      return null;
    }
  }

  /// The new words for a hit; $1 is a group of an expression.
  String fill(Match m, String by) => regex
      ? by.replaceAllMapped(RegExp(r'\$(\d)'), (g) {
          final i = int.parse(g[1]!);
          return i <= m.groupCount ? m[i] ?? '' : g[0]!;
        })
      : by;
}

@immutable
class SearchHit {
  const SearchHit(this.line, this.text, this.start, this.end);

  /// From 1.
  final int line;
  final String text;
  final int start, end;
}

@immutable
class FileHits {
  const FileHits(this.path, this.hits);

  final String path;
  final List<SearchHit> hits;
}

/// What the Search tab of a folder shows.
class SearchState {
  String query = '', replacement = '';
  FindOptions options = const FindOptions();
  bool replacing = false;

  /// Files whose hits are folded away.
  final Set<String> folded = {};

  /// What the engine found for [query] and [options]; null: it looks in memory.
  List<FileHits>? found;

  /// Why the engine does not look for this expression.
  String? refused;

  /// It is still looking.
  bool busy = false;

  /// The hit opened last.
  (String, int, int)? opened;
}

const mostHits = 500;

/// Unsaved text counts: what is on the screen is what is found.
List<FileHits> searchFiles(FolderFiles files, String query, FindOptions options) {
  final p = options.pattern(query), out = <FileHits>[];
  if (p == null) return out;
  var left = mostHits;
  for (final path in files.paths.toList()..sort(_byFolder)) {
    final text = files.text(path);
    if (text == null || text.startsWith('data:')) continue;
    final hits = <SearchHit>[];
    for (final (i, line) in text.split('\n').indexed) {
      for (final m in p.allMatches(line)) {
        if (m.end == m.start) continue;
        if (left-- == 0) return [...out, if (hits.isNotEmpty) FileHits(path, hits)];
        hits.add(SearchHit(i + 1, line, m.start, m.end));
      }
    }
    if (hits.isNotEmpty) out.add(FileHits(path, hits));
  }
  return out;
}

/// The lines the engine found, as hits. It finds words in any case, and its
/// lines begin at the first letter and end after 200: what it found outside of
/// that is a hit without a mark. Files with typed text are looked through here.
List<FileHits> hitsOf(List<FoundLine> lines, FolderFiles files, String query, FindOptions options) {
  final p = options.pattern(query), by = <String, List<SearchHit>>{};
  if (p == null) return const [];
  // The engine looked for just this, so each of its lines counts.
  final exact = !options.matchCase && (options.regex || !options.wholeWord);
  var left = mostHits;
  for (final l in lines) {
    if (files.isUnsaved(l.path)) continue;
    if (exact && !p.hasMatch(l.text)) {
      if (left-- > 0) (by[l.path] ??= []).add(SearchHit(l.line, l.text, 0, 0));
      continue;
    }
    for (final m in p.allMatches(l.text)) {
      if (m.end == m.start || left-- <= 0) continue;
      (by[l.path] ??= []).add(SearchHit(l.line, l.text, m.start, m.end));
    }
  }
  final typed = FolderFiles(saved: files.drafts);
  final all = [for (final e in by.entries) FileHits(e.key, e.value), ...searchFiles(typed, query, options)];
  return all..sort((a, b) => _byFolder(a.path, b.path));
}

/// The order of the tree: folders before files.
int _byFolder(String a, String b) {
  final x = a.toLowerCase().split('/'), y = b.toLowerCase().split('/');
  for (var i = 0; ; i++) {
    final xEnd = i == x.length - 1, yEnd = i == y.length - 1;
    if (xEnd != yEnd) return xEnd ? 1 : -1;
    final c = x[i].compareTo(y[i]);
    if (c != 0 || xEnd) return c;
  }
}

/// New texts of all files with a hit, by path.
Map<String, String> replaceInFiles(FolderFiles files, String query, FindOptions options, String by, {String? only}) {
  final p = options.pattern(query);
  if (p == null) return const {};
  return {
    for (final f in searchFiles(files, query, options))
      if (only == null || f.path == only)
        f.path: [for (final l in files.text(f.path)!.split('\n')) l.replaceAllMapped(p, (m) => options.fill(m, by))]
            .join('\n'),
  };
}
