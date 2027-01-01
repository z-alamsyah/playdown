// Every command with its keys: click the keys, press the new ones.

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../kit/kit.dart';
import '../state/commands.dart';
import '../state/window.dart';

class ShortcutsSection extends StatefulWidget {
  const ShortcutsSection({super.key});

  @override
  State<ShortcutsSection> createState() => _ShortcutsSectionState();
}

class _ShortcutsSectionState extends State<ShortcutsSection> {
  String _query = '';
  String? _recording;

  /// Keys that another command has: they wait for a yes.
  (Command, SingleActivator, Command)? _conflict;

  static final _modifiers = {
    LogicalKeyboardKey.metaLeft,
    LogicalKeyboardKey.metaRight,
    LogicalKeyboardKey.shiftLeft,
    LogicalKeyboardKey.shiftRight,
    LogicalKeyboardKey.altLeft,
    LogicalKeyboardKey.altRight,
    LogicalKeyboardKey.controlLeft,
    LogicalKeyboardKey.controlRight,
    LogicalKeyboardKey.capsLock,
    LogicalKeyboardKey.fn,
  };

  KeyEventResult _pressed(Command c, KeyEvent e) {
    // Everything stays here while recording, else ⌘W would close the window.
    if (e is! KeyDownEvent || _modifiers.contains(e.logicalKey)) return KeyEventResult.handled;
    final keys = HardwareKeyboard.instance, own = context.read<ShortcutsCubit>();
    final plain = !keys.isMetaPressed && !keys.isControlPressed && !keys.isAltPressed && !keys.isShiftPressed;
    if (plain && e.logicalKey == LogicalKeyboardKey.escape) {
      setState(() => _recording = null);
      return KeyEventResult.handled;
    }
    if (plain && e.logicalKey == LogicalKeyboardKey.backspace) {
      own.set(c.id, null);
      setState(() => _recording = null);
      return KeyEventResult.handled;
    }
    // A letter alone would take it from every text field.
    if (!keys.isMetaPressed && !keys.isControlPressed && !keys.isAltPressed) return KeyEventResult.handled;
    final to = SingleActivator(
      e.logicalKey,
      meta: keys.isMetaPressed,
      control: keys.isControlPressed,
      alt: keys.isAltPressed,
      shift: keys.isShiftPressed,
    );
    final other = context.read<Commands>().all.where((o) {
      return o.id != c.id && keysLabel(own.of(o)) == keysLabel(to);
    }).firstOrNull;
    setState(() {
      _recording = null;
      other == null ? _give(own, c, to) : _conflict = (c, to, other);
    });
    return KeyEventResult.handled;
  }

  void _give(ShortcutsCubit own, Command c, SingleActivator to) =>
      keysLabel(to) == keysLabel(c.shortcut) ? own.reset(c.id) : own.set(c.id, to);

