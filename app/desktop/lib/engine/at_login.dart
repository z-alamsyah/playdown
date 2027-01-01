// "Start at login" is the engine's (its own LaunchAgent). This is the icon in
// the menu bar beside it: a LaunchAgent too, there while that setting is on.

import 'dart:io';

class IconAtLogin {
  const IconAtLogin(this.file, this.helper);

  /// Null: not inside Playdown.app, or an engine with a folder of its own (a
  /// demo, a test), which does not start at login.
  static IconAtLogin? find([Map<String, String>? env, String? program]) {
    env ??= Platform.environment;
    final home = env['HOME'], inside = File(program ?? Platform.resolvedExecutable).parent.parent.path;
    final helper = File('$inside/Helpers/PlaydownMenuBar.app/Contents/MacOS/playdown-menubar');
    if (home == null || env['PLAYDOWN_ENGINE_HOME'] != null || !helper.existsSync()) return null;
    return IconAtLogin(File('$home/Library/LaunchAgents/$_label.plist'), helper.path);
  }

  static const _label = 'app.playdown.playdownDesktop.menubar';

  final File file;
  final String helper;

  /// [args]: what the app starts it with. Written again when the app has moved.
  void set(bool on, List<String> args) {
    try {
      if (!on) return file.existsSync() ? file.deleteSync() : null;
      final text = _plist([helper, ...args, '--login']);
      if (file.existsSync() && file.readAsStringSync() == text) return;
      file
        ..parent.createSync(recursive: true)
        ..writeAsStringSync(text);
    } on FileSystemException {
      // Without the icon at login the engine still starts, and the app shows it.
    }
  }

  static String _xml(String s) => s.replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;');

  static String _plist(List<String> words) =>
      '''
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>$_label</string>
  <key>ProgramArguments</key>
  <array>
${[for (final w in words) '    <string>${_xml(w)}</string>\n'].join()}  </array>
  <key>RunAtLoad</key><true/>
  <key>LimitLoadToSessionType</key><string>Aqua</string>
</dict>
</plist>
''';
}
