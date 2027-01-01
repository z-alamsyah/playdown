// One open file: the tool row, the find bar, what happened on disk, and the
// text or its preview, with the outline or the notes beside it.

import 'dart:convert';

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../data/models.dart';
import '../kit/kit.dart';
import '../state/links.dart';
import '../state/files.dart';
import '../state/window.dart';
import 'compare.dart';
import 'desk.dart';
import 'editor.dart';
import 'find_bar.dart';
import 'notes.dart';
import 'outline.dart';
import 'preview.dart';
import 'saving.dart';
import 'search_model.dart';
import 'tool_row.dart';
import 'tree_actions.dart' show copyText;
import 'web_view.dart';

/// Files that can be read as a page.
bool hasPreview(String path) => fileType(path) == FileType.md || fileType(path) == FileType.html;

/// One open file of the window's folder, in pane [pane]: tool row and editor.
/// Its switches are in WindowState.fileView(path); it reports the caret with
/// WindowCubit.changeFile.
class FilePane extends StatelessWidget {
  const FilePane({super.key, required this.path, required this.pane});

  final String path;
  final int pane;

  @override
  Widget build(BuildContext context) {
    if (comparisonOf(path) case final c?) return CompareView(c);
    final place = context.win((w) => w.place);
    if (place == null) return const SizedBox.shrink();
    final (none, fact) = context.select((FilesCubit f) {
      final files = f.of(place);
      return (files.text(path) == null, files.facts[path]);
    });
    final name = path.substring(path.lastIndexOf('/') + 1), window = context.window;
    final reveal = Btn('Reveal in Finder', small: true, onTap: () => revealInFinder(context.deps, window, place, path));
    if (fact == FileFact.tooLarge) {
      return NoFileView(
        icon: Ic.warn,
        title: 'Too large to open',
        text: '$name is too large to open.',
        buttons: [
          reveal,
          Btn(
            'Copy path',
            small: true,
            onTap: () => copyText(window, context.read<FilesCubit>().diskPath(place, path), 'Path copied'),
          ),
        ],
      );
    }
    if (fact == FileFact.notText) {
      return NoFileView(
        icon: Ic.doc,
        title: 'Not a text file',
        text: '$name cannot be shown here.',
        buttons: [
          Btn('Open in default app', small: true, onTap: () => openInItsApp(context.deps, window, place, path)),
          reveal,
        ],
      );
    }
    if (fact == FileFact.gone) return NoFileView(icon: Ic.doc, title: 'Not there any more', text: path);
    if (none) return _Reading(key: ValueKey((place, path)), place: place, path: path);
    return _OpenFile(key: ValueKey((place, path)), place: place, path: path);
  }
}

/// A file that is not read yet: it is asked for, and comes within a moment.
class _Reading extends StatefulWidget {
  const _Reading({super.key, required this.place, required this.path});

  final Place place;
  final String path;

  @override
  State<_Reading> createState() => _ReadingState();
}

class _ReadingState extends State<_Reading> {
  bool _asked = false;

  @override
  Widget build(BuildContext context) {
    final f = context.select((FilesCubit f) => f.of(widget.place));
    if (f.known && !f.exists(widget.path) && !isElsewhere(widget.path)) {
      return NoFileView(icon: Ic.doc, title: 'Not in this folder any more', text: widget.path);
    }
    if (f.known && !_asked) {
      _asked = true;
      final files = context.read<FilesCubit>();
      Future.microtask(() => files.load(widget.place, widget.path));
    }
    return const SizedBox.expand();
  }
}

/// In place of a file that cannot be shown: why, and what can be done.
class NoFileView extends StatelessWidget {
  const NoFileView({super.key, required this.icon, required this.title, this.text, this.buttons = const []});

  final String icon, title;
  final String? text;
  final List<Widget> buttons;

  @override
  Widget build(BuildContext context) => ColoredBox(
    color: PdColors.bg,
    child: Center(
      child: SingleChildScrollView(
        padding: const EdgeInsets.all(16),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          spacing: 10,
          children: [
            PdIcon(icon, size: 24, color: Ink.muted),
            Text(title, style: Tx.strong, textAlign: TextAlign.center),
            if (text != null) Text(text!, style: Tx.rowMuted, textAlign: TextAlign.center),
            Wrap(alignment: WrapAlignment.center, spacing: 6, runSpacing: 6, children: buttons),
          ],
        ),
      ),
    ),
  );
}

class _OpenFile extends StatefulWidget {
  const _OpenFile({super.key, required this.place, required this.path});

