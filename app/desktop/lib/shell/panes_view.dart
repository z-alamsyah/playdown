// Draws the pane tree: splits with lines one can drag, and in every pane a
// strip of tabs over the area widget of the tab in front.

import 'dart:math';

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../chat/chat.dart';
import '../data/models.dart';
import '../dialogs/dialogs.dart';
import '../files/files.dart';
import '../kit/kit.dart';
import '../sessions/sessions.dart';
import '../state/commands.dart';
import '../state/files.dart';
import '../state/panes.dart';
import '../state/terminals.dart';
import '../state/window.dart';
import '../state/work.dart';
import '../terminal/terminal.dart';
import 'tab_drag.dart';

class PanesView extends StatelessWidget {
  const PanesView({super.key});

  @override
  Widget build(BuildContext context) {
    if (context.win((w) => w.panes.isEmpty)) return const NoTabs();
    return _node(context, context.win((w) => w.panes.root));
  }

  Widget _node(BuildContext context, PaneNode n) => switch (n) {
    PaneLeaf() => PaneView(leaf: n, key: ValueKey(n.id)),
    PaneSplit() => _SplitView(split: n, childOf: (c) => _node(context, c), key: ValueKey(n.id)),
  };
}

class _SplitView extends StatelessWidget {
  const _SplitView({super.key, required this.split, required this.childOf});

  final PaneSplit split;
  final Widget Function(PaneNode n) childOf;

  @override
  Widget build(BuildContext context) => LayoutBuilder(
    builder: (context, box) {
      final across = split.axis == Axis.horizontal;
      final all = across ? box.maxWidth : box.maxHeight;
      final edges = <double>[0];
      for (final w in split.weights) {
        edges.add((edges.last + w * all).roundToDouble());
      }
      edges.last = all;
      return Stack(
        children: [
          for (final (i, c) in split.children.indexed)
            Positioned(
              key: ValueKey('pane ${c.id}'),
              // The line takes the first pixel of every pane but the first.
              left: across ? edges[i] + (i > 0 ? 1 : 0) : 0,
              top: across ? 0 : edges[i] + (i > 0 ? 1 : 0),
              width: across ? max(0, edges[i + 1] - edges[i] - (i > 0 ? 1 : 0)) : box.maxWidth,
              height: across ? box.maxHeight : max(0, edges[i + 1] - edges[i] - (i > 0 ? 1 : 0)),
              child: childOf(c),
            ),
          for (var i = 1; i < split.children.length; i++)
            Positioned(
              left: across ? edges[i] - 4 : 0,
              top: across ? 0 : edges[i] - 4,
              width: across ? null : box.maxWidth,
              height: across ? box.maxHeight : null,
              child: DragLine(
                axis: split.axis,
                name: 'Resize panes',
                onDrag: (d) => context.window.panes(
                  (p) => p.resize(
                    split.id,
                    i - 1,
                    d / all,
                    min: ((across ? Sz.paneMin : 120) / all).clamp(.02, 1 / split.children.length),
                  ),
                ),
              ),
            ),
        ],
      );
    },
  );
}

class PaneView extends StatelessWidget {
  const PaneView({super.key, required this.leaf});

  final PaneLeaf leaf;

  @override
  Widget build(BuildContext context) => Listener(
    onPointerDown: (_) => context.window.panes((p) => p.focus(leaf.id)),
    child: ColoredBox(
      color: PdColors.bg,
      child: Column(
        children: [
          _Strip(leaf: leaf),
          Expanded(
            child: PaneDropZone(
              pane: leaf.id,
              child: switch (leaf.active) {
                ChatTab(:final session) => ChatPane(key: ValueKey(session), session: session, pane: leaf.id),
                FileTab(:final path) => FilePane(key: ValueKey(path), path: path, pane: leaf.id),
                TerminalTab(:final id) => TerminalPane(key: ValueKey(id), id: id, pane: leaf.id),
                null => const SizedBox.expand(),
              },
            ),
          ),
        ],
      ),
    ),
  );
}

