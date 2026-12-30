// Talking to it: hold right Option and speak, or tap it to start and again to
// stop. The mic of a chat and the command do the same. What was said goes in
// the field, the editor or the terminal that had the keyboard.

import 'dart:async';

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';
import 'package:playdown_mobile/features/composer/voice.dart' show VoiceEngine;
import 'package:re_editor/re_editor.dart' show CodeEditor;

import '../commands/commands.dart' show copyWords;
import '../kit/kit.dart';
import '../state/commands.dart';
import '../state/dictation.dart';
import '../state/settings.dart';
import '../state/tools.dart';
import '../state/window.dart';
import '../state/windows.dart';
import '../terminal/screen.dart' show TermScreen;

abstract final class VoiceSettings {
  static const on = Setting<bool>('voice.on', true, keep: true);
  static const language = Setting<int>('voice.language', 0, keep: true);
}

/// The chat whose mic was pressed; the phone's button does not say it.
PutWords? chatPressed;

/// [words] at the cursor of [field].
void insertWords(EditableTextState field, String words) {
  final now = field.textEditingValue, sel = now.selection;
  final at = sel.isValid ? sel : TextSelection.collapsed(offset: now.text.length);
  final before = at.start == 0 ? '' : now.text[at.start - 1];
  final put = before.trim().isEmpty ? words : ' $words';
  field.userUpdateTextEditingValue(
    TextEditingValue(
      text: now.text.replaceRange(at.start, at.end, put),
      selection: TextSelection.collapsed(offset: at.start + put.length),
    ),
    SelectionChangedCause.keyboard,
  );
}

/// Where the keyboard is now; words go there later too.
PutWords? _focused() {
  final at = FocusManager.instance.primaryFocus?.context;
  if (at == null) return null;
  final term = at.findAncestorWidgetOfExactType<TermScreen>();
  if (term != null) {
    if (term.readOnly) return null;
    return (words) {
      // As pasted text: a program never gets an Enter.
      term.terminal.paste('$words ');
      return at.mounted;
    };
  }
  final code = at.findAncestorWidgetOfExactType<CodeEditor>();
  if (code != null) {
    if (code.readOnly ?? false) return null;
    return (words) {
      if (at.mounted) code.controller?.replaceSelection(words);
      return at.mounted;
    };
  }
  final field = at.findAncestorStateOfType<EditableTextState>();
  if (field == null || field.widget.readOnly || field.widget.obscureText) return null;
  return (words) {
    if (field.mounted) insertWords(field, words);
    return field.mounted;
  };
}

/// Starts for [window], or ends what goes on.
Future<void> toggleDictation(Deps deps, WindowCubit window, [PutWords? to]) async {
  final d = deps.read<DictationCubit>();
  if (d.state.isOn) return _end(deps, window);
  await _begin(deps, window, to);
}

Future<void> _begin(Deps deps, WindowCubit window, [PutWords? to]) async {
  final voice = deps.read<VoiceCubit>();
  if (!voice.isReady) {
    // It may have been installed a moment ago.
    await window.orSay(voice.check());
    if (!voice.isReady) {
      window.toast('Install speech to text first', bad: true);
      return deps.read<WindowsCubit>().openSettings('Voice');
    }
  }
  final put = to ?? _focused();
  await window.did(
    deps.read<DictationCubit>().start(window.id, (words) {
      final done = put?.call(words) ?? false;
      // The field is gone, or there was none.
      if (!done) copyWords(window, words);
      return done;
    }),
  );
}

Future<void> _end(Deps deps, WindowCubit window) => window.did(deps.read<DictationCubit>().finish());

/// The phone's mic button. It never answers: what goes on is shown by
/// [DictationPill], and the words come into the field by themselves.
class DictationButton implements VoiceEngine {
  DictationButton(this._deps);

  final Deps _deps;

  @override
  Future<bool> start({
    required String language,
    required void Function(String words, bool isFinal) onWords,
    required void Function(double level) onLevel,
    required void Function(String error, bool permanent) onError,
    required void Function() onDone,
  }) {
    final id = _deps.read<WindowsCubit>().frontWork;
    if (id != null) unawaited(toggleDictation(_deps, _deps.read<WindowCubit>(id), chatPressed));
    return Completer<bool>().future;
  }

  @override
  Future<void> setLanguage(String language) async {}
  @override
  Future<void> stop() async {}
  @override
  Future<void> cancel() async {}
}

void registerVoiceCommands(Commands all) => all.add(
  Command(
    'chat.voice',
    'Dictate',
    group: 'Session',
    checked: (c) => c.deps.read<DictationCubit>().state.isOn,
    run: (c) => unawaited(toggleDictation(c.deps, c.window)),
  ),
);

/// Over a work window: hears the key, and shows what goes on.
class DictationPill extends StatefulWidget {
  const DictationPill({super.key});

  @override
  State<DictationPill> createState() => _DictationPillState();
}

