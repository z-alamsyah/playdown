// The Search tab of the left column: words in all files of the folder, and
// replacing them.

import 'dart:async';

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../data/models.dart';
import '../kit/kit.dart';
import '../state/files.dart';
import '../state/sources.dart' show Refused;
import '../state/window.dart';
import 'desk.dart';
import 'find_bar.dart';
import 'saving.dart';
import 'search_model.dart';

class SearchTab extends StatefulWidget {
  const SearchTab({super.key, required this.place});

  final Place place;

  @override
  State<SearchTab> createState() => _SearchTabState();
}

final _shown = <_SearchTabState>{};

/// The keyboard goes to the search field of window [windowId], if it is shown.
void typeInSearch(String windowId) =>
    _shown.where((s) => s.context.windowId == windowId).firstOrNull?._focus.requestFocus();

class _SearchTabState extends State<SearchTab> {
  final _query = TextEditingController(), _by = TextEditingController();
  final _focus = FocusNode();
  Timer? _soon;

  FilesDesk get _desk => FilesDesk.of(context);
  SearchState get _s => _desk.search(widget.place);

  @override
  void initState() {
    super.initState();
    _shown.add(this);
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (_query.text != _s.query) _query.text = _s.query;
    if (_by.text != _s.replacement) _by.text = _s.replacement;
  }

  @override
  void didUpdateWidget(SearchTab old) {
    super.didUpdateWidget(old);
    if (old.place == widget.place) return;
    _query.text = _s.query;
    _by.text = _s.replacement;
  }

  @override
  void dispose() {
    _shown.remove(this);
    _soon?.cancel();
    _query.dispose();
    _by.dispose();
    _focus.dispose();
    super.dispose();
  }

  void _change(void Function(SearchState s) how) {
    final s = _s, was = (s.query, s.options);
    how(s);
    if ((s.query, s.options) != was) _ask(s);
    _desk.searchChanged();
  }

  /// The engine looks through the disk, a moment after the last letter.
  void _ask(SearchState s, {bool now = false}) {
    _soon?.cancel();
    s
      ..busy = false
      ..refused = null;
    final desk = _desk, place = widget.place, query = s.query, options = s.options;
    if (!desk.files.onDisk) return;
    if (query.trim().isEmpty || options.pattern(query) == null) {
      s.found = const [];
      return;
    }
    s.busy = true;
    _soon = Timer(now ? Duration.zero : const Duration(milliseconds: 200), () async {
      var found = const <FileHits>[];
      String? refused;
      try {
        final lines = await desk.files.linesWith(place, options.sent(query), regex: options.regex);
        found = hitsOf(lines, desk.files.of(place), query, options);
      } on Refused catch (e) {
        if (options.regex) {
          refused = e.words;
        } else if (mounted) {
          context.window.toast(e.words, bad: true);
        }
      }
      if (s.query != query || s.options != options) return;
      s
        ..busy = false
        ..refused = refused
        ..found = found;
      desk.searchChanged();
    });
  }

  Future<void> _open(String path, SearchHit h) async {
    final desk = _desk, place = widget.place;
    _change((s) => s.opened = (path, h.line, h.start));
    context.window.openFile(path, line: h.line);
    await desk.files.load(place, path);
    final line = desk.files.of(place).text(path)?.split('\n').elementAtOrNull(h.line - 1);
    if (line == null) return;
    // The line of a hit may come without the spaces before it.
    final before = line == h.text ? 0 : line.length - line.trimLeft().length;
    desk.doc(place, path).goTo(h.line, before + h.start + 1);
  }

  /// In all files, or only in one. What was saved before is saved again.
  Future<void> _replace(List<FileHits> found, [String? only]) async {
    final place = widget.place;
    await Future.wait([
      for (final f in found)
        if (only == null || f.path == only) _desk.files.load(place, f.path),
    ]);
    if (!mounted) return;
    final files = _desk.files.of(place);
    final all = replaceInFiles(files, _s.query, _s.options, _s.replacement, only: only);
    final hits = searchFiles(files, _s.query, _s.options);
    final n = hits.where((f) => all.containsKey(f.path)).fold(0, (n, f) => n + f.hits.length);
    if (n == 0) return;
    if (only == null) {
      final yes = await askFirst(
        context.window,
        title: 'Replace $n matches in ${all.length} ${all.length == 1 ? 'file' : 'files'}?',
        text: '“${_s.query}” becomes “${_s.replacement}”.',
        yes: 'Replace all',
      );
      if (!yes || !mounted) return;
    }
    for (final MapEntry(key: path, value: text) in all.entries) {
      final had = files.isUnsaved(path);
      _desk.files.edit(widget.place, path, text);
      if (!had && !await saveFile(_desk.files, context.window, place, path)) return;
      if (!mounted) return;
    }
    if (_s.found != null) _ask(_s, now: true);
    context.window.toast('Replaced $n ${n == 1 ? 'match' : 'matches'}');
  }

