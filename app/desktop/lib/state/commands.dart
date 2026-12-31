// Everything one can do by name. The menu bar, the palette, the shortcuts and
// the lists in Settings read this registry, so a command is written once:
//
//   void registerFilesCommands(Commands all) {
//     all.add(Command('file.save', 'Save', group: 'File',
//         shortcut: const SingleActivator(LogicalKeyboardKey.keyS, meta: true),
//         enabled: (c) => c.state.file != null,
//         run: (c) => …));
//   }
//
//   context.run('file.save');      from any widget

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../data/caps.dart';
import 'files.dart';
import 'keep.dart';
import 'settings.dart';
import 'terminals.dart';
import 'window.dart';
import 'windows.dart';
import 'work.dart';

/// Where a command runs: one window, and the app around it.
class CommandContext {
  const CommandContext(this.deps, this.windowId);

  final Deps deps;
  final String windowId;

  WindowCubit get window => deps.read<WindowCubit>(windowId);
  WindowState get state => window.state;
  WindowsCubit get windows => deps.read<WindowsCubit>();
  SessionsCubit get sessions => deps.read<SessionsCubit>();
  FilesCubit get files => deps.read<FilesCubit>();
  TerminalsCubit get terminals => deps.read<TerminalsCubit>();
  SettingsCubit get settings => deps.read<SettingsCubit>();
}

class Command {
  const Command(
    this.id,
    this.title, {
    required this.group,
    required this.run,
    this.shortcut,
    this.enabled,
    this.checked,
    this.hidden = false,
  });

  /// 'file.save': the area, then the act.
  final String id;

  /// 'Save', as in the menu.
  final String title;

  /// 'File', 'View', 'Session', … the menu it is in.
  final String group;
  final void Function(CommandContext c) run;
  final SingleActivator? shortcut;

  /// Null: always.
  final bool Function(CommandContext c)? enabled;

  /// For commands that switch something: whether it is on.
  final bool Function(CommandContext c)? checked;

  /// Not in the palette (Tab 1 to 9).
  final bool hidden;

  bool isEnabled(CommandContext c) => enabled?.call(c) ?? true;
}

class Commands {
  Commands([this._caps, this._needs = const {}]);

  final Caps? _caps;

  /// By command id: what the engine has to have for it.
  final Map<String, Cap> _needs;
  final Map<String, Command> _all = {};

  /// Whether [id] is there at all: not in a menu when the engine cannot do it.
  bool offers(String id, CommandContext? c) {
    final cap = _needs[id];
    return cap == null || (_caps?.has(cap, c?.state.place?.node) ?? true);
  }

  /// Whether it can run now.
  bool isOn(Command it, CommandContext c) => offers(it.id, c) && it.isEnabled(c);

  Iterable<Command> get all => _all.values;

  Command? find(String id) => _all[id];

  void add(Command c) {
    assert(!_all.containsKey(c.id), 'two commands are called ${c.id}');
    _all[c.id] = c;
  }

  /// False when there is no such command or it is off now.
  bool run(String id, CommandContext c) {
    final it = _all[id];
    if (it == null || !isOn(it, c)) return false;
    it.run(c);
    return true;
  }
}

/// The user's own shortcuts, over the built-in ones; null: none for it.
class ShortcutsCubit extends AppCubit<Map<String, SingleActivator?>> {
  ShortcutsCubit([Keep? keep]) : _keep = keep ?? Keep(), super(_read(keep?['shortcuts']));

  final Keep _keep;

  static Map<String, SingleActivator?> _read(Object? kept) => {
    if (kept is Map)
      for (final MapEntry(:key, :value) in kept.entries)
        if (key is String)
          if (value == null)
            key: null
          else if (value case {'key': final int id, 'with': final String mods})
            key: SingleActivator(
              LogicalKeyboardKey.findKeyByKeyId(id) ?? LogicalKeyboardKey(id),
              control: mods.contains('c'),
              alt: mods.contains('a'),
              shift: mods.contains('s'),
              meta: mods.contains('m'),
            ),
  };

  @override
  void emit(Map<String, SingleActivator?> state) {
    super.emit(state);
    _keep['shortcuts'] = plain(state);
  }

  /// As they are kept.
  static Map<String, Object?> plain(Map<String, SingleActivator?> all) => {
    for (final MapEntry(:key, :value) in all.entries)
      key: value == null
          ? null
          : {
              'key': value.trigger.keyId,
              'with':
                  '${value.control ? 'c' : ''}${value.alt ? 'a' : ''}${value.shift ? 's' : ''}${value.meta ? 'm' : ''}',
            },
  };

  SingleActivator? of(Command c) => state.containsKey(c.id) ? state[c.id] : c.shortcut;

  void set(String id, SingleActivator? keys) => emit({...state, id: keys});
  void reset(String id) => emit({...state}..remove(id));
  void resetAll() => emit(const {});
}

extension RunCommand on BuildContext {
  bool run(String id) => read<Commands>().run(id, CommandContext(deps, windowId));
}

/// '⇧⌘N', in the Mac's order.
String keysLabel(SingleActivator? a) {
  if (a == null) return '';
  final key = switch (a.trigger) {
    LogicalKeyboardKey.arrowLeft => '←',
    LogicalKeyboardKey.arrowRight => '→',
    LogicalKeyboardKey.arrowUp => '↑',
    LogicalKeyboardKey.arrowDown => '↓',
    LogicalKeyboardKey.enter => '↵',
    LogicalKeyboardKey.backspace => '⌫',
    LogicalKeyboardKey.escape => 'esc',
    LogicalKeyboardKey.space => 'Space',
    LogicalKeyboardKey.tab => 'Tab',
    LogicalKeyboardKey.minus => '-',
    final k => k.keyLabel.toUpperCase(),
  };
  return '${a.control ? '⌃' : ''}${a.alt ? '⌥' : ''}${a.shift ? '⇧' : ''}${a.meta ? '⌘' : ''}$key';
}
