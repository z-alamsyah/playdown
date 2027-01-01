// The palette (⌘K, ⌘P, ⇧⌘P, ⌘G) and the list of skills: one field, one list.

import 'dart:async';

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../data/models.dart';
import '../kit/kit.dart';
import '../sessions/actions.dart' show placeText;
import '../state/skills.dart';
import '../state/window.dart';
import '../state/work.dart';
import 'commands.dart';
import 'palette_items.dart';

class CommandPalette extends StatefulWidget {
  const CommandPalette({super.key, required this.mode, this.where, this.words = ''});

  final PaletteMode mode;

  /// Which of the past sessions; null: all.
  final bool Function(HistoryEntry)? where;

  /// Already in the field.
  final String words;

  @override
  State<CommandPalette> createState() => _CommandPaletteState();
}

class _CommandPaletteState extends State<CommandPalette> {
  late final _field = TextEditingController(text: widget.words);
  final _scroll = ScrollController();
  final _current = GlobalKey();
  int _at = 0;

  @override
  void initState() {
    super.initState();
    if (widget.mode == PaletteMode.past || widget.mode == PaletteMode.all) context.read<HistoryCubit>().look();
    if (widget.mode != PaletteMode.skills) return;
    unawaited(context.read<SkillsCubit>().look(context.window.state.place).then((_) {}, onError: (_) {}));
  }

  @override
  void dispose() {
    _field.dispose();
    _scroll.dispose();
    super.dispose();
  }

  static const _hints = {
    PaletteMode.files: 'Go to file',
    PaletteMode.commands: 'Run a command',
    PaletteMode.line: 'Line, or line:column',
    PaletteMode.skills: 'Search skills, agents and commands…',
    PaletteMode.past: 'Search past sessions',
  };

  void _goToLine() {
    final window = context.window, file = window.state.file;
    final m = RegExp(r'^\s*(\d+)(?:[:,]\s*(\d+))?\s*$').firstMatch(_field.text);
    if (m == null || file == null) return;
    final line = int.parse(m[1]!), column = int.parse(m[2] ?? '1');
    window
      ..closePopup()
      ..openFile(file, line: line < 1 ? 1 : line)
      ..changeFile(file, (v) => v.copyWith(column: column < 1 ? 1 : column));
  }

  KeyEventResult _key(KeyEvent e, List<PaletteItem> items) {
    if (e is KeyUpEvent) return KeyEventResult.ignored;
    switch (e.logicalKey) {
      case LogicalKeyboardKey.arrowDown when items.isNotEmpty:
        _move((_at + 1) % items.length);
      case LogicalKeyboardKey.arrowUp when items.isNotEmpty:
        _move((_at - 1) % items.length);
      case LogicalKeyboardKey.enter || LogicalKeyboardKey.numpadEnter:
        if (widget.mode == PaletteMode.line) {
          _goToLine();
        } else if (items.isNotEmpty) {
          final it = items[_at];
          HardwareKeyboard.instance.isMetaPressed ? (it.beside ?? it.open)() : it.open();
        }
      case LogicalKeyboardKey.escape:
        context.window.closePopup();
      default:
        return KeyEventResult.ignored;
    }
    return KeyEventResult.handled;
  }

  static const _pastRow = 41.0;

