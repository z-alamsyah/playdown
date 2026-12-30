// The dock: tabs of terminals, and the one in front, or several side by side.

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../data/caps.dart';
import '../kit/kit.dart';
import '../shell/tab_drag.dart';
import '../state/panes.dart';
import '../state/terminals.dart';
import '../state/window.dart';
import 'extras.dart';
import 'terminal.dart';

/// The dock: the tabs of WindowState.bench.dock and the terminal in front, or
/// several side by side (dockSplit). The shell gives it its size and
/// draws the line at its edge.
class Dock extends StatelessWidget {
  const Dock({super.key});

  /// The tab whose name is being typed.
  static final renaming = ValueNotifier<String?>(null);

  @override
  Widget build(BuildContext context) {
    final window = context.window;
    final bench = context.win((w) => w.bench), right = context.win((w) => w.dockSide == DockSide.right);
    final terms = context.watch<TerminalsCubit>(), shown = bench.dockShown;
    return ColoredBox(
      color: Ink.terminalBg,
      child: Column(
        children: [
          StripGround(
            child: LayoutBuilder(
              builder: (context, box) => Row(
                children: [
                  Expanded(
                    child: DockTabTarget(
                      index: bench.dock.length,
                      end: true,
                      child: ListenableBuilder(
                        listenable: Listenable.merge([renaming, TermExtras.of(context)]),
                        builder: (context, _) => SingleChildScrollView(
                          scrollDirection: Axis.horizontal,
                          child: Row(
                            children: [
                              for (final (i, id) in bench.dock.indexed)
                                if (terms.find(id) case final t?)
                                  DockTabTarget(
                                    index: i,
                                    child: KeepInView(
                                      when: id == bench.dockActive,
                                      child: renaming.value == id ? _NameField(term: t) : _tab(context, bench, t),
                                    ),
                                  ),
                            ],
                          ),
                        ),
                      ),
                    ),
                  ),
                  StripBtn(
                    Ic.plus,
                    'New terminal',
                    words: box.maxWidth < 380 ? null : 'Terminal',
                    keys: '⌘T',
                    onTap: window.newTerminal,
                  ),
                  StripBtn(Ic.columns, 'Split terminal', onTap: window.splitDock),
                  if (box.maxWidth >= 380) ...[
                    const SizedBox(width: 9),
                    Text(
                      'Dock',
                      style: ui(12, w: FontWeight.w500, color: Ink.muted),
                    ),
                    const SizedBox(width: 7),
                    Seg(
                      small: true,
                      name: 'Dock',
                      items: const [SegItem('Bottom'), SegItem('Right')],
                      index: right ? 1 : 0,
                      onPick: (i) => window.dockAt(DockSide.values[i]),
                    ),
                  ] else
                    StripBtn(
                      right ? Ic.dockb : Ic.sidebar,
                      right ? 'Dock at the bottom' : 'Dock at the right',
                      onTap: () => window.dockAt(right ? DockSide.bottom : DockSide.right),
                    ),
                  const SizedBox(width: 6),
                  IconBtn(Ic.down, 'Hide dock', onTap: window.toggleDock),
                  const SizedBox(width: 6),
                ],
              ),
            ),
          ),
          Expanded(
            child: bench.dockActive == null
                ? Center(child: Text('No terminal sessions', style: Tx.rowMuted))
                : shown.length > 1
                ? Padding(
                    padding: const EdgeInsets.all(6),
                    child: LayoutBuilder(
                      builder: (context, box) {
                        final wide = _inARow(shown.length, box.biggest);
                        return Column(
                          spacing: 6,
                          children: [
                            for (var i = 0; i < shown.length; i += wide)
                              Expanded(
                                child: Row(
                                  crossAxisAlignment: CrossAxisAlignment.stretch,
                                  spacing: 6,
                                  children: [
                                    for (final id in shown.skip(i).take(wide))
                                      Expanded(
                                        child: TerminalPane(key: ValueKey(id), id: id, boxed: true),
                                      ),
                                  ],
                                ),
                              ),
                          ],
                        );
                      },
                    ),
                  )
                : TerminalPane(key: ValueKey(bench.dockActive), id: bench.dockActive!),
          ),
        ],
      ),
    );
  }