/// The words and the mark of a tab, wherever it is shown.
({String text, Widget icon, bool unsaved}) tabLook(BuildContext context, PaneTab tab) {
  switch (tab) {
    case ChatTab(:final session):
      final s = context.select((SessionsCubit c) => c.find(session));
      return (text: s?.name ?? '', icon: StateGlyph(s?.state ?? SessionState.off), unsaved: false);
    case FileTab(:final path):
      final place = context.win((w) => w.place);
      final unsaved = context.select((FilesCubit f) => f.of(place).isUnsaved(path));
      return (text: path.substring(path.lastIndexOf('/') + 1), icon: FileIcon(path), unsaved: unsaved);
    case TerminalTab(:final id):
      final t = context.select((TerminalsCubit c) => c.find(id));
      return (
        text: t?.name ?? '',
        icon: t == null ? const StateGlyph(SessionState.idle) : TermGlyph(t),
        unsaved: false,
      );
  }
}

class _Strip extends StatelessWidget {
  const _Strip({required this.leaf});

  final PaneLeaf leaf;

  @override
  Widget build(BuildContext context) {
    final window = context.window, id = leaf.id;
    void drop(TabDrag d, int i) => window.dropOnPane(d.tab, d.pane, id, DropSide.centre, index: i);
    return StripGround(
      child: LayoutBuilder(
        builder: (context, box) => Row(
          children: [
            Expanded(
              child: SingleChildScrollView(
                scrollDirection: Axis.horizontal,
                child: Row(
                  children: [
                    for (final (i, t) in leaf.tabs.indexed)
                      StripTarget(
                        index: i,
                        onDrop: drop,
                        child: KeepInView(
                          when: t == leaf.active,
                          child: _PaneTabChip(tab: t, leaf: leaf),
                        ),
                      ),
                  ],
                ),
              ),
            ),
            StripTarget(
              index: leaf.tabs.length,
              end: true,
              onDrop: drop,
              child: Row(
                children: [
                  Anchor(
                    'agent:$id',
                    child: StripBtn(
                      Ic.plus,
                      'New agent',
                      words: box.maxWidth < 300 ? null : 'Agent',
                      keys: '⌘N',
                      onTap: () {
                        window.panes((p) => p.focus(id));
                        openNewAgent(window);
                      },
                    ),
                  ),
                  // In a narrow pane they are in the tab menu.
                  if (box.maxWidth >= 220) ...[
                    StripBtn(
                      Ic.columns,
                      'Split right',
                      keys: r'⌘\',
                      onTap: () => window.split(DropSide.right, pane: id),
                    ),
                    StripBtn(Ic.splitrows, 'Split down', onTap: () => window.split(DropSide.down, pane: id)),
                  ],
                  Builder(
                    builder: (context) => StripBtn(
                      Ic.dots,
                      'Tab menu',
                      onTap: leaf.active == null
                          ? null
                          : () {
                              window.panes((p) => p.focus(id));
                              showMenuUnder(context, _tabMenu(context), end: true);
                            },
                    ),
                  ),
                  const SizedBox(width: 5),
                ],
              ),
            ),
          ],
        ),
      ),
    );
  }
}

/// The commands work on the tab in front of the pane with the focus, so the
/// tab is brought there first.
List<MenuEntry> _tabMenu(BuildContext context) => [
  MenuItem.command(context, 'tab.close', text: 'Close'),
  MenuItem.command(context, 'tab.closeOthers', text: 'Close others'),
  MenuItem.command(context, 'tab.closeAll', text: 'Close all'),
  const MenuLine(),
  MenuItem.command(context, 'pane.splitRight'),
  MenuItem.command(context, 'pane.splitDown'),
  if (context.window.state.tab is ChatTab) ...[
    const MenuLine(),
    MenuItem.command(context, 'session.rename'),
    MenuItem.command(context, 'chat.asTerminal'),
  ],
];

class _PaneTabChip extends StatelessWidget {
  const _PaneTabChip({required this.tab, required this.leaf});

  final PaneTab tab;
  final PaneLeaf leaf;

  @override
  Widget build(BuildContext context) {
    final look = tabLook(context, tab), window = context.window;
    void front() => window.panes((p) => p.activate(leaf.id, tab));
    return TabDraggable(
      drag: TabDrag(tab, pane: leaf.id),
      text: look.text,
      icon: look.icon,
      child: TabChip(
        text: look.text,
        icon: look.icon,
        unsaved: look.unsaved,
        active: tab == leaf.active,
        focused: context.win((w) => w.panes.focused == leaf.id),
        onTap: front,
        onClose: () => closeTabs(CommandContext(context.deps, context.windowId), leaf.id, [tab]),
        onMenu: (at) {
          front();
          showMenuAt(context, at, _tabMenu(context));
        },
      ),
    );
  }
}
