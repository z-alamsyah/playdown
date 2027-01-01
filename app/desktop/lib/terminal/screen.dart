// A terminal screen with what belongs to it: find, links, copy and paste, its
// menu and the text size. Used for the shells and for an agent shown as a
// terminal.

import 'package:flutter/gestures.dart' show kPrimaryButton;
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';
import 'package:playdown_mobile/app/theme/tokens.dart' show PdFonts;
import 'package:xterm/xterm.dart';

import '../commands/shortcuts.dart';
import '../data/caps.dart';
import '../files/find_bar.dart' show FindField, hitWords;
import '../files/tree_actions.dart' show copyText;
import '../kit/kit.dart';
import '../files/link_menu.dart';
import '../state/links.dart';
import '../state/files.dart';
import '../state/settings.dart';
import '../state/window.dart';
import 'links.dart';
import 'theme.dart';

class TermScreen extends StatefulWidget {
  const TermScreen({
    super.key,
    required this.terminal,
    required this.focusNode,
    required this.finding,
    this.menu = const [],
    this.onClear,
    this.readOnly = false,
  });

  final Terminal terminal;
  final FocusNode focusNode;

  /// Whether the find box is open.
  final ValueNotifier<bool> finding;

  /// More rows of the right-click menu.
  final List<MenuEntry> menu;
  final VoidCallback? onClear;
  final bool readOnly;

  @override
  State<TermScreen> createState() => _TermScreenState();
}

class _TermScreenState extends State<TermScreen> {
  static const _pad = EdgeInsets.fromLTRB(14, 8, 14, 8);

  final _control = TerminalController(), _scroll = ScrollController();
  final _view = GlobalKey<TerminalViewState>();
  final _query = TextEditingController(), _findFocus = FocusNode();
  final _marks = <TerminalHighlight>[];
  List<(int row, int start, int end)> _hits = const [];
  int _at = 0;
  TermLink? _link;
  Offset _mouse = Offset.zero;
  Offset? _down;

  @override
  void initState() {
    super.initState();
    widget.finding.addListener(_findChanged);
    if (widget.finding.value) WidgetsBinding.instance.addPostFrameCallback((_) => _findChanged());
  }

  @override
  void didUpdateWidget(TermScreen old) {
    super.didUpdateWidget(old);
    if (old.finding == widget.finding) return;
    old.finding.removeListener(_findChanged);
    widget.finding.addListener(_findChanged);
  }

  @override
  void dispose() {
    widget.finding.removeListener(_findChanged);
    _unmark();
    _control.dispose();
    _scroll.dispose();
    _query.dispose();
    _findFocus.dispose();
    super.dispose();
  }

  // ---- find ----

  void _findChanged() {
    if (!mounted) return;
    if (widget.finding.value) {
      _query.selection = TextSelection(baseOffset: 0, extentOffset: _query.text.length);
      _findFocus.requestFocus();
      _look();
    } else {
      _unmark();
      setState(() {});
      widget.focusNode.requestFocus();
    }
  }

  void _unmark() {
    for (final m in _marks) {
      m.dispose();
    }
    _marks.clear();
  }

  void _look() {
    final words = _query.text.toLowerCase(), t = widget.terminal;
    _hits = [
      if (words.isNotEmpty)
        for (var y = 0; y < t.buffer.lines.length; y++)
          for (final m in words.allMatches(rowText(t, y).toLowerCase())) (y, m.start, m.end),
    ];
    // The newest one, at the bottom, first.
    _show(_hits.length - 1);
  }

  void _show(int at) {
    _unmark();
    final buffer = widget.terminal.buffer;
    for (final (i, (y, a, b)) in _hits.indexed) {
      _marks.add(
        _control.highlight(
          p1: buffer.createAnchor(a, y),
          p2: buffer.createAnchor(b, y),
          color: i == at ? Ink.warn.withValues(alpha: .5) : PdColors.findMatchBg,
        ),
      );
    }
    setState(() => _at = at);
    if (at < 0 || !_scroll.hasClients) return;
    final height = _view.currentState?.renderTerminal.lineHeight ?? 17, p = _scroll.position;
    final y = _hits[at].$1 * height;
    if (y < p.pixels || y > p.pixels + p.viewportDimension - 2 * height) {
      _scroll.jumpTo((y - p.viewportDimension / 2).clamp(p.minScrollExtent, p.maxScrollExtent));
    }
  }