  /// How many side by side: all, unless they get too narrow and there is room
  /// for one more row.
  static int _inARow(int n, Size room) {
    var wide = n;
    while (wide > 1 && room.width / wide < 240 && room.height / (n / (wide - 1)).ceil() >= 120) {
      wide--;
    }
    return wide;
  }

  Widget _tab(BuildContext context, Bench bench, Term t) {
    final window = context.window, info = TermExtras.of(context).info(t.id), icon = TermGlyph(t);
    void rename() => renaming.value = t.id;
    return TabDraggable(
      drag: TabDrag(TerminalTab(t.id)),
      text: t.name,
      icon: icon,
      child: TabChip(
        text: t.name,
        icon: icon,
        mark: info.end == TermEnd.failed ? _ExitCode(info.code) : null,
        active: t.id == bench.dockActive,
        ground: Ink.terminalBg,
        onTap: () => window.showTerminal(t.id),
        onDouble: rename,
        onClose: () => closeTerminal(context, t.id),
        onMenu: (at) => showMenuAt(context, at, [
          MenuItem('Rename…', onTap: rename),
          if (info.agent && context.read<Caps>().has(Cap.chat, t.place.node))
            MenuItem('Show as chat', onTap: () => showAsChat(context, t.id)),
          bench.dockSplit.contains(t.id)
              ? MenuItem('Hide from split', onTap: () => window.hideFromSplit(t.id))
              : MenuItem('Show in split', onTap: t.id == bench.dockActive ? null : () => window.splitDock(term: t.id)),
          const MenuLine(),
          MenuItem('Close', danger: true, onTap: () => closeTerminal(context, t.id)),
        ]),
      ),
    );
  }
}

/// x1
class _ExitCode extends StatelessWidget {
  const _ExitCode(this.code);

  final int code;

  @override
  Widget build(BuildContext context) => Semantics(
    label: 'Exit code $code',
    excludeSemantics: true,
    child: Container(
      padding: const EdgeInsets.symmetric(horizontal: 5),
      decoration: BoxDecoration(color: PdColors.dangerC, borderRadius: BorderRadius.circular(4)),
      child: Text('x$code', style: mono(11, line: 16, color: Ink.bad)),
    ),
  );
}

class _NameField extends StatefulWidget {
  const _NameField({required this.term});

  final Term term;

  @override
  State<_NameField> createState() => _NameFieldState();
}

class _NameFieldState extends State<_NameField> {
  late final _text = TextEditingController(text: widget.term.name);
  final _focus = FocusNode();

  @override
  void initState() {
    super.initState();
    _focus.addListener(() => _focus.hasFocus ? null : _done(_text.text));
  }

  @override
  void dispose() {
    _text.dispose();
    _focus.dispose();
    super.dispose();
  }

  void _done(String? name) {
    if (Dock.renaming.value != widget.term.id) return;
    Dock.renaming.value = null;
    if (name != null && name.trim().isNotEmpty) {
      context.read<TerminalsCubit>().rename(widget.term.id, name.trim());
    }
  }

  @override
  Widget build(BuildContext context) => Container(
    height: Sz.tabStrip,
    padding: const EdgeInsets.symmetric(horizontal: 12),
    child: Row(
      spacing: 7,
      children: [
        TermGlyph(widget.term),
        SizedBox(
          width: 120,
          child: CallbackShortcuts(
            bindings: {const SingleActivator(LogicalKeyboardKey.escape): () => _done(null)},
            child: Field(
              controller: _text,
              focusNode: _focus,
              name: 'Terminal name',
              height: 22,
              radius: 4,
              autofocus: true,
              selectAll: true,
              onSubmitted: _done,
            ),
          ),
        ),
      ],
    ),
  );
}
