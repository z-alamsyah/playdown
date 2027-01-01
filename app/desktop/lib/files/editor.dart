// The text of a file, with colours, line numbers and the caret's line.

import 'package:flutter/gestures.dart' show kSecondaryButton;
import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';
import 'package:playdown_mobile/app/theme/tokens.dart' show PdFonts;
import 'package:re_editor/re_editor.dart';

import '../kit/kit.dart';
import '../state/settings.dart';
import 'desk.dart';
import 'syntax.dart';

class TextEditor extends StatefulWidget {
  const TextEditor({super.key, required this.doc, required this.focusNode, required this.menu, this.readOnly = false});

  final EditorDoc doc;
  final FocusNode focusNode;
  final bool readOnly;

  /// The right-click menu.
  final List<MenuEntry> Function() menu;

  @override
  State<TextEditor> createState() => _TextEditorState();
}

class _TextEditorState extends State<TextEditor> implements SelectionToolbarController {
  Offset _at = Offset.zero;

  @override
  void hide(BuildContext context) {}

  @override
  void show({
    required BuildContext context,
    required CodeLineEditingController controller,
    required TextSelectionToolbarAnchors anchors,
    Rect? renderRect,
    required LayerLink layerLink,
    required ValueNotifier<bool> visibility,
  }) => showMenuAt(this.context, _at, widget.menu());

  @override
  Widget build(BuildContext context) {
    context.watch<PaletteCubit>();
    final caretLine = context.accent.main.withValues(alpha: Ink.isLight ? .1 : .12);
    final size = context.select((SettingsCubit s) => s.get(Settings.editorSize));
    final wrap = context.select((SettingsCubit s) => s.get(Settings.wordWrap));
    return ClipRect(
      child: Listener(
        onPointerDown: (e) => e.buttons == kSecondaryButton ? _at = e.position : null,
        child: CodeEditor(
          // The painted lines are kept; a new theme starts them again.
          key: ValueKey((Ink.theme, size, wrap)),
          controller: widget.doc.text,
          findController: widget.doc.hits,
          focusNode: widget.focusNode,
          readOnly: widget.readOnly,
          toolbarController: this,
          shortcutsActivatorsBuilder: const _Keys(),
          chunkAnalyzer: const NonCodeChunkAnalyzer(),
          wordWrap: wrap,
          padding: const EdgeInsets.fromLTRB(0, 6, 12, 6),
          style: CodeEditorStyle(
            fontSize: size,
            fontFamily: PdFonts.mono,
            fontFamilyFallback: PdFonts.monoFallback,
            fontHeight: 1.5,
            textColor: PdColors.text,
            backgroundColor: null,
            selectionColor: context.accent.main.withValues(alpha: .32),
            highlightColor: PdColors.findMatchBg,
            cursorColor: context.accent.main,
            cursorWidth: 1.5,
            codeTheme: codeTheme(widget.doc.path),
          ),
          indicatorBuilder: (context, text, chunks, notifier) => CustomPaint(
            painter: _CaretLine(notifier, caretLine),
            child: Padding(
              padding: const EdgeInsets.only(right: 14),
              child: SizedBox(
                width: 38,
                child: Align(
                  alignment: Alignment.topRight,
                  child: DefaultCodeLineNumber(
                    controller: text,
                    notifier: notifier,
                    textStyle: mono(size, line: size * 1.5, color: Ink.dim),
                    focusedTextStyle: mono(size, line: size * 1.5, color: PdColors.text),
                  ),
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}

/// The ground of the caret's line, from the number to the right edge. The
/// numbers are painted before the text, so it is under both.
class _CaretLine extends CustomPainter {
  _CaretLine(this.lines, this.color) : super(repaint: lines);

  final CodeIndicatorValueNotifier lines;
  final Color color;

  @override
  void paint(Canvas canvas, Size size) {
    final v = lines.value;
    for (final p in v?.paragraphs ?? const <CodeLineRenderParagraph>[]) {
      if (p.index != v!.focusedIndex) continue;
      canvas.drawRect(Rect.fromLTRB(0, p.top, 10000, p.bottom), Paint()..color = color);
    }
  }

  @override
  bool shouldRepaint(_CaretLine old) => old.lines != lines || old.color != color;
}

/// The keys of the package, less the ones the app's own commands have.
class _Keys extends DefaultCodeShortcutsActivatorsBuilder {
  const _Keys();

  @override
  List<ShortcutActivator>? build(CodeShortcutType type) => switch (type) {
    CodeShortcutType.find ||
    CodeShortcutType.findToggleMatchCase ||
    CodeShortcutType.findToggleRegex ||
    CodeShortcutType.replace ||
    CodeShortcutType.save => null,
    _ => super.build(type),
  };
}
