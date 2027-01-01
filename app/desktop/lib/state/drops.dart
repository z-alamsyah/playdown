// Files dropped on a window from Finder. Whoever takes them says so here; the
// last one that is under the mouse gets them.

import 'package:flutter/widgets.dart';

/// Takes [paths] dropped at [at], in the window's own coordinates; false when
/// that is not over it.
typedef DropTaker = bool Function(String windowId, Offset at, List<String> paths);

abstract final class FinderDrops {
  static final _takers = <DropTaker>[];

  static void add(DropTaker t) => _takers.add(t);
  static void remove(DropTaker t) => _takers.remove(t);

  static bool dropped(String windowId, Offset at, List<String> paths) =>
      _takers.reversed.any((t) => t(windowId, at, paths));
}
