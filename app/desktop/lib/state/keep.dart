// What stays when the app closes: settings, shortcuts, and the windows with
// what is open in them. One small file, written a moment after a change and
// when the app quits.
//
//   ~/Library/Application Support/app.playdown.playdownDesktop/desktop.json

import 'dart:async';
import 'dart:convert';
import 'dart:io';

class Keep {
  /// Without a [file] nothing is written (tests).
  Keep([this.file]) {
    try {
      _all = (jsonDecode(file!.readAsStringSync()) as Map).cast();
    } catch (_) {
      // None yet, or not readable: the app starts as if it were new.
    }
  }

  /// The app's own; null when there is no home folder. An engine with a folder
  /// of its own (a demo, a test) has its windows kept there, apart from yours.
  static File? place([String name = 'desktop']) {
    final home = Platform.environment['HOME'], own = Platform.environment['PLAYDOWN_ENGINE_HOME'];
    if (name == 'engine' && own != null) return File('$own/desktop.json');
    return home == null ? null : File('$home/Library/Application Support/app.playdown.playdownDesktop/$name.json');
  }

  final File? file;
  Map<String, Object?> _all = {};
  final Map<String, Object? Function()> _later = {};
  Timer? _soon;
  bool _closed = false;

  /// What came from the Playdown before 2.0 just now ('Theme, shortcuts'), for
  /// the start screen.
  String took = '';

  Object? operator [](String key) => _all[key];

  void operator []=(String key, Object? value) {
    value == null ? _all.remove(key) : _all[key] = value;
    changed();
  }

  /// [now] tells the value of [key] when it is time to write.
  void ask(String key, Object? Function() now) => _later[key] = now;

  /// Something that was given to [ask] is different.
  void changed() {
    if (file == null || _closed) return;
    _soon ??= Timer(const Duration(milliseconds: 500), write);
  }

  /// Those that [ask] was given are gone: nothing is written any more.
  void close() {
    _closed = true;
    _soon?.cancel();
  }

  void write() {
    if (_closed) return;
    _soon?.cancel();
    _soon = null;
    final to = file;
    if (to == null) return;
    for (final MapEntry(:key, :value) in _later.entries) {
      _all[key] = value();
    }
    try {
      to.parent.createSync(recursive: true);
      // Whole or not at all.
      File('${to.path}.new')
        ..writeAsStringSync(jsonEncode(_all), flush: true)
        ..renameSync(to.path);
    } on FileSystemException {
      // No room or no permission: it stays as it was.
    }
  }
}