class _DictationPillState extends State<DictationPill> {
  /// Alone for this long, right Option means it: with a key it is a letter or a
  /// shortcut.
  static const _pause = Duration(milliseconds: 150);

  /// Let go sooner than this it was a tap: it goes on until the next one.
  static const _tap = Duration(milliseconds: 250);

  static const _key = PhysicalKeyboardKey.altRight;

  late final Deps _deps = context.deps;
  late final WindowCubit _window = context.window;
  late final _dictation = _deps.read<DictationCubit>();
  late final AppLifecycleListener _life;
  Timer? _soon;
  final _held = Stopwatch();
  bool _isHeld = false;

  @override
  void initState() {
    super.initState();
    _dictation.state;
    FocusManager.instance.addEarlyKeyEventHandler(_onKey);
    // The key is let go of somewhere else: nobody would hear it.
    _life = AppLifecycleListener(
      onInactive: () {
        _soon?.cancel();
        if (_isHeld && _mine) _dictation.cancel();
        _isHeld = false;
      },
    );
  }

  @override
  void dispose() {
    FocusManager.instance.removeEarlyKeyEventHandler(_onKey);
    _life.dispose();
    _soon?.cancel();
    super.dispose();
  }

  bool get _mine => _dictation.state.isOn && _dictation.state.window == _window.id;

  KeyEventResult _onKey(KeyEvent e) {
    if (_deps.read<WindowsCubit>().state.active != _window.id) return KeyEventResult.ignored;
    if (e.physicalKey == _key) {
      _onOption(e);
      return KeyEventResult.ignored;
    }
    if (e is! KeyDownEvent) return KeyEventResult.ignored;
    _soon?.cancel();
    if (!_mine) return KeyEventResult.ignored;
    if (e.logicalKey == LogicalKeyboardKey.escape) {
      _isHeld = false;
      _dictation.cancel();
      return KeyEventResult.handled;
    }
    // Typing while it is held: the key was for something else.
    if (_isHeld) {
      _isHeld = false;
      _dictation.cancel();
    }
    return KeyEventResult.ignored;
  }

  void _onOption(KeyEvent e) {
    if (e is KeyDownEvent) {
      if (_mine) return unawaited(_end(_deps, _window));
      final others = HardwareKeyboard.instance;
      if (!_deps.read<SettingsCubit>().get(VoiceSettings.on) || !_deps.read<VoiceCubit>().isReady) return;
      if (others.isMetaPressed || others.isControlPressed || others.isShiftPressed) return;
      if (_dictation.state.step != DictationStep.off) return;
      _held
        ..reset()
        ..start();
      _soon = Timer(_pause, () {
        _isHeld = true;
        unawaited(_begin(_deps, _window));
      });
    } else if (e is KeyUpEvent) {
      if (_soon?.isActive ?? false) {
        // Before it began: a tap.
        _soon!.cancel();
        unawaited(_begin(_deps, _window));
      } else if (_isHeld) {
        if (_held.elapsed >= _tap) unawaited(_end(_deps, _window));
      }
      _isHeld = false;
    }
  }

  @override
  Widget build(BuildContext context) {
    final now = context.watch<DictationCubit>().state;
    if (now.step == DictationStep.off || now.window != _window.id) return const SizedBox.shrink();
    final writes = now.step == DictationStep.writing, s = now.seconds;
    return Center(
      heightFactor: 1,
      child: Semantics(
        liveRegion: true,
        label: writes ? 'Transcribing' : 'Recording',
        child: Container(
          height: 40,
          padding: const EdgeInsets.only(left: 14, right: 8),
          decoration: BoxDecoration(
            color: PdColors.elev,
            border: Border.all(color: writes ? Ink.line : PdColors.danger),
            borderRadius: BorderRadius.circular(20),
          ),
          child: Row(
            mainAxisSize: MainAxisSize.min,
            spacing: 10,
            children: writes
                ? [Text('Transcribing…', style: Tx.row), const SizedBox(width: 0)]
                : [
                    Container(
                      width: 9,
                      height: 9,
                      decoration: const BoxDecoration(color: PdColors.danger, shape: BoxShape.circle),
                    ),
                    Text('${s ~/ 60}:${(s % 60).toString().padLeft(2, '0')}', style: Tx.strong),
                    SizedBox(width: 90, child: _Level(now.level)),
                    Text('Esc cancels', style: Tx.rowMuted),
                    Btn('Stop', small: true, onTap: () => _end(_deps, _window)),
                  ],
          ),
        ),
      ),
    );
  }
}

class _Level extends StatelessWidget {
  const _Level(this.level);

  final double level;

  @override
  Widget build(BuildContext context) => ClipRRect(
    borderRadius: BorderRadius.circular(2),
    child: Container(
      height: 4,
      color: PdColors.highest,
      alignment: Alignment.centerLeft,
      child: FractionallySizedBox(
        widthFactor: level,
        heightFactor: 1,
        child: const ColoredBox(color: PdColors.danger),
      ),
    ),
  );
}