  final Place place;
  final String path;

  @override
  State<_OpenFile> createState() => _OpenFileState();
}

class _OpenFileState extends State<_OpenFile> {
  late final FilesDesk _desk = FilesDesk.of(context);
  late final EditorDoc _doc = _desk.doc(widget.place, widget.path);
  late final WindowCubit _window = context.window;
  final _focus = FocusNode(debugLabel: 'Editor'), _findFocus = FocusNode();
  final _query = TextEditingController(), _by = TextEditingController();
  FindOptions _options = const FindOptions();

  /// The hit in the preview, from 0.
  int _at = 0;
  Note? _typing;
  int? _showLine;

  /// The caret now, what was last told to the window, and what was last seen
  /// there. The window hears of it a frame later, so an old value there is only
  /// late; a value that is new and was not told from here is a wish.
  late (int, int) _told = _caret, _sent = _caret;
  (int, int)? _seen;

  (int, int) get _caret => (_doc.text.selection.extentIndex + 1, _doc.text.selection.extentOffset + 1);
  FileView get _view => _window.state.fileView(widget.path);

  @override
  void initState() {
    super.initState();
    _doc
      ..text.addListener(_moved)
      ..editor = _focus;
    // The bar was left open: its words are where they were.
    if (_view.find && _doc.hits.value != null) {
      _query.text = _doc.hits.value!.option.pattern;
      _options = _doc.hits.options;
    }
  }

  @override
  void dispose() {
    _doc.text.removeListener(_moved);
    if (_doc.editor == _focus) _doc.editor = null;
    _focus.dispose();
    _findFocus.dispose();
    _query.dispose();
    _by.dispose();
    super.dispose();
  }

