// The files on the disks of the computers, through their engines: the tree of a
// folder is listed when it is first looked at, a text is read when it is
// opened, and a save says which version it replaces.

import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:playdown_mobile/data/sync/models.dart' show Json;

import '../data/caps.dart';
import '../data/models.dart';
import '../data/sample/data.dart' show thisNode;
import '../kit/file_icon.dart' show FileType, fileType;
import '../state/files.dart';
import '../state/sources.dart' show Refused;
import 'fetch.dart';
import 'group.dart';
import 'local.dart';

class LiveFiles extends FilesCubit {
  LiveFiles(this._engines) : super.of(const {}) {
    final stop = _engines.each(
      (e) => [
        e.link.on('fs_change', (x) => _changed(e, x)),
        e.link.on('hello', (_) {
          // Another connection knows none of our watches, and we missed changes.
          for (final p in [..._looked]) {
            if (p.node == e.node) unawaited(_list(p, again: true));
          }
        }),
      ],
    );
    onClose(stop);
    onClose(() {
      for (final t in _soon.values) {
        t.cancel();
      }
    });
  }

  /// The engine watches 8 folders for one connection.
  static const _mostWatched = 8;

  final Engines _engines;
  Engine _on(Place p) => _engines.of(p.node);

  /// Folders that were asked for, the one looked at last at the end.
  final _looked = <Place>[];
  final _watched = <Place>[];
  final _stamps = <(Place, String), String>{};
  final _reading = <(Place, String), Future<void>>{};
  final _soon = <Place, Timer>{};
  static final _unknown = FolderFiles(known: false);

  @override
  bool get onDisk => true;

  @override
  String diskPath(Place p, [String path = '']) => _on(p).pathOf(p, path);

  /// The first who asks for a folder makes it be listed.
  @override
  FolderFiles of(Place? p) {
    if (p == null) return super.of(p);
    if (!_looked.contains(p)) {
      _looked.add(p);
      if (_on(p).up) scheduleMicrotask(() => _list(p, again: true));
    }
    return state[p] ?? _unknown;
  }

  String _within(Place p, String path) => path.substring(_on(p).pathOf(p).length + 1);

  @override
  Future<({String path, bool isFolder})?> lookUp(Place p, String path) async {
    final Object? got;
    try {
      got = await _on(p).call<Object?>('path_info', {'path': path, 'base': _on(p).pathOf(p)});
    } on Refused {
      return super.lookUp(p, path);
    }
    if (got is! Map) return null;
    final at = within(p, '${got['path']}');
    if (!isClosed && of(p).facts[at] == FileFact.gone) change(p, (f) => f.copyWith(facts: {...f.facts}..remove(at)));
    return (path: at, isFolder: got['dir'] == true);
  }

  @override
  Future<bool> canShow(Place p, String path) async {
    if (of(p).facts[path]?.closed ?? false) return false;
    if (of(p).text(path) != null) return true;
    try {
      await _get(p, path);
      return true;
    } on Refused {
      return false;
    }
  }

  @override
  Future<({String mime, String base64})?> partOf(Place p, String page, String part) async {
    try {
      final got = await _on(p).call<Json>('html_preview_file', {'page': _on(p).pathOf(p, page), 'path': part});
      return (mime: '${got['mime']}', base64: '${got['dataBase64']}');
    } on Refused {
      return null;
    }
  }

  // ---- the tree ----

  Future<void> _list(Place p, {bool again = false}) async {
    if (isClosed) return;
    // Nothing of files is shown then.
    if (!_on(p).can(Cap.files)) return;
    if (again) _watch(p);
    final Json got;
    try {
      got = await _on(p).call<Json>('list_dir_tree', {'path': _on(p).pathOf(p)});
    } on Refused catch (e) {
      if (again) _say('${p.name}: ${e.words}');
      return;
    }
    if (isClosed) return;
    final was = state[p] ?? _unknown, saved = <String, String?>{}, folders = <String>{};
    void add(Object? nodes) {
      for (final n in nodes is List ? nodes : const []) {
        if (n is! Map) continue;
        final path = _within(p, '${n['path']}');
        if (n['is_dir'] == true) {
          folders.add(path);
          add(n['children']);
        } else {
          saved[path] = was.saved[path];
        }
      }
    }

    add(got['nodes']);
    // Of a very large folder only the upper levels are listed: a file that was
    // opened deeper down is still there, unless reading it says otherwise.
    final cut = got['truncated'] == true;
    if (cut) {
      if (!was.known) _say('${p.name} is very large: folders deep inside look empty');
      for (final path in was.saved.keys) {
        if (saved.containsKey(path) || !_stamps.containsKey((p, path))) continue;
        saved[path] = was.saved[path];
        if (!again) unawaited(_check(p, path));
      }
    }
    // The listing does not tell of files of other folders.
    for (final path in was.saved.keys) {
      if (isElsewhere(path)) saved[path] = was.saved[path];
    }
    // A file with typed text stays open when it is gone: the strip says so.
    for (final path in was.drafts.keys) {
      if (!saved.containsKey(path)) {
        saved[path] = was.saved[path];
        if (was.known) onOutside?.call(p, path, null);
      }
    }
    final same =
        was.known &&
        was.saved.length == saved.length &&
        was.folders.length == folders.length &&
        saved.keys.every(was.saved.containsKey) &&
        folders.every(was.folders.contains);
    if (!same) change(p, (f) => f.copyWith(saved: saved, folders: folders, known: true));
    if (again) {
      for (final path in saved.keys) {
        if (_stamps.containsKey((p, path))) unawaited(_check(p, path));
      }
    }
  }