  @override
  Widget build(BuildContext context) {
    final own = context.watch<ShortcutsCubit>(), q = _query.trim().toLowerCase();
    final at = CommandContext(context.deps, context.windowId);
    bool offered(Command c) => context.read<Commands>().offers(c.id, at);
    final all = context.read<Commands>().all.where((c) => !c.hidden && offered(c)).toList();
    final shown = [
      for (final c in all)
        if ('${c.title} ${c.group} ${keysLabel(own.of(c))}'.toLowerCase().contains(q)) c,
    ];
    final groups = {for (final c in shown) c.group};
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Field(
          icon: Ic.search,
          hint: 'Search shortcuts',
          name: 'Search shortcuts',
          onChanged: (v) => setState(() => _query = v),
        ),
        if (shown.isEmpty)
          Padding(
            padding: const EdgeInsets.only(top: 14),
            child: Text('No shortcut matches.', style: Tx.rowMuted),
          ),
        for (final g in groups) ...[
          SectionLabel(g, padding: const EdgeInsets.fromLTRB(0, 18, 0, 6)),
          for (final c in shown)
            if (c.group == g) _row(own, c),
        ],
        const SizedBox(height: 14),
        Row(
          children: [
            Expanded(child: Text('${all.length} actions', style: Tx.rowMuted)),
            Btn('Reset all', small: true, onTap: own.state.isEmpty ? null : own.resetAll),
          ],
        ),
      ],
    );
  }

  Widget _row(ShortcutsCubit own, Command c) {
    final keys = keysLabel(own.of(c)), changed = own.state.containsKey(c.id), recording = _recording == c.id;
    final conflict = _conflict?.$1 == c ? _conflict : null;
    final note = conflict != null
        ? '${keysLabel(conflict.$2)} is used by ${conflict.$3.title.replaceAll('…', '')}'
        : (recording
              ? 'Esc cancels'
              : (changed
                    ? 'Changed. ${c.shortcut == null ? 'No default' : 'Default ${keysLabel(c.shortcut)}'}'
                    : null));
    return Container(
      constraints: const BoxConstraints(minHeight: 40),
      decoration: BoxDecoration(
        color: recording ? context.accent.soft : null,
        border: Border(bottom: BorderSide(color: Ink.line)),
      ),
      child: Row(
        spacing: 8,
        children: [
          Expanded(
            child: Text(c.title.replaceAll('…', ''), style: Tx.body, maxLines: 1, overflow: TextOverflow.ellipsis),
          ),
          if (note != null) Text(note, style: ui(12, color: conflict != null ? Ink.warn : Ink.muted)),
          if (conflict != null) ...[
            Btn('Cancel', small: true, onTap: () => setState(() => _conflict = null)),
            Btn(
              'Replace',
              small: true,
              kind: BtnKind.primary,
              onTap: () {
                own.set(conflict.$3.id, null);
                _give(own, c, conflict.$2);
                setState(() => _conflict = null);
              },
            ),
          ] else ...[
            if (changed && !recording) Btn('Reset', small: true, onTap: () => own.reset(c.id)),
            if (recording)
              _Recorder(
                key: ValueKey(c.id),
                onKey: (e) => _pressed(c, e),
                onLeft: () {
                  if (_recording == c.id) setState(() => _recording = null);
                },
                child: _cap('Press keys…', on: true),
              )
            else
              Tap(
                onTap: () => setState(() {
                  _recording = c.id;
                  _conflict = null;
                }),
                label: 'Shortcut of ${c.title}: ${keys.isEmpty ? 'not set' : keys}',
                radius: 5,
                builder: (_, s) => ExcludeSemantics(
                  child: _cap(keys.isEmpty ? 'not set' : keys, muted: keys.isEmpty, on: s.hovered),
                ),
              ),
          ],
        ],
      ),
    );
  }

  Widget _cap(String text, {bool muted = false, bool on = false}) => Container(
    width: 96,
    height: 24,
    alignment: Alignment.center,
    decoration: BoxDecoration(
      color: PdColors.elev,
      border: Border.all(color: on ? context.accent.main : PdColors.border),
      borderRadius: BorderRadius.circular(5),
    ),
    child: Text(text, style: ui(12, color: muted ? Ink.muted : PdColors.text)),
  );
}

/// Has the keyboard from when it is shown until [onLeft]: a click elsewhere, or
/// another window. It asks for it itself: `autofocus` gives it only to the first
/// one in a window, and something in Settings always has it already.
class _Recorder extends StatefulWidget {
  const _Recorder({super.key, required this.onKey, required this.onLeft, required this.child});

  final KeyEventResult Function(KeyEvent e) onKey;
  final VoidCallback onLeft;
  final Widget child;

  @override
  State<_Recorder> createState() => _RecorderState();
}

class _RecorderState extends State<_Recorder> {
  final _focus = FocusNode(debugLabel: 'Shortcut')..requestFocus();

  @override
  void dispose() {
    _focus.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => TapRegion(
    onTapOutside: (_) => widget.onLeft(),
    child: Focus(
      focusNode: _focus,
      onKeyEvent: (_, e) => widget.onKey(e),
      onFocusChange: (on) => on ? null : widget.onLeft(),
      child: widget.child,
    ),
  );
}