  void _moved() {
    final at = _caret;
    if (at == _told) return;
    _told = at;
    // Typing changes the text first; the window hears about it after.
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted) return;
      _sent = _told;
      _window.changeFile(widget.path, (v) => v.copyWith(line: _sent.$1, column: _sent.$2));
    });
    WidgetsBinding.instance.scheduleFrame();
  }

  void _follow(FileView v) {
    final wish = (v.line, v.column);
    if (wish == _seen) return;
    _seen = wish;
    if (wish == _told || wish == _sent) return;
    _told = _sent = wish;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted) return;
      _doc.goTo(wish.$1, wish.$2);
    });
  }

  void _change(FileView Function(FileView v) how) => _window.changeFile(widget.path, how);

  // ---- find ----

  bool _finding = false;

  void _followFind(bool find) {
    if (find == _finding) return;
    _finding = find;
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted) return;
      if (!find) {
        if (_doc.hits.value != null) _doc.hits.close();
        return setState(() {});
      }
      final picked = _doc.text.selectedText;
      if (picked.isNotEmpty && !picked.contains('\n')) _query.text = picked;
      _query.selection = TextSelection(baseOffset: 0, extentOffset: _query.text.length);
      _findFocus.requestFocus();
      _look(_options);
    });
  }

  void _look(FindOptions o) {
    setState(() {
      _options = o;
      _at = 0;
    });
    if (!_view.preview) _doc.hits.look(_query.text, o);
  }

  void _step(int by, int count) =>
      _view.preview ? setState(() => _at = count == 0 ? 0 : (_at + by) % count) : _doc.hits.step(by);

  // ---- notes ----

  void _annotate(int line, String quote) {
    if (quote.trim().isEmpty) return;
    final note = _desk.addNote(widget.place, widget.path, line: line, quote: quote.trim());
    if (!_view.annotate) _change((v) => v.copyWith(annotate: true));
    setState(() => _typing = note);
  }

  /// On what is picked in the text, or the line of the caret.
  void _annotateHere() {
    final picked = _doc.text.selectedText.trim().split('\n').first.trim(), at = _doc.text.selection.startIndex;
    _annotate(at + 1, picked.isEmpty ? _doc.text.codeLines[at].text.trim() : picked);
  }

  List<MenuEntry> _menu() {
    final t = _doc.text, picked = !t.selection.isCollapsed;
    final fixed = context.read<FilesCubit>().of(widget.place).facts[widget.path] == FileFact.readOnly;
    return [
      MenuItem('Cut', keys: '⌘X', onTap: picked && !fixed ? t.cut : null),
      MenuItem('Copy', keys: '⌘C', onTap: picked ? t.copy : null),
      MenuItem('Paste', keys: '⌘V', onTap: fixed ? null : t.paste),
      MenuItem('Select all', keys: '⌘A', onTap: t.selectAll),
      const MenuLine(),
      MenuItem('Add note', onTap: _annotateHere),
    ];
  }

  // ---- drawing ----

  @override
  Widget build(BuildContext context) {
    final v = context.win((w) => w.fileView(widget.path));
    final text = context.select((FilesCubit f) => f.of(widget.place).text(widget.path)) ?? '';
    final fact = context.select((FilesCubit f) => f.of(widget.place).facts[widget.path]);
    final fixed = fact == FileFact.readOnly;
    final type = fileType(widget.path), image = type == FileType.image;
    final preview = v.preview && hasPreview(widget.path), page = preview && type == FileType.html;
    _follow(v);
    _followFind(v.find && !page && !image);
    return ColoredBox(
      color: PdColors.bg,
      child: LayoutBuilder(
        builder: (context, box) {
          final annotate = v.annotate && !image, outline = v.outline && !annotate && !page && !image;
          return Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              FileToolRow(path: widget.path, view: v, width: box.maxWidth, onChange: _change),
              if (v.find && !page && !image) _findBar(text, preview, box.maxWidth < 640, fixed: fixed),
              _DiskStrip(place: widget.place, path: widget.path),
              if (fixed) const _ReadOnlyStrip(),
              Expanded(
                child: Row(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    Expanded(
                      child: _body(text, v, fact, preview: preview, page: page, image: image),
                    ),
                    if (annotate)
                      NotesPanel(
                        path: widget.path,
                        typing: _typing,
                        onType: (n) => setState(() => _typing = n),
                        onPick: (n) => preview ? setState(() => _showLine = n.line) : _doc.goTo(n.line),
                        hint: preview
                            ? 'Click a block in the preview to add a note. Select text first to quote it.'
                            : 'Select text, then right-click and pick Add note.',
                      ),
                    if (outline)
                      OutlineColumn(
                        path: widget.path,
                        text: text,
                        line: v.line,
                        onPick: (o) {
                          if (preview) setState(() => _showLine = o.line);
                          _doc.goTo(o.line);
                          if (!preview) _focus.requestFocus();
                        },
                      ),
                  ],
                ),
              ),
            ],
          );
        },
      ),
    );
  }

  Widget _findBar(String text, bool preview, bool narrow, {required bool fixed}) => ListenableBuilder(
    listenable: _doc.hits,
    builder: (context, _) {
      final p = _options.pattern(_query.text), typed = _query.text.isNotEmpty;
      final count = preview ? MarkdownPreview.count(text, p) : _doc.hits.count;
      final at = preview ? _at + 1 : _doc.hits.at;
      return FindBar(
        query: _query,
        replacement: _by,
        focusNode: _findFocus,
        options: _options,
        narrow: narrow,
        words: hitWords(at, count, typed: typed, bad: typed && p == null),
        onLook: _look,
        onStep: (by) => _step(by, count),
        onReplace: preview || fixed ? null : () => _doc.hits.replaceOne(_by.text),
        onReplaceAll: preview || fixed
            ? null
            : () {
                final n = _doc.hits.replaceEvery(_by.text);
                _window.toast(n == 0 ? 'Nothing to replace' : 'Replaced $n ${n == 1 ? 'match' : 'matches'}');
              },
        onClose: () => _change((v) => v.copyWith(find: false)),
      );
    },
  );

  Widget _body(
    String text,
    FileView v,
    FileFact? fact, {
    required bool preview,
    required bool page,
    required bool image,
  }) {
    if (image) return ImageView(text, path: widget.path);
    if (page && fact == FileFact.noPreview) {
      return NoFileView(
        icon: Ic.warn,
        title: 'No preview',
        text: 'This file is too large to preview.',
        buttons: [
          Btn(
            'Open in browser',
            small: true,
            onTap: () => openInItsApp(context.deps, _window, widget.place, widget.path),
          ),
          Btn('Edit source', small: true, onTap: () => _change((v) => v.copyWith(preview: false))),
        ],
      );
    }
    if (page) {
      return HtmlPreview(text, place: widget.place, path: widget.path, onAnnotate: v.annotate ? _annotate : null);
    }
    if (preview) {
      return MarkdownPreview(
        place: widget.place,
        path: widget.path,
        annotate: v.annotate,
        onAnnotate: _annotate,
        pattern: v.find ? _options.pattern(_query.text) : null,
        current: _at,
        line: _showLine,
      );
    }
    return Semantics(
      label: widget.path,
      textField: true,
      explicitChildNodes: true,
      child: TextEditor(doc: _doc, focusNode: _focus, menu: _menu, readOnly: fact == FileFact.readOnly),
    );
  }
}

