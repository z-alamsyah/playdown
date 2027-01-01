// The centre of a window: panes with tabs, split right and down, as deep as
// one likes. Plain values and pure changes; WindowCubit holds the current one.

import 'package:flutter/foundation.dart';
import 'package:flutter/painting.dart' show Axis;

import '../data/models.dart';

/// What a tab shows.
@immutable
sealed class PaneTab {
  const PaneTab();
}

class ChatTab extends PaneTab {
  const ChatTab(this.session);

  final SessionRef session;

  @override
  bool operator ==(Object other) => other is ChatTab && other.session == session;
  @override
  int get hashCode => session.hashCode;
}

class FileTab extends PaneTab {
  const FileTab(this.path);

  /// From the folder of the window.
  final String path;

  @override
  bool operator ==(Object other) => other is FileTab && other.path == path;
  @override
  int get hashCode => path.hashCode;
}

class TerminalTab extends PaneTab {
  const TerminalTab(this.id);

  final String id;

  @override
  bool operator ==(Object other) => other is TerminalTab && other.id == id;
  @override
  int get hashCode => id.hashCode ^ 1;
}

@immutable
sealed class PaneNode {
  const PaneNode(this.id);

  final int id;
}

class PaneLeaf extends PaneNode {
  const PaneLeaf(super.id, this.tabs, this.active);

  final List<PaneTab> tabs;

  /// Null only while there are no tabs.
  final PaneTab? active;
}

class PaneSplit extends PaneNode {
  const PaneSplit(super.id, this.axis, this.children, this.weights);

  /// Horizontal: side by side.
  final Axis axis;
  final List<PaneNode> children;

  /// One per child, adding up to 1.
  final List<double> weights;
}

/// Where a dragged tab lands in a pane.
enum DropSide { left, right, up, down, centre }

/// The panes and which of them has the focus.
@immutable
class Panes {
  const Panes(this.root, this.focused);

  /// One pane with [tabs].
  Panes.of(List<PaneTab> tabs) : root = PaneLeaf(1, tabs, tabs.firstOrNull), focused = 1;

  /// Panes side by side, the first one focused.
  factory Panes.beside(List<List<PaneTab>> groups) {
    if (groups.length == 1) return Panes.of(groups.first);
    return Panes(
      PaneSplit(0, Axis.horizontal, [
        for (final (i, g) in groups.indexed) PaneLeaf(i + 1, g, g.firstOrNull),
      ], List.filled(groups.length, 1 / groups.length)),
      1,
    );
  }

  final PaneNode root;
  final int focused;

  List<PaneLeaf> get leaves => _leavesOf(root).toList();

  static Iterable<PaneLeaf> _leavesOf(PaneNode n) => switch (n) {
    PaneLeaf() => [n],
    PaneSplit() => n.children.expand(_leavesOf),
  };

  PaneLeaf get focusedLeaf => leaves.firstWhere((l) => l.id == focused, orElse: () => leaves.first);
  PaneLeaf? leaf(int id) => leaves.where((l) => l.id == id).firstOrNull;
  PaneLeaf? leafWith(PaneTab tab) {
    final f = focusedLeaf;
    return f.tabs.contains(tab) ? f : leaves.where((l) => l.tabs.contains(tab)).firstOrNull;
  }

  bool get isEmpty => leaves.every((l) => l.tabs.isEmpty);
  Iterable<PaneTab> get allTabs => leaves.expand((l) => l.tabs);

  Panes _put(int id, PaneNode? Function(PaneNode n) how, {int? focus}) {
    PaneNode? walk(PaneNode n) {
      if (n.id == id) return how(n);
      if (n is! PaneSplit) return n;
      final kids = <PaneNode>[], weights = <double>[];
      for (final (i, c) in n.children.indexed) {
        final k = walk(c);
        if (k == null) continue;
        // A split in the same direction becomes part of this one.
        if (k is PaneSplit && k.axis == n.axis && !identical(k, c)) {
          kids.addAll(k.children);
          weights.addAll([for (final w in k.weights) w * n.weights[i]]);
        } else {
          kids.add(k);
          weights.add(n.weights[i]);
        }
      }
      if (kids.isEmpty) return null;
      if (kids.length == 1) return kids.first;
      final sum = weights.fold(0.0, (a, b) => a + b);
      return PaneSplit(n.id, n.axis, kids, [for (final w in weights) w / sum]);
    }

    final next = Panes(walk(root) ?? const PaneLeaf(1, [], null), focus ?? focused);
    return next.leaf(next.focused) != null ? next : Panes(next.root, next.leaves.first.id);
  }

  Panes _leaf(int id, PaneLeaf Function(PaneLeaf l) how, {int? focus}) =>
      _put(id, (n) => how(n as PaneLeaf), focus: focus);

