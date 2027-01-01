// Which lines of two texts differ, for the two sides of the compare view.

import 'dart:math';

import 'package:flutter/foundation.dart';

@immutable
class DiffRow {
  const DiffRow(this.left, this.right);

  /// Line numbers from 0; null: nothing on that side.
  final int? left, right;
}

/// Rows side by side: equal lines together, changed ones paired in order.
List<DiffRow> diffLines(List<String> a, List<String> b) {
  // Longest common lines; the files compared by hand are small.
  final n = a.length, m = b.length;
  final t = List.generate(n + 1, (_) => List.filled(m + 1, 0));
  for (var i = n - 1; i >= 0; i--) {
    for (var j = m - 1; j >= 0; j--) {
      t[i][j] = a[i] == b[j] ? t[i + 1][j + 1] + 1 : max(t[i + 1][j], t[i][j + 1]);
    }
  }
  final out = <DiffRow>[];
  var i = 0, j = 0;
  while (i < n || j < m) {
    if (i < n && j < m && a[i] == b[j]) {
      out.add(DiffRow(i++, j++));
      continue;
    }
    final i0 = i, j0 = j;
    while ((i < n || j < m) && !(i < n && j < m && a[i] == b[j])) {
      if (j >= m || (i < n && t[i + 1][j] >= t[i][j + 1])) {
        i++;
      } else {
        j++;
      }
    }
    for (var k = 0; k < max(i - i0, j - j0); k++) {
      out.add(DiffRow(i0 + k < i ? i0 + k : null, j0 + k < j ? j0 + k : null));
    }
  }
  return out;
}

/// The part of [a] that is not in [b]: what is between their equal start and
/// end. Null when they have too little in common to say.
(int, int)? changedPart(String a, String b) {
  final most = min(a.length, b.length);
  var s = 0, e = 0;
  while (s < most && a[s] == b[s]) {
    s++;
  }
  while (e < most - s && a[a.length - 1 - e] == b[b.length - 1 - e]) {
    e++;
  }
  return s + e < 3 || s == a.length - e ? null : (s, a.length - e);
}