  void _step(int by) {
    // A click on the arrows leaves the caret in the field.
    _findFocus.requestFocus();
    if (_hits.isNotEmpty) _show((_at + by) % _hits.length);
  }

  // ---- links ----

  String? _find(String path) {
    final p = context.window.state.place, files = context.read<FilesCubit>();
    if (p == null) return null;
    final at = files.within(p, path);
    return files.of(p).exists(at) ? at : null;
  }

  void _hover(Offset at) {
    final r = _view.currentState?.renderTerminal;
    if (r == null) return;
    final to = linkAt(widget.terminal, r.getCellOffset(r.globalToLocal(at)), _find);
    final here = (context.findRenderObject()! as RenderBox).globalToLocal(at);
    if (to != _link) {
      setState(() {
        _link = to;
        _mouse = here;
      });
    }
  }

  void _open(TermLink l) => l.url != null
      ? openInBrowser(context.deps, context.window, l.url!)
      : context.read<Caps>().has(Cap.files, context.window.state.place?.node)
      ? context.window.openFile(l.path!, line: l.line)
      : openInItsApp(context.deps, context.window, context.window.state.place!, l.path!);

  // ---- copy, paste, menu ----

  String get _picked {
    final s = _control.selection;
    return s == null ? '' : widget.terminal.buffer.getText(s);
  }

  Future<void> _paste() async {
    final text = (await Clipboard.getData(Clipboard.kTextPlain))?.text;
    if (text != null) widget.terminal.paste(text);
    _control.clearSelection();
  }

  void _selectAll() {
    final b = widget.terminal.buffer;
    _control.setSelection(b.createAnchor(0, 0), b.createAnchor(widget.terminal.viewWidth, b.lines.length - 1));
  }

  void _menu(TapDownDetails d, CellOffset at) {
    widget.focusNode.requestFocus();
    final link = linkAt(widget.terminal, at, _find), picked = _picked, settings = context.read<SettingsCubit>();
    final size = settings.get(Settings.terminalSize);
    showMenuAt(context, d.globalPosition, [
      if (link != null) ...[
        ...link.url != null
            ? webMenu(context.deps, context.window, link.url!)
            : fileMenu(
                context.deps,
                context.window,
                context.window.state.place!,
                link.path!,
                onOpen: () => _open(link),
              ),
        const MenuLine(),
      ],
      MenuItem('Copy', keys: '⌘C', onTap: picked.isEmpty ? null : () => copyText(context.window, picked)),
      MenuItem('Paste', keys: '⌘V', onTap: widget.readOnly ? null : _paste),
      MenuItem('Select all', keys: '⌘A', onTap: _selectAll),
      const MenuLine(),
      MenuItem('Find', keys: '⌘F', onTap: () => widget.finding.value = true),
      if (widget.onClear != null) MenuItem('Clear', onTap: widget.onClear),
      MenuItem(
        'Text size',
        note: '${size.round()}',
        children: [
          MenuItem('Larger', onTap: size >= 20 ? null : () => settings.set(Settings.terminalSize, size + 1)),
          MenuItem('Smaller', onTap: size <= 9 ? null : () => settings.set(Settings.terminalSize, size - 1)),
          MenuItem('Actual size', onTap: () => settings.set(Settings.terminalSize, Settings.terminalSize.initial)),
        ],
      ),
      if (widget.menu.isNotEmpty) ...[const MenuLine(), ...widget.menu],
    ]);
  }

  KeyEventResult _key(FocusNode _, KeyEvent e) {
    final keys = HardwareKeyboard.instance;
    // Before the app's own ⌘F, which means the file or the chat in front.
    final plain = keys.isMetaPressed && !keys.isShiftPressed && !keys.isAltPressed;
    if (e is KeyDownEvent && plain && e.logicalKey == LogicalKeyboardKey.keyF) {
      widget.finding.value = true;
      if (_findFocus.canRequestFocus) _findFocus.requestFocus();
      return KeyEventResult.handled;
    }
    // The emulator sends nearly every key on, ⌥⌘↓ as an arrow.
    return runCommandOf(context, e) ? KeyEventResult.handled : KeyEventResult.ignored;
  }