  void _watch(Place p) {
    _watched.remove(p);
    if (_watched.length >= _mostWatched) {
      final last = _watched.removeAt(0);
      _on(last).tell('fs_unwatch', {'path': _on(last).pathOf(last)});
    }
    _watched.add(p);
    _on(p).tell('fs_watch', {'path': _on(p).pathOf(p), 'keep': true});
  }

  void _changed(Engine on, Json e) {
    final p = _looked.where((p) => p.node == on.node && on.pathOf(p) == e['root']).firstOrNull;
    if (p == null) return;
    for (final path in e['paths'] is List ? e['paths'] as List : const []) {
      // The folder itself: more has changed than the system could tell.
      if (path == e['root']) {
        for (final (at, open) in [..._stamps.keys]) {
          if (at == p) unawaited(_check(p, open));
        }
      }
      if (!'$path'.startsWith('${_on(p).pathOf(p)}/')) continue;
      final rel = _within(p, '$path');
      touched.add((p, rel));
      if (_stamps.containsKey((p, rel))) unawaited(_check(p, rel));
    }
    // Many files change at once when an agent works: one listing for them.
    _soon[p] ??= Timer(const Duration(milliseconds: 400), () {
      _soon.remove(p);
      unawaited(_list(p));
    });
  }

  // ---- reading ----

  @override
  Future<void> load(Place p, String path) {
    if (of(p).text(path) != null || (of(p).facts[path]?.closed ?? false)) return Future.value();
    return _reading[(p, path)] ??= _read(p, path).whenComplete(() {
      _reading.remove((p, path));
    });
  }

  Future<void> _read(Place p, String path) async {
    try {
      final (text, stamp) = await _get(p, path);
      if (isClosed) return;
      _stamps[(p, path)] = stamp;
      change(p, (f) => f.copyWith(saved: {...f.saved, path: text}));
    } on Refused catch (e) {
      if (isClosed) return;
      final why = e.words.toLowerCase();
      final fact = why.contains('large') || why.contains('big')
          ? FileFact.tooLarge
          : why.contains('utf-8')
          ? FileFact.notText
          : null;
      if (fact == null && isElsewhere(path) && why.contains('no such')) {
        return change(p, (f) => f.copyWith(facts: {...f.facts, path: FileFact.gone}));
      }
      if (fact == null) return _say('Couldn’t open ${path.split('/').last}: ${e.words}');
      change(p, (f) => f.copyWith(facts: {...f.facts, path: fact}));
    }
  }

  Future<(String, String)> _get(Place p, String path) async {
    final at = {'path': _on(p).pathOf(p, path)};
    if (fileType(path) == FileType.image && !path.endsWith('.svg')) {
      final stat = await _on(p).call<Json>('stat', at);
      return (await _on(p).call<String>('read_image_data_url', at), '${stat['mtime']}-${stat['size']}');
    }
    final got = await _on(p).call<Json>('fs_read_stamped', at);
    return ('${got['text']}', '${got['stamp']}');
  }

  /// An open file may have changed on disk; our own saves have our stamp.
  Future<void> _check(Place p, String path) async {
    try {
      final (text, stamp) = await _get(p, path);
      if (isClosed || _stamps[(p, path)] == stamp) return;
      _stamps[(p, path)] = stamp;
      if (of(p).saved[path] != text) onOutside?.call(p, path, text);
    } on Refused catch (e) {
      if (!isClosed && e.words.toLowerCase().contains('no such')) {
        _stamps.remove((p, path));
        onOutside?.call(p, path, null);
      }
    }
  }

  // ---- writing ----

  @override
  Future<SaveResult> save(Place p, String path) async {
    final text = of(p).drafts[path];
    if (text == null) return SaveResult.nothing;
    final Json got;
    try {
      got = await _on(p).call<Json>('fs_write_stamped', {
        'path': _on(p).pathOf(p, path),
        'contents': text,
        'expect': ?_stamps[(p, path)],
      });
    } on Refused {
      return SaveResult.denied;
    }
    if (isClosed) return SaveResult.saved;
    if (got['conflict'] != null) {
      await _check(p, path);
      return SaveResult.conflict;
    }
    _stamps[(p, path)] = '${got['stamp']}';
    // What was typed while it was written is still to be saved.
    change(
      p,
      (f) => f.copyWith(
        saved: {...f.saved, path: text},
        drafts: f.drafts[path] == text ? ({...f.drafts}..remove(path)) : null,
      ),
    );
    return SaveResult.saved;
  }

