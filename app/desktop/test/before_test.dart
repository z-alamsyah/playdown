// What is taken over from the Playdown before 2.0, and which folder the engine
// says it uses. All files are made up.

import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:playdown_desktop/commands/registration.dart';
import 'package:playdown_desktop/data/models.dart' show Place;
import 'package:playdown_desktop/data/sample/data.dart' show thisNode;
import 'package:playdown_desktop/engine/before.dart';
import 'package:playdown_desktop/engine/program.dart';
import 'package:playdown_desktop/files/desk.dart';
import 'package:playdown_desktop/settings/settings.dart';
import 'package:playdown_desktop/shell/app.dart';
import 'package:playdown_desktop/state/commands.dart';
import 'package:playdown_desktop/state/files.dart';
import 'package:playdown_desktop/state/keep.dart';
import 'package:playdown_desktop/state/settings.dart';
import 'package:playdown_desktop/state/window.dart';
import 'package:playdown_desktop/state/windows.dart';
import 'package:playdown_desktop/voice/voice.dart' show VoiceSettings;
import 'package:playdown_mobile/app/di/di.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();
  late Directory person;
  late Map<String, String> before;
  setUp(() => person = Directory.systemTemp.createTempSync('before'));
  tearDown(() => person.deleteSync(recursive: true));

  File old(String name) => File('${person.path}/Library/Application Support/id.alamsyah.playdown/$name.json');
  void write(Object? settings, [Object? notes]) {
    old('settings')
      ..createSync(recursive: true)
      ..writeAsStringSync(settings is String ? settings : jsonEncode(settings));
    if (notes != null) old('annotations').writeAsStringSync(jsonEncode(notes));
    before = {for (final f in old('settings').parent.listSync().whereType<File>()) f.path: f.readAsStringSync()};
  }

  Keep take([Keep? keep, String home = '.playdown/engine']) {
    keep ??= Keep(File('${person.path}/desktop.json'));
    takeOver(keep, person: person.path, home: '${person.path}/$home', commands: allCommands);
    return keep;
  }

  test('theme, layout, shortcuts, folders and notes, and the old files stay', () async {
    final file = '${person.path}/code/web/docs/plan.md';
    write(
      {
        'theme': 'dim',
        'zoom': 1.2,
        'sidebarSide': 'right',
        'sidebarVisible': false,
        'terminalSide': 'right',
        'terminalWidth': 520,
        'titlebarColor': 'green',
        'agentNotifications': false,
        'jsonSortKeys': true,
        'metersChip': true,
        'voiceLang': 'id',
        'recentFolders': ['${person.path}/code/web', '/opt/work', 7],
        'keymap': {
          'newTerminal': 'Mod+Alt+T',
          'nextTerminal': 'Mod+Alt+N',
          'newClaudeUi': 'Ctrl+Shift+ArrowUp',
          // ⌘T opens a terminal here from the start.
          'openFolder': 'Mod+T',
          'closeTab': '',
          'zoomIn': 'Mod++',
          'save': 'Mod+Strange',
          'browsePrs': 'Mod+R',
        },
      },
      {
        'byFile': {
          file: [
            {'id': 'a', 'line': 10, 'quote': 'Sorting', 'text': 'Also the scroll', 'createdAt': 1},
            {'id': 'b', 'line': 2, 'quote': 'Plan', 'text': ' ', 'createdAt': 2},
          ],
          '/x.md': 'broken',
        },
      },
    );
    final keep = take();
    expect(keep.took, 'Theme, shortcuts, 1 note');

    final deps = desktopDeps([make<Keep>((_) => keep)]);
    final settings = deps.read<SettingsCubit>(), windows = deps.read<WindowsCubit>();
    expect(settings.get(Settings.theme), ThemePick.dimmed);
    expect(settings.get(Settings.zoom), 1.2);
    expect(settings.get(GeneralSettings.filesRight), true);
    expect(settings.get(GeneralSettings.notifyAsk), false);
    expect(settings.get(GeneralSettings.notifyDone), false);
    expect(settings.get(ToolSettings.sortKeys), true);
    expect(settings.get(ToolSettings.meters), true);
    expect(settings.get(VoiceSettings.language), 1);
    expect(windows.openKept(), true);
    final w = deps.read<WindowCubit>('w1').state;
    expect((w.place, w.left, w.dockSide, w.dockWidth), (null, false, DockSide.right, 520.0));
    expect(settings.get(GeneralSettings.colour), 2);
    expect(keep['folders'], ['~/code/web', '/opt/work']);

    final keys = deps.read<ShortcutsCubit>(), all = deps.read<Commands>();
    String of(String id) => keysLabel(keys.of(all.find(id)!));
    expect(of('terminal.new'), '⌥⌘T');
    expect(of('session.next'), '⌥⌘N');
    expect(of('agent.new'), '⌃⇧↑');
    expect(of('place.open'), '⌘T');
    expect(of('tab.close'), '');
    expect(of('zoom.in'), '⌘+');
    expect(of('file.save'), '⌘S', reason: 'not understood');

    final desk = FilesDesk.from(deps.read<FilesCubit>());
    final note = desk.notes(const Place(thisNode, '~/code/web'), 'docs/plan.md').single;
    expect((note.line, note.quote, note.text), (11, 'Sorting', 'Also the scroll'));
    expect(desk.notes(const Place(thisNode, '~/code'), 'web/docs/plan.md').single, note);

    keep.write();
    await deps.close();
    for (final MapEntry(:key, :value) in before.entries) {
      expect(File(key).readAsStringSync(), value);
    }
  });

  test('keys that another command has here go to the one that was chosen', () {
    write({
      'keymap': {'openFolder': 'Mod+T'},
    });
    final kept = take()['shortcuts']! as Map;
    expect(kept.containsKey('terminal.new'), true);
    expect(kept['terminal.new'], null);
  });

  test('what is set here stays, and it is asked once', () {
    write({'theme': 'light', 'zoom': 1.5});
    final file = File('${person.path}/desktop.json')..writeAsStringSync('{"set.theme":"dark"}');
    final keep = take(Keep(file));
    expect((keep['set.theme'], keep['set.zoom'], keep.took), ('dark', 1.5, ''));
    keep['set.zoom'] = null;
    keep.write();
    expect(take(Keep(file))['set.zoom'], null);
  });

  test('an engine beside the old one takes nothing; none or a broken file is no trouble', () {
    write({'theme': 'light'});
    final beside = take(null, '.playdown-next');
    expect((beside['set.theme'], beside['before']), (null, null));
    write('{"theme":');
    expect(take().took, '');
    old('settings').parent.deleteSync(recursive: true);
    expect(take().took, '');
  });

  test('notes stay, also when their file gets another name', () async {
    const place = Place(thisNode, '~/code/web-app');
    final file = File('${person.path}/desktop.json');
    var deps = desktopDeps([make<Keep>((_) => Keep(file))]);
    var desk = FilesDesk.from(deps.read<FilesCubit>());
    desk
      ..changeNote(desk.addNote(place, 'docs/plan.md', line: 3, quote: 'a'), 'first')
      ..addNote(place, 'docs/plan.md', line: 5, quote: 'no words yet');
    desk.files.move(place, 'docs/plan.md', 'docs/later.md');
    deps.read<Keep>().write();
    await deps.close();

    deps = desktopDeps([make<Keep>((_) => Keep(file))]);
    desk = FilesDesk.from(deps.read<FilesCubit>());
    expect(desk.notes(place, 'docs/plan.md').length, 0);
    expect(desk.notes(place, 'docs/later.md').single.text, 'first');
    desk.clearNotes(place, 'docs/later.md');
    expect(deps.read<Keep>()['notes'], null);
    await deps.close();
  });

  test('the engine says which folder is its own', () {
    final bin = File('${person.path}/engine')
      ..writeAsStringSync(
        '#!/bin/sh\n[ "\$*" = "status --json" ] && echo "{\\"running\\":false,\\"sock\\":\\"\$HOME/.playdown/engine/engine.sock\\"}"\n',
      );
    Process.runSync('chmod', ['+x', bin.path]);
    final env = {'HOME': person.path, 'PLAYDOWN_ENGINE_BIN': bin.path};
    expect(EngineProgram.find(env)!.home, '${person.path}/.playdown/engine');
    expect(EngineProgram.find({...env, 'PLAYDOWN_ENGINE_HOME': '/tmp/own'})!.home, '/tmp/own');
    expect(EngineProgram.find({...env, 'PLAYDOWN_ENGINE_BIN': '/none'})!.home, '${person.path}/.playdown-next');
  });
}
