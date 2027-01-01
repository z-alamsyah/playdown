// A window as a few plain values, to have it again after a restart: its
// folder, columns, dock, panes and tabs. Popups and switches such as Find are
// not kept.

import 'package:flutter/painting.dart' show Axis;

import '../data/models.dart';
import '../theme/metrics.dart';
import 'panes.dart';
import 'window_state.dart';

typedef Json = Map<String, Object?>;

Json windowJson(WindowState s) => {
  'place': _place(s.place),
  'view': s.view.name,
  'left': s.left,
  'right': s.right,
  'dock': s.dock,
  'dockSide': s.dockSide.name,
  'leftWidth': s.leftWidth,
  'rightWidth': s.rightWidth,
  'dockHeight': s.dockHeight,
  'dockWidth': s.dockWidth,
  'leftTab': s.leftTab.name,
  'benches': [
    for (final MapEntry(key: place, value: b) in s.benches.entries)
      {
        'place': _place(place),
        'focused': b.panes.focused,
        'panes': _node(b.panes.root, (t) => _tab(t, s, place)),
        'dock': b.dock,
        'active': b.dockActive,
        'split': b.dockSplit,
      },
  ],
};

Json? _place(Place? p) => p == null ? null : {'node': p.node, 'path': p.path};

Json _node(PaneNode n, Json Function(PaneTab t) tab) => switch (n) {
  PaneLeaf() => {
    'id': n.id,
    'tabs': [for (final t in n.tabs) tab(t)],
    'active': n.active == null ? 0 : n.tabs.indexOf(n.active!),
  },
  PaneSplit() => {
    'id': n.id,
    'axis': n.axis.name,
    'parts': [for (final c in n.children) _node(c, tab)],
    'weights': n.weights,
  },
};

Json _tab(PaneTab t, WindowState s, Place place) {
  switch (t) {
    case ChatTab(:final session):
      return {'node': session.node, 'chat': session.id, if (s.chatView(session).asTerminal) 'asTerminal': true};
    case TerminalTab(:final id):
      return {'terminal': id};
    case FileTab(:final path):
      final v = s.files[WindowState.fileKey(place, path)] ?? const FileView();
      return {'file': path, 'line': v.line, 'column': v.column, 'preview': v.preview, 'outline': v.outline};
  }
}

/// [json] as a window again. What [has] says is gone is left out; so is a
/// folder that cannot be read.
WindowState windowOfJson(
  Json json, {
  required bool Function(Place p) hasPlace,
  required bool Function(Place p, PaneTab t) has,
}) {
  const first = WindowState();
  final benches = <Place, Bench>{}, files = <String, FileView>{}, chats = <SessionRef, ChatView>{};
  for (final b in json['benches'] as List? ?? const []) {
    try {
      final place = _toPlace((b as Map)['place'])!;
      if (!hasPlace(place)) continue;
      final ids = <int>{};
      final root = _toNode(b['panes'] as Map, ids, (t) {
        final tab = _toTab(t);
        if (tab is FileTab) {
          files[WindowState.fileKey(place, tab.path)] = FileView(
            line: t['line'] as int? ?? 1,
            column: t['column'] as int? ?? 1,
            preview: t['preview'] == true,
            outline: t['outline'] == true,
          );
        } else if (tab is ChatTab && t['asTerminal'] == true) {
          chats[tab.session] = const ChatView(asTerminal: true);
        }
        return tab;
      });
      final panes = Panes(root, b['focused'] as int);
      final dock = (b['dock'] as List).cast<String>().toSet().toList();
      final active = b['active'] as String?, split = (b['split'] as List).cast<String>();
      benches[place] = Bench(
        panes: panes.focus(panes.focusedLeaf.id).map((t) => has(place, t) ? t : null),
        dock: dock,
        dockActive: dock.contains(active) ? active : dock.firstOrNull,
        dockSplit: split.toSet().length == split.length && split.every(dock.contains) && split.contains(active)
            ? split
            : const [],
      ).without((id) => !has(place, TerminalTab(id)));
    } catch (_) {
      // Written by another version, or by hand.
    }
  }
  T pick<T extends Enum>(List<T> all, String key, T or) => all.where((x) => x.name == json[key]).firstOrNull ?? or;
  double size(String key, double or, double low, double high) =>
      json[key] is num ? (json[key]! as num).toDouble().clamp(low, high) : or;
  final place = json['place'] is Map ? _toPlace(json['place']) : null;
  final s = WindowState(
    place: benches.containsKey(place) ? place : null,
    view: pick(MainView.values, 'view', first.view),
    left: json['left'] != false,
    right: json['right'] != false,
    dock: json['dock'] != false,
    dockSide: pick(DockSide.values, 'dockSide', first.dockSide),
    leftWidth: size('leftWidth', first.leftWidth, Sz.leftMin, Sz.leftMax),
    rightWidth: size('rightWidth', first.rightWidth, Sz.rightMin, Sz.rightMax),
    dockHeight: size('dockHeight', first.dockHeight, Sz.dockMin, 4000),
    dockWidth: size('dockWidth', first.dockWidth, Sz.dockMin * 2, 4000),
    leftTab: pick(LeftTab.values, 'leftTab', first.leftTab),
    benches: benches,
    files: files,
    chats: chats,
  );
  return s.copyWith(dock: s.dock && s.bench.dock.isNotEmpty);
}

Place? _toPlace(Object? p) => p is Map ? Place(p['node'] as String, p['path'] as String) : null;

PaneTab _toTab(Map<Object?, Object?> t) => switch (t) {
  {'node': final String node, 'chat': final String id} => ChatTab(SessionRef(node, id)),
  {'file': final String path} => FileTab(path),
  {'terminal': final String id} => TerminalTab(id),
  _ => throw const FormatException('tab'),
};

PaneNode _toNode(Map<Object?, Object?> n, Set<int> ids, PaneTab Function(Map<Object?, Object?> t) tab) {
  final id = n['id'] as int;
  if (!ids.add(id)) throw const FormatException('two panes with one id');
  if (n['tabs'] case final List all) {
    final tabs = [for (final t in all) tab(t as Map)];
    return PaneLeaf(id, tabs, tabs.elementAtOrNull(n['active'] as int) ?? tabs.firstOrNull);
  }
  final parts = [for (final p in n['parts'] as List) _toNode(p as Map, ids, tab)];
  final weights = [for (final w in n['weights'] as List) (w as num).toDouble()];
  if (parts.length < 2 || weights.length != parts.length || weights.any((w) => !(w > 0 && w <= 1))) {
    throw const FormatException('split');
  }
  return PaneSplit(id, n['axis'] == Axis.vertical.name ? Axis.vertical : Axis.horizontal, parts, weights);
}
