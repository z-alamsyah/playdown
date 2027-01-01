// Markdown as it reads, drawn by the phone's Markdown. With notes switched on
// a click on a part puts a note on it.

import 'package:flutter/gestures.dart' show kPrimaryButton;
import 'package:flutter/widgets.dart';
import 'package:material_ui/material_ui.dart' show SelectionArea;
import 'package:playdown_mobile/app/di/di.dart';
import 'package:playdown_mobile/ui/chat/chat.dart' show MarkdownView, MdHeadingStyle, MdStyle;

import '../data/models.dart';
import '../kit/kit.dart';
import '../state/links.dart';
import '../state/files.dart';
import '../state/window.dart';
import 'desk.dart';
import 'markdown_parts.dart';
import 'text_marks.dart';
import 'web_view.dart';

/// 13.5/21, h1 20/26, h2 15/21, code 12.
const _style = MdStyle(
  fontSize: 13.5,
  lineHeight: 21 / 13.5,
  paragraphBottom: 0,
  listBottom: 0,
  inlineCodeFontSize: 12,
  codeBlockFontSize: 12,
  codeBlockRadius: 6,
  tableFontSize: 12.5,
  headings: [MdHeadingStyle(fontSize: 20), MdHeadingStyle(fontSize: 15), MdHeadingStyle(fontSize: 13.5)],
);

class MarkdownPreview extends StatefulWidget {
  const MarkdownPreview({
    super.key,
    required this.place,
    required this.path,
    required this.annotate,
    required this.onAnnotate,
    this.pattern,
    this.current = 0,
    this.line,
  });

  final Place place;
  final String path;
  final bool annotate;
  final void Function(int line, String quote) onAnnotate;

  /// What the finder looks for, and the hit it is at, from 0.
  final RegExp? pattern;
  final int current;

  /// Scrolled to when it changes, from 1.
  final int? line;

  /// Counted in the words, not in the source.
  static int count(String source, RegExp? p) => p == null
      ? 0
      : markdownParts(source).fold(0, (n, x) => n + p.allMatches(x.plain).where((m) => m.end > m.start).length);

  @override
  State<MarkdownPreview> createState() => _MarkdownPreviewState();
}

class _MarkdownPreviewState extends State<MarkdownPreview> {
  final _keys = <int, GlobalKey>{};
  String _selected = '', _quote = '';

  @override
  void didUpdateWidget(MarkdownPreview old) {
    super.didUpdateWidget(old);
    if (widget.line != null && widget.line != old.line) _show(widget.line!);
    if (widget.pattern != null && (widget.current != old.current || widget.pattern != old.pattern)) _showHit();
  }

  List<MdPart> get _parts => markdownParts(context.read<FilesCubit>().of(widget.place).text(widget.path) ?? '');

  void _show(int line) {
    final part = _parts.lastWhere((p) => p.line <= line, orElse: () => _parts.first);
    WidgetsBinding.instance.addPostFrameCallback((_) {
      final c = _keys[part.line]?.currentContext;
      if (c != null && c.mounted) {
        Scrollable.ensureVisible(c, alignment: .3, duration: const Duration(milliseconds: 160));
      }
    });
  }

  void _showHit() {
    var n = widget.current;
    for (final p in _parts) {
      n -= widget.pattern!.allMatches(p.plain).length;
      if (n < 0) return _show(p.line);
    }
  }

  @override
  Widget build(BuildContext context) {
    context.watch<PaletteCubit>();
    final source = context.select((FilesCubit f) => f.of(widget.place).text(widget.path)) ?? '';
    final parts = markdownParts(source), desk = FilesDesk.of(context);
    return ColoredBox(
      color: PdColors.bg,
      child: MarkedWords(
        pattern: widget.pattern,
        current: widget.current,
        child: SelectionArea(
          onSelectionChanged: (c) => _selected = c?.plainText.trim() ?? '',
          child: SelectsZoomed(
            SingleChildScrollView(
              padding: const EdgeInsets.fromLTRB(28, 14, 28, 28),
              child: ListenableBuilder(
                listenable: desk,
                builder: (context, _) {
                  final notes = desk.notes(widget.place, widget.path);
                  return Column(
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    children: [
                      for (final (i, p) in parts.indexed)
                        Padding(
                          padding: EdgeInsets.only(top: i == 0 ? 0 : _gap(parts[i - 1], p)),
                          child: _part(p, notes),
                        ),
                    ],
                  );
                },
              ),
            ),
          ),
        ),
      ),
    );
  }

