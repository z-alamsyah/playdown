// One-line text fields and the field that opens a menu.

import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart' show TextField, InputDecoration, InputBorder;
import 'package:flutter/widgets.dart';

import '../theme/theme.dart';
import 'controls.dart';
import 'icon.dart';
import 'menu.dart';
import 'tap.dart';

/// A text field with a border: 28 high in forms, 24 over a list ([Field.filter]).
class Field extends StatefulWidget {
  const Field({
    super.key,
    this.controller,
    this.focusNode,
    this.hint = '',
    this.name,
    this.onChanged,
    this.onSubmitted,
    this.onEscape,
    this.icon,
    this.autofocus = false,
    this.selectAll = false,
    this.code = false,
    this.lines = 1,
    this.after,
    this.height = Sz.field,
    this.radius = 6,
    this.pit = false,
  });

  /// 'Filter files', over a list: lower, sunken, with an ✕ once there is text.
  const Field.filter({
    super.key,
    this.controller,
    this.focusNode,
    required this.hint,
    this.onChanged,
    this.onSubmitted,
    this.onEscape,
    this.icon = Ic.filter,
    this.autofocus = false,
  }) : name = hint,
       selectAll = false,
       code = false,
       lines = 1,
       after = null,
       height = 24,
       radius = 5,
       pit = true;

  final TextEditingController? controller;
  final FocusNode? focusNode;
  final String hint;

  /// For screen readers, when the hint does not say it.
  final String? name;
  final ValueChanged<String>? onChanged, onSubmitted;
  final VoidCallback? onEscape;
  final String? icon;

  /// [autofocus]: it takes the keyboard when it appears, whatever has it then.
  /// (That of Flutter only takes it when nothing has it, and the window always
  /// does.) [selectAll] picks the whole text at first, for renaming.
  final bool autofocus, selectAll;

  /// In Menlo.
  final bool code;

  /// More than one: as high as that many lines, Enter makes a new line.
  final int lines;

  /// At the end, inside the border.
  final Widget? after;
  final double height, radius;
  final bool pit;

  @override
  State<Field> createState() => _FieldState();
}

class _FieldState extends State<Field> {
  late final _own = TextEditingController();
  late final _ownFocus = FocusNode();

  TextEditingController get _text => widget.controller ?? _own;
  FocusNode get _focus => widget.focusNode ?? _ownFocus;

  @override
  void initState() {
    super.initState();
    if (widget.autofocus) _focus.requestFocus();
    if (widget.selectAll) _text.selection = TextSelection(baseOffset: 0, extentOffset: _text.text.length);
  }

  @override
  void dispose() {
    _own.dispose();
    _ownFocus.dispose();
    super.dispose();
  }

  void _clear() {
    _text.clear();
    widget.onChanged?.call('');
  }

  @override
  Widget build(BuildContext context) => CallbackShortcuts(
    bindings: {if (widget.onEscape != null) const SingleActivator(LogicalKeyboardKey.escape): widget.onEscape!},
    child: ListenableBuilder(
      listenable: Listenable.merge([_focus, _text]),
      builder: (context, _) {
        final large = widget.height >= Sz.searchField;
        final style = widget.code ? mono(large ? 13 : 12) : (large ? ui(14.5) : Tx.row);
        return Container(
          height: widget.lines > 1 ? widget.lines * 18 + 14 : widget.height,
          padding: EdgeInsets.symmetric(horizontal: widget.pit ? 7 : 9),
          decoration: BoxDecoration(
            color: widget.pit ? Ink.pit : PdColors.bg,
            border: Border.all(
              color: _focus.hasFocus ? context.accent.main : (widget.pit ? Ink.line : PdColors.border),
            ),
            borderRadius: BorderRadius.circular(widget.radius),
            boxShadow: [if (_focus.hasFocus) BoxShadow(color: context.accent.halo, spreadRadius: 3)],
          ),
          child: Row(
            children: [
              if (widget.icon != null) ...[PdIcon(widget.icon!, size: 14, color: Ink.muted), const SizedBox(width: 6)],
              Expanded(
                child: Semantics(
                  label: widget.name,
                  child: TextField(
                    controller: _text,
                    focusNode: _focus,
                    onChanged: widget.onChanged,
                    onSubmitted: widget.onSubmitted,
                    maxLines: widget.lines,
                    style: style,
                    cursorColor: context.accent.main,
                    cursorWidth: 1.5,
                    cursorHeight: large ? 17 : 15,
                    decoration: InputDecoration(
                      isDense: true,
                      border: InputBorder.none,
                      contentPadding: widget.lines > 1 ? const EdgeInsets.symmetric(vertical: 6) : EdgeInsets.zero,
                      hintText: widget.hint,
                      hintStyle: style.copyWith(color: Ink.muted),
                      hintMaxLines: 1,
                    ),
                  ),
                ),
              ),
              if (widget.pit && _text.text.isNotEmpty)
                IconBtn(Ic.close, 'Clear', onTap: _clear, size: 12, width: 18, height: 18),
              ?widget.after,
            ],
          ),
        );
      },
    ),
  );
}

/// Shows the choice, and a menu with all of them.
class SelectField<T> extends StatelessWidget {
  const SelectField({
    super.key,
    required this.value,
    required this.choices,
    required this.onPick,
    required this.name,
    this.width,
    this.leading,
  });

  final T value;

  /// Value and words.
  final List<(T, String)> choices;
  final ValueChanged<T> onPick;
  final String name;
  final double? width;

  /// Before the words: an icon.
  final Widget Function(T value)? leading;

  @override
  Widget build(BuildContext context) => Tap(
    onTap: () => showMenuUnder(context, [
      for (final (v, words) in choices)
        MenuItem(words, onTap: () => onPick(v), checked: v == value, leading: leading?.call(v)),
    ]),
    label: name,
    builder: (context, s) => Container(
      width: width,
      height: Sz.field,
      padding: const EdgeInsets.symmetric(horizontal: 9),
      decoration: BoxDecoration(
        color: PdColors.highest,
        border: Border.all(color: PdColors.border),
        borderRadius: BorderRadius.circular(6),
      ),
      child: Row(
        mainAxisSize: width == null ? MainAxisSize.min : MainAxisSize.max,
        spacing: 7,
        children: [
          if (leading != null) leading!(value),
          Flexible(
            fit: width == null ? FlexFit.loose : FlexFit.tight,
            child: Text(
              choices.where((c) => c.$1 == value).firstOrNull?.$2 ?? '',
              style: Tx.row,
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
            ),
          ),
          PdIcon(Ic.unfold, size: 14, color: Ink.muted),
        ],
      ),
    ),
  );
}