  @override
  Widget build(BuildContext context) {
    final files = context.select((FilesCubit c) => c.of(widget.place));
    return ListenableBuilder(
      listenable: _desk,
      builder: (context, _) {
        final s = _s, found = s.found ?? searchFiles(files, s.query, s.options);
        final n = found.fold(0, (n, f) => n + f.hits.length);
        final bad = s.query.isNotEmpty && s.options.pattern(s.query) == null;
        return Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Padding(
              padding: const EdgeInsets.fromLTRB(10, 8, 10, 6),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                spacing: 6,
                children: [
                  Field(
                    controller: _query,
                    focusNode: _focus,
                    hint: 'Search in files',
                    icon: Ic.search,
                    height: 26,
                    autofocus: true,
                    onChanged: (v) => _change((s) => s.query = v),
                    onEscape: () => _change((s) => _query.text = s.query = ''),
                  ),
                  Field(
                    controller: _by,
                    hint: 'Replace',
                    height: 26,
                    onChanged: (v) => _change((s) => s.replacement = v),
                  ),
                  SizedBox(
                    height: 22,
                    child: Row(
                      children: [
                        FindOptionButtons(value: s.options, onChanged: (o) => _change((s) => s.options = o)),
                        const Spacer(),
                        if (n > 0) Btn('Replace all', small: true, onTap: () => _replace(found)),
                      ],
                    ),
                  ),
                ],
              ),
            ),
            if (s.query.isNotEmpty)
              Container(
                padding: const EdgeInsets.fromLTRB(12, 0, 12, 9),
                decoration: n == 0
                    ? null
                    : BoxDecoration(
                        border: Border(bottom: BorderSide(color: Ink.line)),
                      ),
                child: Semantics(
                  liveRegion: true,
                  child: Text(
                    bad
                        ? 'This expression cannot be read.'
                        : s.busy && n == 0
                        ? 'Searching…'
                        : s.refused != null
                        ? s.refused!
                        : n == 0
                        ? 'No results.'
                        : n >= mostHits
                        ? 'Showing the first $mostHits matches. Refine the query.'
                        : '$n ${n == 1 ? 'match' : 'matches'} in ${found.length} ${found.length == 1 ? 'file' : 'files'}',
                    style: n == 0 ? Tx.row : ui(12, color: Ink.muted),
                  ),
                ),
              ),
            Expanded(
              child: ListView(
                padding: const EdgeInsets.only(bottom: 12),
                children: [for (final f in found) ..._file(found, s, f)],
              ),
            ),
          ],
        );
      },
    );
  }

  List<Widget> _file(List<FileHits> found, SearchState s, FileHits f) {
    final cut = f.path.lastIndexOf('/'), open = !s.folded.contains(f.path);
    return [
      Tap(
        onTap: () => _change((s) => open ? s.folded.add(f.path) : s.folded.remove(f.path)),
        radius: 0,
        builder: (context, t) => Container(
          height: 27,
          padding: const EdgeInsets.only(left: 10, right: 12),
          color: t.hovered ? Ink.hover : null,
          child: Row(
            children: [
              PdIcon(open ? Ic.down : Ic.right, size: 13, color: Ink.muted),
              const SizedBox(width: 6),
              FileIcon(f.path, size: 14),
              const SizedBox(width: 6),
              Expanded(
                child: Text.rich(
                  TextSpan(
                    text: f.path.substring(cut + 1),
                    style: ui(12.5, w: FontWeight.w600),
                    children: [if (cut > 0) TextSpan(text: '  ${f.path.substring(0, cut)}', style: Tx.tiny)],
                  ),
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                ),
              ),
              if (t.hovered)
                Tap(
                  onTap: () => _replace(found, f.path),
                  label: 'Replace in ${f.path}',
                  focusable: false,
                  radius: 4,
                  builder: (_, _) => Text('Replace', style: ui(12, color: context.accent.main)),
                ),
              const SizedBox(width: 8),
              Text('${f.hits.length}', style: Tx.tiny),
            ],
          ),
        ),
      ),
      if (open)
        for (final (i, h) in f.hits.indexed)
          // A line with more of them is there once.
          if (i == 0 || f.hits[i - 1].line != h.line)
            Tap(
              onTap: () => _open(f.path, h),
              radius: 0,
              selected: s.opened == (f.path, h.line, h.start),
              builder: (context, t) => Container(
                height: 22,
                padding: const EdgeInsets.only(left: 28, right: 8),
                color: s.opened == (f.path, h.line, h.start) ? context.accent.soft : (t.hovered ? Ink.hover : null),
                child: Row(
                  children: [
                    SizedBox(
                      width: 22,
                      child: Text(
                        '${h.line}',
                        textAlign: TextAlign.right,
                        style: mono(11.5, line: 16, color: Ink.dim),
                      ),
                    ),
                    const SizedBox(width: 8),
                    Expanded(
                      child: _HitText([
                        for (final x in f.hits)
                          if (x.line == h.line) x,
                      ]),
                    ),
                  ],
                ),
              ),
            ),
      Container(height: 1, margin: const EdgeInsets.only(top: 3), color: Ink.line),
    ];
  }
}

/// The line of a hit, from a little before it when it is far to the right.
class _HitText extends StatelessWidget {
  const _HitText(this.hits);

  final List<SearchHit> hits;

  @override
  Widget build(BuildContext context) => LayoutBuilder(
    builder: (context, box) {
      final fits = (box.maxWidth / 7).floor(), hit = hits.first, text = hit.text;
      final first = text.length - text.trimLeft().length;
      var from = 0;
      if (hit.end > fits) from = first;
      if (hit.end - from > fits) from = (hit.start - 6).clamp(0, hit.start);
      final spans = <TextSpan>[if (from > first) const TextSpan(text: '…')];
      var at = from;
      for (final h in hits) {
        spans
          ..add(TextSpan(text: text.substring(at, h.start)))
          ..add(
            TextSpan(
              text: text.substring(h.start, h.end),
              style: const TextStyle(backgroundColor: PdColors.findMatchBg),
            ),
          );
        at = h.end;
      }
      return Text.rich(
        TextSpan(
          children: [
            ...spans,
            TextSpan(text: text.substring(at)),
          ],
        ),
        maxLines: 1,
        softWrap: false,
        overflow: TextOverflow.clip,
        style: mono(11.5, line: 16),
      );
    },
  );
}