  static double _gap(MdPart above, MdPart p) => switch ((above.kind, p.kind)) {
    (_, PartKind.heading) => 14,
    (PartKind.heading, _) => p.source.isEmpty ? 0 : 5,
    (PartKind.item, PartKind.item) => 1,
    _ => 8,
  };

  Widget _part(MdPart p, List<Note> notes) {
    final i = notes.indexWhere((n) => n.line == p.line);
    Widget it = switch (p.kind) {
      PartKind.front => _Front(p.source),
      PartKind.mermaid => MermaidView(p.source),
      PartKind.item => Padding(
        padding: EdgeInsets.only(left: 20.0 * p.depth),
        child: MarkdownView(p.source, style: _style, onTapLink: (url) => _link(url)),
      ),
      _ => MarkdownView(p.source, style: _style, onTapLink: (url) => _link(url)),
    };
    if (i >= 0) it = NotedText(quote: notes[i].quote, number: i + 1, child: it);
    it = KeyedSubtree(key: _keys[p.line] ??= GlobalKey(), child: it);
    if (!widget.annotate) return it;
    return Semantics(
      button: true,
      hint: 'Add a note',
      child: _HoverLine(
        child: Listener(
          // A click also clears the selection, so it is read before.
          onPointerDown: (e) => e.buttons == kPrimaryButton ? _quote = _selected : null,
          child: GestureDetector(
            behavior: HitTestBehavior.opaque,
            onTap: () => widget.onAnnotate(p.line, _quote.isNotEmpty ? _quote.split('\n').first : p.plain),
            child: it,
          ),
        ),
      ),
    );
  }

  /// A file of this folder opens here; a web address in the browser.
  Future<void> _link(String url) async {
    final window = context.window, files = context.read<FilesCubit>();
    if (RegExp(r'^[a-z]+:').hasMatch(url)) {
      openInBrowser(context.deps, window, url);
      return;
    }
    final folder = widget.path.contains('/') ? widget.path.substring(0, widget.path.lastIndexOf('/') + 1) : '';
    final whole = isElsewhere(folder) || url.startsWith('/');
    var clean = Uri(path: whole ? folder : '/$folder').resolve(url.split('#').first).path;
    if (!whole) clean = clean.substring(1);
    try {
      clean = Uri.decodeComponent(clean);
    } catch (_) {
      // A name with a % of its own.
    }
    final to = await files.lookUp(widget.place, clean);
    to == null || to.isFolder ? window.toast('Not found: $clean', bad: true) : window.openFile(to.path);
  }
}

/// The part under the mouse, while notes are on.
class _HoverLine extends StatefulWidget {
  const _HoverLine({required this.child});

  final Widget child;

  @override
  State<_HoverLine> createState() => _HoverLineState();
}

class _HoverLineState extends State<_HoverLine> {
  bool _over = false;

  @override
  Widget build(BuildContext context) => MouseRegion(
    cursor: SystemMouseCursors.click,
    onEnter: (_) => setState(() => _over = true),
    onExit: (_) => setState(() => _over = false),
    child: DecoratedBox(
      decoration: BoxDecoration(color: _over ? Ink.hover : null, borderRadius: BorderRadius.circular(4)),
      child: widget.child,
    ),
  );
}

/// The lines between --- at the top of a file.
class _Front extends StatelessWidget {
  const _Front(this.source);

  final String source;

  @override
  Widget build(BuildContext context) => Container(
    padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 7),
    decoration: BoxDecoration(
      border: Border.all(color: Ink.line),
      borderRadius: BorderRadius.circular(5),
    ),
    child: Column(
      children: [
        for (final l in source.split('\n'))
          if (l.trim().isNotEmpty)
            Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                SizedBox(width: 64, child: Text(l.split(':').first.trim(), style: ui(12, line: 20))),
                Expanded(
                  child: Text(
                    l.contains(':') ? l.substring(l.indexOf(':') + 1).trim() : '',
                    style: ui(12, line: 20, color: Ink.muted),
                  ),
                ),
              ],
            ),
      ],
    ),
  );
}
