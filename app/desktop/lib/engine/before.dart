// What the Playdown before 2.0 kept for its window: theme, layout, shortcuts,
// folders and notes. Taken over once, by the app whose engine takes the place
// of that one (~/.playdown/engine); the engine does the same with its own part.
// The old files stay as they are, and what is set here already stays too.

import 'dart:convert';
import 'dart:io';

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart' show SingleActivator;

import '../data/sample/data.dart' show thisNode;
import '../files/desk.dart' show FilesDesk;
import '../settings/general.dart' show GeneralSettings;
import '../settings/tools.dart' show ToolSettings;
import '../state/commands.dart';
import '../state/keep.dart';
import '../state/settings.dart';
import '../voice/voice.dart' show VoiceSettings;
import 'lists.dart' show LivePlaces;

const _done = 'before';

/// None of the files is near this.
const _most = 8 << 20;

/// [person]: the home folder; [home]: the one of the engine.
void takeOver(Keep keep, {required String person, required String home, required Commands Function() commands}) {
  if (home != '$person/.playdown/engine' || keep[_done] == true) return;
  keep[_done] = true;
  Map<String, Object?> read(String name) {
    try {
      final f = File('$person/Library/Application Support/id.alamsyah.playdown/$name.json');
      return f.lengthSync() > _most ? const {} : (jsonDecode(f.readAsStringSync()) as Map).cast();
    } catch (_) {
      // There was none, or it cannot be read.
      return const {};
    }
  }

  final old = read('settings');
  bool put(String key, Object? value) {
    if (value == null || keep[key] != null) return false;
    keep[key] = value;
    return true;
  }

  bool set(Setting<Object> s, Object? value) => put('set.${s.id}', value);
  bool? flag(String key) => old[key] is bool ? old[key]! as bool : null;

  final theme = set(
    Settings.theme,
    old['themeAuto'] == true
        ? ThemePick.auto.name
        : switch (old['theme']) {
            'dark' || 'github-dark' => ThemePick.dark.name,
            'dim' => ThemePick.dimmed.name,
            'light' || 'github-light' => ThemePick.light.name,
            _ => null,
          },
  );
  if (old['zoom'] case final num zoom) set(Settings.zoom, zoom.toDouble().clamp(.7, 1.6));
  set(GeneralSettings.filesRight, switch (old['sidebarSide']) {
    'right' => true,
    'left' => false,
    _ => null,
  });
  set(GeneralSettings.notifyAsk, flag('agentNotifications'));
  set(GeneralSettings.notifyDone, flag('agentNotifications'));
  set(ToolSettings.sortKeys, flag('jsonSortKeys'));
  set(ToolSettings.meters, flag('metersChip'));
  set(VoiceSettings.on, flag('voiceEnabled'));
  set(VoiceSettings.language, switch (old['voiceLang']) {
    'auto' => 0,
    'id' => 1,
    'en' => 2,
    _ => null,
  });
  // The first window: its folder is picked from the recent ones.
  final layout = {
    'left': ?flag('sidebarVisible'),
    'leftWidth': ?old['sidebarWidth'],
    if (old['terminalSide'] case 'bottom' || 'right') 'dockSide': old['terminalSide'],
    'dockHeight': ?old['terminalHeight'],
    'dockWidth': ?old['terminalWidth'],
  };
  if (layout.isNotEmpty &&
      put('windows', [
        {'id': 'w1', 'front': true, ...layout},
      ])) {
    set(GeneralSettings.colour, switch (old['titlebarColor']) {
      'skyblue' => 0,
      'orange' => 1,
      'green' => 2,
      'darkred' => 3,
      'plain' => 4,
      _ => null,
    });
  }

  String short(String path) =>
      path == person || path.startsWith('$person/') ? '~${path.substring(person.length)}' : path;
  final folders = [
    if (old['recentFolders'] case final List<Object?> all)
      for (final f in all)
        if (f is String && f.startsWith('/')) short(f),
  ];
  if (folders.isNotEmpty) put(LivePlaces.kept, folders);

  final keys = _shortcuts(old['keymap'], commands());
  final shortcuts = keys.isNotEmpty && put('shortcuts', ShortcutsCubit.plain(keys));

  var count = 0;
  final notes = <String, Object?>{};
  if (read('annotations')['byFile'] case final Map<Object?, Object?> byFile) {
    for (final MapEntry(key: path, value: all) in byFile.entries) {
      if (path is! String || all is! List) continue;
      final those = [
        for (final n in all)
          // Its lines began at 0.
          if (n case {'line': final int line, 'quote': final String quote, 'text': final String text}
              when text.trim().isNotEmpty)
            {'line': line + 1, 'quote': quote, 'text': text.trim()},
      ];
      if (those.isEmpty) continue;
      count += those.length;
      notes['$thisNode ${short(path)}'] = those;
    }
  }
  final noted = notes.isNotEmpty && put(FilesDesk.kept, notes);

  final words = [
    if (theme) 'theme',
    if (shortcuts) 'shortcuts',
    if (noted) count == 1 ? '1 note' : '$count notes',
  ].join(', ');
  keep.took = words.isEmpty ? '' : words[0].toUpperCase() + words.substring(1);
}