  @override
  Widget build(BuildContext context) {
    context.watch<PaletteCubit>();
    final size = context.select((SettingsCubit s) => s.get(Settings.terminalSize));
    final link = _link;
    return Stack(
      fit: StackFit.expand,
      children: [
        Listener(
          // The view's own onTapUp is never called.
          onPointerDown: (e) => _down = e.buttons == kPrimaryButton ? e.position : null,
          onPointerUp: (e) {
            if (_down == null || (e.position - _down!).distance > 4 || !HardwareKeyboard.instance.isMetaPressed) return;
            final r = _view.currentState!.renderTerminal;
            final l = linkAt(widget.terminal, r.getCellOffset(r.globalToLocal(e.position)), _find);
            if (l != null) _open(l);
          },
          child: MouseRegion(
            onHover: (e) => _hover(e.position),
            onExit: (_) => _link == null ? null : setState(() => _link = null),
            child: TerminalView(
              widget.terminal,
              key: _view,
              controller: _control,
              scrollController: _scroll,
              focusNode: widget.focusNode,
              theme: terminalTheme(context.accent.main),
              padding: _pad,
              readOnly: widget.readOnly,
              mouseCursor: link == null ? SystemMouseCursors.text : SystemMouseCursors.click,
              textStyle: TerminalStyle(fontSize: size, height: 17 / 12, fontFamily: PdFonts.mono),
              onKeyEvent: _key,
              onSecondaryTapDown: _menu,
            ),
          ),
        ),
        if (link != null) ..._linkLine(link),
        if (widget.finding.value) Positioned(top: 6, right: 8, left: 8, child: _findBox()),
      ],
    );
  }

  List<Widget> _linkLine(TermLink l) {
    final r = _view.currentState?.renderTerminal, box = context.findRenderObject() as RenderBox?;
    if (r == null || box == null || !r.attached) return const [];
    final from = box.globalToLocal(r.localToGlobal(r.getOffset(CellOffset(l.start, l.row))));
    final to = box.globalToLocal(r.localToGlobal(r.getOffset(CellOffset(l.end, l.row))));
    final y = from.dy + r.lineHeight;
    return [
      Positioned(
        left: from.dx,
        width: to.dx - from.dx,
        top: y - 2,
        height: 1,
        child: const IgnorePointer(child: ColoredBox(color: Ink.codeNumber)),
      ),
      Positioned(
        left: _mouse.dx.clamp(0, (box.size.width - 130).clamp(0, double.infinity)),
        top: y + 34 > box.size.height ? from.dy - 32 : y + 6,
        child: IgnorePointer(child: TipBox(l.url != null ? 'Open link' : 'Open file', keys: '⌘click')),
      ),
    ];
  }

  Widget _findBox() => Align(
    alignment: Alignment.topRight,
    child: Container(
      padding: const EdgeInsets.all(5),
      constraints: const BoxConstraints(maxWidth: 330),
      decoration: BoxDecoration(
        color: PdColors.high,
        border: Border.all(color: PdColors.outline),
        borderRadius: BorderRadius.circular(8),
        boxShadow: popShadows,
      ),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          Flexible(
            child: SizedBox(
              width: 170,
              child: FindField(
                controller: _query,
                focusNode: _findFocus,
                onChanged: (_) => _look(),
                // Up is where the older lines are.
                onStep: (by) => _step(-by),
                onClose: () => widget.finding.value = false,
              ),
            ),
          ),
          const SizedBox(width: 8),
          Text(hitWords(_at + 1, _hits.length, typed: _query.text.isNotEmpty), style: Tx.rowMuted),
          const SizedBox(width: 4),
          IconBtn(Ic.chevup, 'Previous match', size: 14, onTap: () => _step(-1)),
          IconBtn(Ic.down, 'Next match', size: 14, onTap: () => _step(1)),
          IconBtn(Ic.close, 'Close find', size: 14, onTap: () => widget.finding.value = false),
        ],
      ),
    ),
  );
}
