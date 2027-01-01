// The icon of the menu bar at login: a file for macOS, only while it is wanted.

import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:playdown_desktop/engine/at_login.dart';

void main() {
  final dir = Directory.systemTemp.createTempSync('pd-login');
  tearDownAll(() => dir.deleteSync(recursive: true));

  test('written, followed when the app moves, and taken away', () {
    final app = '${dir.path}/A & B.app/Contents', me = {'HOME': dir.path};
    expect(IconAtLogin.find(me, '$app/MacOS/Playdown'), isNull, reason: 'no icon in it');
    File('$app/Helpers/PlaydownMenuBar.app/Contents/MacOS/playdown-menubar').createSync(recursive: true);
    expect(IconAtLogin.find({...me, 'PLAYDOWN_ENGINE_HOME': '/tmp/x'}, '$app/MacOS/Playdown'), isNull);

    final icon = IconAtLogin.find(me, '$app/MacOS/Playdown')!;
    icon.set(false, const []);
    expect(icon.file.existsSync(), isFalse);
    icon.set(true, const ['/x/engine.sock', '/x/engine.json']);
    final text = icon.file.readAsStringSync();
    expect(text, contains('A &amp; B.app'));
    expect(text, contains('<string>--login</string>'));
    expect(Process.runSync('plutil', ['-lint', icon.file.path]).exitCode, 0);
    icon.set(true, const ['/y/engine.sock']);
    expect(icon.file.readAsStringSync(), contains('/y/engine.sock'));
    icon.set(false, const []);
    expect(icon.file.existsSync(), isFalse);
  });
}