/// Its names of what is called otherwise here. Pull requests and the meters of
/// the sidebar are not commands any more.
const _names = {
  'openFolder': 'place.open',
  'quickOpen': 'go.file',
  'globalSearch': 'edit.findInFiles',
  'commandPalette': 'go.command',
  'save': 'file.save',
  'gotoLine': 'go.line',
  'toggleView': 'file.preview',
  'toggleSidebar': 'view.left',
  'toggleOutline': 'file.outline',
  'closeTab': 'tab.close',
  'closeOtherTabs': 'tab.closeOthers',
  'closeAllTabs': 'tab.closeAll',
  'splitRight': 'pane.splitRight',
  'nextTab': 'tab.next',
  'prevTab': 'tab.previous',
  'focusNextGroup': 'pane.next',
  'focusPrevGroup': 'pane.previous',
  'zoomIn': 'zoom.in',
  'zoomOut': 'zoom.out',
  'zoomReset': 'zoom.reset',
  'formatDoc': 'edit.formatJson',
  'minifyDoc': 'edit.minifyJson',
  'toggleTerminal': 'view.dock',
  'newTerminal': 'terminal.new',
  // They went through the chats too.
  'nextTerminal': 'session.next',
  'prevTerminal': 'session.previous',
  'closeTerminal': 'terminal.kill',
  'focusTerminal': 'terminal.focus',
  'switchTerminalPane': 'terminal.switchPane',
  'toggleAnnotate': 'file.annotate',
  'browseSkills': 'agent.skills',
  'agentSetup': 'agent.setup',
  'toggleVoice': 'chat.voice',
  'toggleKeepAwake': 'app.awake',
  'newClaudeUi': 'agent.new',
  'resumeClaude': 'session.resume',
  'toggleClaudeView': 'chat.asTerminal',
  'openSettings': 'app.settings',
};

/// Only those the person chose. Another command here that has the same keys
/// from the start gives them up, as in Settings.
Map<String, SingleActivator?> _shortcuts(Object? keymap, Commands commands) {
  final own = <String, SingleActivator?>{};
  if (keymap is! Map) return own;
  for (final MapEntry(:key, :value) in keymap.entries) {
    final c = _names[key] == null ? null : commands.find(_names[key]!);
    if (c == null || value is! String) continue;
    final keys = _keys(value);
    // One that is not understood keeps what it has here.
    if (keys != null || value.isEmpty) own[c.id] = keys;
  }
  final taken = {for (final k in own.values) ?_label(k)};
  for (final c in commands.all) {
    if (!own.containsKey(c.id) && taken.contains(_label(c.shortcut))) own[c.id] = null;
  }
  return own;
}

String? _label(SingleActivator? k) => k == null ? null : keysLabel(k);

const _special = {
  'ArrowLeft': LogicalKeyboardKey.arrowLeft,
  'ArrowRight': LogicalKeyboardKey.arrowRight,
  'ArrowUp': LogicalKeyboardKey.arrowUp,
  'ArrowDown': LogicalKeyboardKey.arrowDown,
  'Enter': LogicalKeyboardKey.enter,
  'Tab': LogicalKeyboardKey.tab,
  'Space': LogicalKeyboardKey.space,
  'Backspace': LogicalKeyboardKey.backspace,
  'Delete': LogicalKeyboardKey.delete,
  'Escape': LogicalKeyboardKey.escape,
  'Home': LogicalKeyboardKey.home,
  'End': LogicalKeyboardKey.end,
  'PageUp': LogicalKeyboardKey.pageUp,
  'PageDown': LogicalKeyboardKey.pageDown,
  'F1': LogicalKeyboardKey.f1,
  'F2': LogicalKeyboardKey.f2,
  'F3': LogicalKeyboardKey.f3,
  'F4': LogicalKeyboardKey.f4,
  'F5': LogicalKeyboardKey.f5,
  'F6': LogicalKeyboardKey.f6,
  'F7': LogicalKeyboardKey.f7,
  'F8': LogicalKeyboardKey.f8,
  'F9': LogicalKeyboardKey.f9,
  'F10': LogicalKeyboardKey.f10,
  'F11': LogicalKeyboardKey.f11,
  'F12': LogicalKeyboardKey.f12,
};

/// 'Mod+Shift+P'. The key itself can be a plus.
SingleActivator? _keys(String combo) {
  final m = RegExp(r'^((?:(?:Mod|Ctrl|Alt|Shift)\+)*)(.+)$').firstMatch(combo);
  if (m == null) return null;
  final with_ = m[1]!.split('+'), name = m[2]!;
  final key =
      _special[name] ?? (name.length == 1 ? LogicalKeyboardKey.findKeyByKeyId(name.toLowerCase().codeUnitAt(0)) : null);
  if (key == null) return null;
  return SingleActivator(
    key,
    meta: with_.contains('Mod'),
    control: with_.contains('Ctrl'),
    alt: with_.contains('Alt'),
    shift: with_.contains('Shift'),
  );
}