  // Shown at once; when the disk refuses, it is said and the tree is listed
  // again as it is.

  @override
  bool create(Place p, String path, {String text = ''}) {
    if (!super.create(p, path, text: text)) return false;
    _do(p, () async {
      final at = _on(p).pathOf(p, path);
      await _on(p).call<Object?>('create_file', {'path': at});
      if (text.isNotEmpty) await _on(p).call<Object?>('write_file', {'path': at, 'contents': text});
      final (_, stamp) = await _get(p, path);
      _stamps[(p, path)] = stamp;
      return null;
    });
    return true;
  }

  @override
  bool createFolder(Place p, String path) {
    if (!super.createFolder(p, path)) return false;
    _do(p, () => _on(p).call<Object?>('create_dir', {'path': _on(p).pathOf(p, path)}));
    return true;
  }

  @override
  bool move(Place p, String from, String to) {
    if (!super.move(p, from, to)) return false;
    final at = moves.value!.$2;
    for (final key in _stamps.keys.where((k) => k.$1 == p).toList()) {
      final now = at(key.$2);
      if (now != null && now != key.$2) _stamps[(p, now)] = _stamps.remove(key)!;
    }
    _do(p, () => _on(p).call<Object?>('rename_path', {'from': _on(p).pathOf(p, from), 'to': _on(p).pathOf(p, to)}));
    return true;
  }

  @override
  void delete(Place p, String path) {
    final there = of(p).saved.containsKey(path) || of(p).folders.contains(path);
    _stamps.removeWhere((k, _) => k.$1 == p && (k.$2 == path || k.$2.startsWith('$path/')));
    super.delete(p, path);
    if (there) _do(p, () => _on(p).call<Object?>('delete_path', {'path': _on(p).pathOf(p, path)}));
  }

  /// What goes to another computer goes there in one message, of 16 MB at most.
  static const _mostThere = 12000000;
  static const _patience = Duration(hours: 1);

  @override
  Future<String> copyInto(
    Place from,
    String path,
    Place to,
    String folder, {
    void Function(int now, int all)? part,
  }) async {
    final src = _on(from).pathOf(from, path), dir = _on(to).pathOf(to, folder), name = src.split('/').last;
    Future<T> read<T>(Future<T> Function(Stream<List<int>> data, int size) take) =>
        fetchFile(_engines.local.program.socket, from.node, src, (data, size) {
          var now = 0;
          return take(
            data.map((d) {
              part?.call(now += d.length, size);
              return d;
            }),
            size,
          );
        });
    final String there;
    if (to.node != thisNode) {
      final bytes = await read((data, size) async {
        if (size > _mostThere) {
          throw const Refused('It is larger than 12 MB, the most that can be sent to another computer');
        }
        final all = BytesBuilder(copy: false);
        await data.forEach(all.add);
        return all.takeBytes();
      });
      final args = {'dir': dir, 'name': name, 'dataBase64': base64Encode(bytes)};
      there = await _on(to).call<String>('import_file', args, _patience);
    } else if (from.node == thisNode) {
      there = await _on(to).call<String>('copy_into', {'src': src, 'dir': dir}, _patience);
    } else {
      // Elsewhere first: nothing of half a file is ever in the folder.
      final aside = await Directory.systemTemp.createTemp('playdown-copy-');
      try {
        final file = File('${aside.path}/$name');
        await read((data, _) async {
          final to = file.openWrite();
          try {
            await to.addStream(data);
          } finally {
            await to.close();
          }
        });
        there = await _on(to).call<String>('copy_into', {'src': file.path, 'dir': dir}, _patience);
      } finally {
        await aside.delete(recursive: true);
      }
    }
    if (!isClosed && _looked.contains(to)) await _list(to);
    return within(to, there);
  }

  void _do(Place p, Future<Object?> Function() what) => unawaited(() async {
    try {
      await what();
    } on Refused catch (e) {
      _say(e.words);
      await _list(p);
    }
  }());

  void _say(String words) => troubles.isClosed ? null : troubles.add(words);

  @override
  Future<List<FoundLine>> linesWith(Place p, String words, {bool regex = false}) async {
    final got = await _on(p)
        .call<List<dynamic>>('search_in_files', {'root': _on(p).pathOf(p), 'query': words, if (regex) 'regex': true});
    return [
      for (final l in got)
        if (l is Map) (path: _within(p, '${l['path']}'), line: (l['line'] as int) + 1, text: '${l['text']}'),
    ];
  }
}
