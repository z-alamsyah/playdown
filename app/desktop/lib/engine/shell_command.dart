// A small script on the PATH, that asks macOS to open a folder with Playdown.

import 'dart:io';

import '../state/shell_command.dart';
import '../state/sources.dart' show Refused;

class LiveShellCommand extends ShellCommand {
  /// [folders]: tried in this order.
  LiveShellCommand([List<String>? folders])
    : _files = [
        for (final f
            in folders ?? ['/opt/homebrew/bin', '/usr/local/bin', '${Platform.environment['HOME']}/.local/bin'])
          File('$f/playdown'),
      ],
      super.of('') {
    emit(_files.where(_isOurs).firstOrNull?.path ?? '');
  }

  final List<File> _files;

  static const _mark = '# Playdown Desktop 2';
  static const _text =
      '#!/bin/sh\n$_mark: opens a folder, or the one a file is in.\n'
      'p=\${1:-.}\n[ -d "\$p" ] || p=\$(dirname "\$p")\nexec open -b app.playdown.playdownDesktop "\$p"\n';

  static bool _isOurs(File f) {
    try {
      return f.existsSync() && f.readAsStringSync().contains(_mark);
    } catch (_) {
      return false;
    }
  }

  @override
  Future<void> install() async {
    // Of the old Playdown, or somebody else's: it is not ours to replace.
    for (final f in _files) {
      if (FileSystemEntity.typeSync(f.path, followLinks: false) != FileSystemEntityType.notFound && !_isOurs(f)) {
        throw Refused('Another playdown command is there already: ${f.path}');
      }
    }
    for (final f in _files) {
      if (!f.parent.existsSync()) continue;
      try {
        f.writeAsStringSync(_text);
        if ((await Process.run('/bin/chmod', ['755', f.path])).exitCode == 0) return emit(f.path);
      } on FileSystemException {
        // Not ours to write in: the next one.
      }
    }
    throw const Refused('No writable folder in PATH');
  }

  @override
  Future<void> uninstall() async {
    try {
      _files.where(_isOurs).forEach((f) => f.deleteSync());
      emit('');
    } on FileSystemException {
      throw const Refused('It could not be removed');
    }
  }
}