class _ReadOnlyStrip extends StatelessWidget {
  const _ReadOnlyStrip();

  @override
  Widget build(BuildContext context) => Container(
    height: 30,
    padding: const EdgeInsets.symmetric(horizontal: 14),
    decoration: BoxDecoration(
      color: PdColors.low,
      border: Border(bottom: BorderSide(color: Ink.line)),
    ),
    child: Row(
      spacing: 8,
      children: [
        PdIcon(Ic.lock, size: 13, color: Ink.muted),
        Text('Read only', style: Tx.row),
      ],
    ),
  );
}

/// The file changed outside while there are edits here.
class _DiskStrip extends StatelessWidget {
  const _DiskStrip({required this.place, required this.path});

  final Place place;
  final String path;

  @override
  Widget build(BuildContext context) {
    final desk = FilesDesk.of(context), window = context.window;
    return ListenableBuilder(
      listenable: desk,
      builder: (context, _) {
        final news = desk.news(place, path);
        if (news == null) return const SizedBox.shrink();
        final gone = news == DiskNews.deleted;
        return Semantics(
          liveRegion: true,
          child: Container(
            constraints: const BoxConstraints(minHeight: Sz.findBar),
            padding: const EdgeInsets.fromLTRB(14, 6, 12, 6),
            decoration: BoxDecoration(
              color: PdColors.warnC,
              border: Border(bottom: BorderSide(color: Ink.line)),
            ),
            child: Row(
              spacing: 8,
              children: [
                PdIcon(Ic.warn, size: 14, color: PdColors.text),
                Expanded(
                  child: Text(gone ? 'Deleted on disk.' : 'Changed on disk. Your edits are not saved.', style: Tx.row),
                ),
                if (gone) ...[
                  Btn(
                    'Close tab',
                    small: true,
                    onTap: () {
                      desk
                        ..settled(place, path)
                        ..files.delete(place, path);
                    },
                  ),
                  Btn(
                    'Save again',
                    small: true,
                    kind: BtnKind.primary,
                    onTap: () {
                      desk.settled(place, path);
                      saveFile(context.read<FilesCubit>(), window, place, path);
                    },
                  ),
                ] else ...[
                  Btn('Compare', small: true, onTap: () => openComparison(window, Comparison.disk(path))),
                  Btn('Reload', small: true, onTap: () => desk.reload(place, path)),
                  Btn('Keep mine', small: true, kind: BtnKind.primary, onTap: () => desk.settled(place, path)),
                ],
              ],
            ),
          ),
        );
      },
    );
  }
}

/// A picture on squares that show where it is transparent. The sample keeps
/// it as a data: address.
class ImageView extends StatelessWidget {
  const ImageView(this.source, {super.key, required this.path});

  final String source, path;

  @override
  Widget build(BuildContext context) {
    final bytes = source.startsWith('data:') ? base64Decode(source.substring(source.indexOf(',') + 1)) : null;
    if (bytes == null) {
      return NoFileView(
        icon: Ic.doc,
        title: 'No preview',
        buttons: [
          Btn(
            'Open in default app',
            small: true,
            onTap: () => openInItsApp(context.deps, context.window, context.window.state.place!, path),
          ),
        ],
      );
    }
    return CustomPaint(
      painter: _Squares(Ink.theme),
      child: Padding(
        padding: const EdgeInsets.all(28),
        child: Image.memory(
          bytes,
          fit: BoxFit.scaleDown,
          gaplessPlayback: true,
          semanticLabel: path.substring(path.lastIndexOf('/') + 1),
        ),
      ),
    );
  }
}

class _Squares extends CustomPainter {
  const _Squares(this.theme);

  final Object theme;

  @override
  void paint(Canvas canvas, Size size) {
    canvas
      ..clipRect(Offset.zero & size)
      ..drawRect(Offset.zero & size, Paint()..color = PdColors.elev);
    final dark = Paint()..color = PdColors.high;
    for (var y = 0; y * 8 < size.height; y++) {
      for (var x = y.isEven ? 0 : 1; x * 8 < size.width; x += 2) {
        canvas.drawRect(Rect.fromLTWH(x * 8.0, y * 8.0, 8, 8), dark);
      }
    }
  }

  @override
  bool shouldRepaint(_Squares old) => old.theme != theme;
}