  void _move(int to) {
    setState(() => _at = to);
    if (widget.mode == PaletteMode.past && _scroll.hasClients) {
      // The rows out of sight are not built, so where it is is counted.
      final p = _scroll.position, top = to * _pastRow, end = top + _pastRow + 8 - p.viewportDimension;
      final at = p.pixels.clamp(end < top ? end : top, top).clamp(0.0, double.infinity);
      if (at != p.pixels) _scroll.jumpTo(at);
      return;
    }
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (_current.currentContext case final c?) {
        Scrollable.ensureVisible(c, alignmentPolicy: ScrollPositionAlignmentPolicy.keepVisibleAtEnd);
        Scrollable.ensureVisible(c, alignmentPolicy: ScrollPositionAlignmentPolicy.keepVisibleAtStart);
      }
    });
  }

  @override
  Widget build(BuildContext context) {
    final mode = widget.mode, line = mode == PaletteMode.line;
    final items = line ? const <PaletteItem>[] : paletteItems(context, mode, _field.text, where: widget.where);
    if (_at >= items.length) _at = 0;
    final empty = switch (mode) {
      PaletteMode.files => 'No files match.',
      PaletteMode.commands => 'No matching command.',
      PaletteMode.skills => 'Nothing matches',
      PaletteMode.past => 'No sessions match.',
      _ => 'No files, sessions or commands match.',
    };
    return LayoutBuilder(
      builder: (context, box) => Align(
        alignment: Alignment.topCenter,
        child: Appear(
          child: Semantics(
            container: true,
            label: _hints[mode] ?? searchHint(context),
            child: Container(
              width: 640,
              margin: const EdgeInsets.fromLTRB(16, 48, 16, 16),
              constraints: BoxConstraints(maxHeight: (box.maxHeight - 96).clamp(120, 620)),
              decoration: BoxDecoration(
                color: PdColors.high,
                border: Border.all(color: PdColors.outline),
                borderRadius: BorderRadius.circular(10),
                boxShadow: popShadows,
              ),
              child: Focus(
                canRequestFocus: false,
                skipTraversal: true,
                onKeyEvent: (_, e) => _key(e, items),
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    _input(mode),
                    if (!line) Container(height: 1, color: Ink.line),
                    if (!line)
                      Flexible(
                        child: items.isEmpty
                            ? Padding(
                                padding: const EdgeInsets.all(14),
                                child: Text(empty, style: Tx.rowMuted),
                              )
                            : mode == PaletteMode.past
                            // There can be hundreds: only those in sight are built.
                            ? ListView.builder(
                                controller: _scroll,
                                shrinkWrap: true,
                                padding: const EdgeInsets.fromLTRB(8, 8, 8, 5),
                                itemExtent: _pastRow,
                                itemCount: items.length,
                                itemBuilder: (_, i) => PaletteRow(items[i], current: i == _at),
                              )
                            : SingleChildScrollView(
                                controller: _scroll,
                                padding: const EdgeInsets.fromLTRB(8, 2, 8, 6),
                                child: Column(
                                  crossAxisAlignment: CrossAxisAlignment.stretch,
                                  children: [
                                    for (final (i, it) in items.indexed) ...[
                                      if (i == 0 || items[i - 1].section != it.section)
                                        SectionLabel(it.section, padding: const EdgeInsets.fromLTRB(4, 8, 0, 5)),
                                      KeyedSubtree(
                                        key: i == _at ? _current : null,
                                        child: PaletteRow(it, current: i == _at),
                                      ),
                                    ],
                                  ],
                                ),
                              ),
                      ),
                    if (!line) _Foot(mode, beside: items.isNotEmpty && items[_at].beside != null),
                  ],
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }

  Widget _input(PaletteMode mode) => SizedBox(
    height: 50,
    child: Padding(
      padding: const EdgeInsets.symmetric(horizontal: 14),
      child: Row(
        spacing: 10,
        children: [
          PdIcon(mode == PaletteMode.line ? Ic.hash : Ic.search, size: 18, color: Ink.muted),
          Expanded(
            child: PlainField(
              controller: _field,
              hint: _hints[mode] ?? searchHint(context),
              onChanged: (_) => setState(() => _at = 0),
            ),
          ),
        ],
      ),
    ),
  );
}

/// A field without a box, larger than those of the kit.
class PlainField extends StatefulWidget {
  const PlainField({super.key, required this.controller, required this.hint, required this.onChanged});

  final TextEditingController controller;
  final String hint;
  final ValueChanged<String> onChanged;

  @override
  State<PlainField> createState() => _PlainFieldState();
}

class _PlainFieldState extends State<PlainField> {
  final _focus = FocusNode();

  @override
  void dispose() {
    _focus.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => Semantics(
    label: widget.hint,
    textField: true,
    child: Stack(
      alignment: Alignment.centerLeft,
      children: [
        if (widget.controller.text.isEmpty)
          ExcludeSemantics(
            child: Text(widget.hint, style: ui(16, color: Ink.muted)),
          ),
        EditableText(
          controller: widget.controller,
          focusNode: _focus,
          autofocus: true,
          style: ui(16),
          cursorColor: PdColors.text,
          backgroundCursorColor: PdColors.outline,
          selectionColor: context.accent.main.withValues(alpha: .35),
          onChanged: widget.onChanged,
        ),
      ],
    ),
  );
}

class PaletteRow extends StatelessWidget {
  const PaletteRow(this.item, {super.key, required this.current});

  final PaletteItem item;
  final bool current;

  @override
  Widget build(BuildContext context) => Padding(
    padding: const EdgeInsets.only(bottom: 3),
    child: Tap(
      onTap: item.open,
      onSecondary: item.menu == null ? null : (at) => showMenuAt(context, at, item.menu!()),
      selected: current,
      radius: 6,
      builder: (context, s) => Container(
        constraints: const BoxConstraints(minHeight: 38),
        padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 3),
        decoration: BoxDecoration(
          color: current ? context.accent.soft : PdColors.elev,
          border: Border.all(color: current ? context.accent.main : (s.hovered ? PdColors.outline : Ink.line)),
          borderRadius: BorderRadius.circular(6),
        ),
        child: _content(context),
      ),
    ),
  );

  Widget _content(BuildContext context) {
    final grey = ui(12.5, color: Ink.muted);
    Widget text(String t, TextStyle style) => Text(t, style: style, maxLines: 1, overflow: TextOverflow.ellipsis);
    if (item.session case final s?) {
      return Padding(
        padding: const EdgeInsets.symmetric(vertical: 3),
        child: Row(
          crossAxisAlignment: CrossAxisAlignment.start,
          spacing: 9,
          children: [
            Padding(padding: const EdgeInsets.only(top: 3), child: StateGlyph(s.state)),
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  text(s.name, ui(14, w: FontWeight.w600)),
                  PlaceLine(placeText(context, s.place)),
                ],
              ),
            ),
            Text(s.age, style: grey),
          ],
        ),
      );
    }
    if (item.file case final f?) {
      final cut = f.lastIndexOf('/');
      return Row(
        spacing: 9,
        children: [
          FileIcon(f, size: 16),
          Expanded(child: text(f.substring(cut + 1), ui(14, w: FontWeight.w500))),
          Text(cut < 0 ? '' : f.substring(0, cut), style: grey),
        ],
      );
    }
    if (item.past case (final h, final place)?) {
      return Row(
        spacing: 12,
        children: [
          PdIcon(Ic.history, size: 14, color: Ink.muted),
          Expanded(child: text(h.name, ui(14))),
          SizedBox(width: 140, child: PlaceLine(place)),
          SizedBox(
            width: 66,
            child: Text(item.menu == null ? 'Open' : h.day, style: grey, textAlign: TextAlign.right, maxLines: 1),
          ),
        ],
      );
    }
    if (item.skill case final s?) {
      return Row(
        spacing: 9,
        children: [
          SizedBox(width: 62, child: Text(s.kind, style: grey)),
          SizedBox(width: 130, child: text(s.name, ui(14, w: FontWeight.w500))),
          Expanded(child: text(s.text, grey)),
          Text(s.scope, style: grey),
        ],
      );
    }
    final (words, keys) = item.command!;
    return Row(
      spacing: 9,
      children: [
        Expanded(child: text(words, ui(14))),
        if (keys.isNotEmpty) Text(keys, style: keys.contains('/') ? mono(11.5, color: Ink.muted) : grey),
      ],
    );
  }
}

class _Foot extends StatelessWidget {
  const _Foot(this.mode, {required this.beside});

  final PaletteMode mode;
  final bool beside;

  @override
  Widget build(BuildContext context) {
    final run = mode == PaletteMode.commands;
    return Container(
      height: 32,
      padding: const EdgeInsets.symmetric(horizontal: 14),
      alignment: Alignment.centerLeft,
      decoration: BoxDecoration(
        border: Border(top: BorderSide(color: Ink.line)),
      ),
      child: Text(
        [
          '↑↓ move',
          '↵ ${run ? 'run' : 'open'}',
          if (beside)
            switch (mode) {
              PaletteMode.skills => '⌘↵ type in the chat',
              PaletteMode.past => '⌘↵ open as terminal',
              _ => '⌘↵ open to the side',
            },
          'esc close',
        ].join('     '),
        style: ui(12, color: Ink.muted),
      ),
    );
  }
}
