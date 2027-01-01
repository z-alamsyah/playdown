// The bar over a file to find and replace in it, and the pieces the search
// column and the other find bars use too.

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../kit/kit.dart';
import 'search_model.dart';

/// Aa  ab  .*
class FindOptionButtons extends StatelessWidget {
  const FindOptionButtons({super.key, required this.value, required this.onChanged});

  final FindOptions value;
  final ValueChanged<FindOptions> onChanged;

  @override
  Widget build(BuildContext context) => Row(
    mainAxisSize: MainAxisSize.min,
    spacing: 4,
    children: [
      _one('Aa', 'Match case', value.matchCase, (v) => value.copyWith(matchCase: v)),
      _one('ab', 'Whole word', value.wholeWord, (v) => value.copyWith(wholeWord: v)),
      _one('.*', 'Regular expression', value.regex, (v) => value.copyWith(regex: v)),
    ],
  );

  Widget _one(String text, String name, bool on, FindOptions Function(bool v) to) => Tap(
    onTap: () => onChanged(to(!on)),
    label: name,
    tip: name,
    selected: on,
    radius: 4,
    builder: (context, s) => Container(
      width: 24,
      height: 22,
      alignment: Alignment.center,
      decoration: BoxDecoration(
        color: on ? context.accent.soft : (s.hovered ? Ink.hover : null),
        borderRadius: BorderRadius.circular(4),
      ),
      child: ExcludeSemantics(
        child: Text(text, style: mono(11, line: 16, color: on ? context.accent.onSoft : Ink.muted)),
      ),
    ),
  );
}

/// Enter goes to the next hit, with Shift to the one before.
class FindField extends StatelessWidget {
  const FindField({
    super.key,
    required this.controller,
    required this.focusNode,
    required this.onChanged,
    required this.onStep,
    required this.onClose,
    this.name = 'Find',
    this.icon = Ic.search,
  });

  final TextEditingController controller;
  final FocusNode focusNode;
  final ValueChanged<String> onChanged;
  final ValueChanged<int> onStep;
  final VoidCallback onClose;
  final String name;
  final String? icon;

  @override
  Widget build(BuildContext context) => CallbackShortcuts(
    bindings: {
      const SingleActivator(LogicalKeyboardKey.enter): () => onStep(1),
      const SingleActivator(LogicalKeyboardKey.enter, shift: true): () => onStep(-1),
    },
    child: Field(
      controller: controller,
      focusNode: focusNode,
      hint: name,
      icon: icon,
      height: 26,
      autofocus: true,
      onChanged: onChanged,
      onEscape: onClose,
    ),
  );
}

/// '2 of 7'
String hitWords(int at, int count, {bool typed = true, bool bad = false}) =>
    !typed ? '' : (bad ? 'Bad pattern' : (count == 0 ? 'No results' : '$at of $count'));

class FindBar extends StatelessWidget {
  const FindBar({
    super.key,
    required this.query,
    required this.replacement,
    required this.focusNode,
    required this.options,
    required this.words,
    required this.onLook,
    required this.onStep,
    required this.onReplace,
    required this.onReplaceAll,
    required this.onClose,
    required this.narrow,
  });

  final TextEditingController query, replacement;
  final FocusNode focusNode;
  final FindOptions options;
  final String words;
  final ValueChanged<FindOptions> onLook;
  final ValueChanged<int> onStep;

  /// Null where the text cannot be changed: a preview.
  final VoidCallback? onReplace, onReplaceAll;
  final VoidCallback onClose;

  /// Two rows.
  final bool narrow;

  @override
  Widget build(BuildContext context) {
    final close = IconBtn(Ic.close, 'Close find', size: 14, onTap: onClose);
    final find = [
      Flexible(
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 190),
          child: FindField(
            controller: query,
            focusNode: focusNode,
            onChanged: (_) => onLook(options),
            onStep: onStep,
            onClose: onClose,
          ),
        ),
      ),
      const SizedBox(width: 6),
      FindOptionButtons(value: options, onChanged: onLook),
      const SizedBox(width: 8),
      Semantics(liveRegion: true, child: Text(words, style: Tx.rowMuted)),
      const SizedBox(width: 6),
      IconBtn(Ic.up, 'Previous match', keys: '⇧↵', size: 15, onTap: () => onStep(-1)),
      const SizedBox(width: 6),
      IconBtn(Ic.arrowdown, 'Next match', keys: '↵', size: 15, onTap: () => onStep(1)),
    ];
    final replace = onReplace == null
        ? const <Widget>[]
        : [
            SizedBox(
              width: 150,
              child: Field(
                controller: replacement,
                hint: 'Replace',
                height: 26,
                onEscape: onClose,
                onSubmitted: (_) => onReplace!(),
              ),
            ),
            const SizedBox(width: 6),
            Btn('Replace', small: true, onTap: onReplace),
            const SizedBox(width: 6),
            Btn('All', small: true, tip: 'Replace all', onTap: onReplaceAll),
          ];
    final two = narrow && replace.isNotEmpty;
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 8),
      decoration: BoxDecoration(
        color: PdColors.low,
        border: Border(bottom: BorderSide(color: Ink.line)),
      ),
      child: two
          ? Column(
              children: [
                SizedBox(height: 36, child: Row(children: find)),
                SizedBox(height: 32, child: Row(children: [...replace, const Spacer(), close])),
                const SizedBox(height: 3),
              ],
            )
          : SizedBox(
              height: Sz.findBar - 1,
              child: Row(
                children: [
                  if (replace.isEmpty)
                    Expanded(child: Row(children: find))
                  else ...[
                    Expanded(child: Row(children: [...find, const SizedBox(width: 10), ...replace])),
                  ],
                  close,
                ],
              ),
            ),
    );
  }
}