  Panes focus(int id) => leaf(id) == null || id == focused ? this : Panes(root, id);

  Panes activate(int id, PaneTab tab) => _leaf(id, (l) => PaneLeaf(id, l.tabs, tab), focus: id);

  /// Shows [tab]: where it is open already, or as a new tab in pane [into]
  /// (else the focused one).
  Panes open(PaneTab tab, {int? into}) {
    final there = into == null ? leafWith(tab) : leaf(into);
    if (there != null && there.tabs.contains(tab)) return activate(there.id, tab);
    final to = (into == null ? null : leaf(into)) ?? focusedLeaf;
    return insert(to.id, tab, to.active == null ? 0 : to.tabs.indexOf(to.active!) + 1);
  }

  Panes insert(int id, PaneTab tab, int index) => _leaf(id, (l) {
    final tabs = [...l.tabs]..remove(tab);
    tabs.insert(index.clamp(0, tabs.length), tab);
    return PaneLeaf(id, tabs, tab);
  }, focus: id);

  /// The pane goes with its last tab, except the last pane.
  Panes close(int id, PaneTab tab) {
    final l = leaf(id);
    if (l == null || !l.tabs.contains(tab)) return this;
    final i = l.tabs.indexOf(tab), rest = [...l.tabs]..removeAt(i);
    if (rest.isEmpty && leaves.length > 1) return _put(id, (_) => null);
    final active = l.active == tab ? (rest.isEmpty ? null : rest[i.clamp(0, rest.length - 1)]) : l.active;
    return _leaf(id, (_) => PaneLeaf(id, rest, active));
  }

  /// Changes or drops tabs everywhere (a file was renamed, a session ended).
  Panes map(PaneTab? Function(PaneTab tab) how) {
    var p = this;
    for (final l in leaves) {
      for (final t in l.tabs) {
        final to = how(t);
        if (to == t) continue;
        if (to == null) {
          p = p.close(l.id, t);
        } else {
          p = p._leaf(
            l.id,
            (l) => PaneLeaf(l.id, [for (final x in l.tabs) x == t ? to : x], l.active == t ? to : l.active),
          );
        }
      }
    }
    return p;
  }

  int get _newId {
    var top = 0;
    void look(PaneNode n) {
      if (n.id > top) top = n.id;
      if (n is PaneSplit) n.children.forEach(look);
    }

    look(root);
    return top + 1;
  }

  /// The pane [id] and those beside it in the same direction, all of one size.
  Panes _even(int id) {
    PaneNode walk(PaneNode n) {
      if (n is! PaneSplit) return n;
      final count = n.children.length, here = n.children.any((c) => c.id == id);
      return PaneSplit(n.id, n.axis, [
        for (final c in n.children) walk(c),
      ], here ? List.filled(count, 1 / count) : n.weights);
    }

    return Panes(walk(root), focused);
  }

  /// A new pane beside pane [id], with [tab] in it. All in that row or column
  /// are of one size then; the dividers can be moved after.
  Panes split(int id, PaneTab tab, DropSide side) {
    if (side == DropSide.centre) return insert(id, tab, 1 << 20);
    final fresh = _newId;
    final axis = side == DropSide.left || side == DropSide.right ? Axis.horizontal : Axis.vertical;
    final before = side == DropSide.left || side == DropSide.up;
    final added = PaneLeaf(fresh, [tab], tab);
    return _put(
      id,
      (n) => PaneSplit(fresh + 1, axis, before ? [added, n] : [n, added], const [.5, .5]),
      focus: fresh,
    )._even(fresh);
  }

  /// A tab dragged from pane [from] to pane [to]: into its middle (at [index])
  /// or to one of its edges.
  Panes moveTab(PaneTab tab, int from, int to, DropSide side, {int? index}) {
    if (from == to && side != DropSide.centre && leaf(from)!.tabs.length == 1) return this;
    if (side == DropSide.centre) {
      if (from == to) {
        final was = leaf(from)!.tabs.indexOf(tab);
        var i = index ?? 1 << 20;
        if (i > was) i -= 1; // the place it leaves
        return insert(to, tab, i);
      }
      return insert(to, tab, index ?? 1 << 20).close(from, tab).focus(to);
    }
    // Split first: with its last tab gone, the pane itself would be gone.
    final p = split(to, tab, side);
    return p.close(from, tab).focus(p.focused);
  }

  /// Moves the divider after child [index] of split [id] by [part] of its size.
  Panes resize(int id, int index, double part, {double min = .08}) => _put(id, (n) {
    final s = n as PaneSplit, w = [...s.weights];
    final d = part.clamp(min - w[index], w[index + 1] - min);
    w[index] += d;
    w[index + 1] -= d;
    return PaneSplit(id, s.axis, s.children, w);
  });
}
