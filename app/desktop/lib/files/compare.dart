// Two texts side by side: two files, or a file on disk and the edits in it.

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../kit/kit.dart';
import '../state/files.dart';
import '../state/panes.dart';
import '../state/window.dart';
import 'desk.dart';
import 'diff.dart';

@immutable
class Comparison {
  const Comparison(this.left, this.right, {this.onDisk = false});

  const Comparison.files(String left, String right) : this(left, right);

  /// The same file: what is on disk, and what is typed here.
  const Comparison.disk(String path) : this(path, path, onDisk: true);

  final String left, right;
  final bool onDisk;

  static String _name(String p) => p.substring(p.lastIndexOf('/') + 1);

  /// The words on the tab.
  String get title => onDisk ? '${_name(left)} (disk) ↔ ${_name(right)}' : '${_name(left)} ↔ ${_name(right)}';
}

final _open = <String, Comparison>{};

/// A comparison is a tab like a file, known by its title.
Comparison? comparisonOf(String path) => _open[path];

void openComparison(WindowCubit window, Comparison c) {
  _open[c.title] = c;
  window.openTab(FileTab(c.title));
}

class CompareView extends StatelessWidget {
  const CompareView(this.of, {super.key});

  final Comparison of;

  @override
  Widget build(BuildContext context) {
    final place = context.win((w) => w.place);
    if (place == null) return const SizedBox.shrink();
    final files = context.select((FilesCubit c) => c.of(place)), desk = FilesDesk.of(context);
    final a = ((of.onDisk ? desk.onDisk(place, of.left) ?? files.saved[of.left] : files.text(of.left)) ?? '').split(
      '\n',
    );
    final b = (files.text(of.right) ?? '').split('\n');
    for (final path in {of.left, of.right}) {
      if (files.exists(path) && files.text(path) == null) Future.microtask(() => desk.files.load(place, path));
    }
    final rows = diffLines(a, b);
    // Two scrolls would let the sides run apart, so long lines are cut.
    return ColoredBox(
      color: PdColors.bg,
      child: Column(
        children: [
          Container(
            height: 30,
            decoration: BoxDecoration(
              color: PdColors.low,
              border: Border(bottom: BorderSide(color: Ink.line)),
            ),
            child: Row(
              children: [
                _head(of.left, '−', of.onDisk ? ' on disk' : ''),
                Container(width: 1, color: Ink.line),
                _head(of.right, '+', of.onDisk ? ' yours' : ''),
              ],
            ),
          ),
          Expanded(
            child: ListView(
              children: [
                for (final r in rows)
                  Row(
                    children: [
                      Expanded(child: _line(a, r.left, r.right == null ? null : b[r.right!], r, true)),
                      Container(width: 1, height: 18, color: Ink.line),
                      Expanded(child: _line(b, r.right, r.left == null ? null : a[r.left!], r, false)),
                    ],
                  ),
                Container(
                  height: 22,
                  alignment: Alignment.center,
                  decoration: BoxDecoration(
                    color: PdColors.low,
                    border: Border.symmetric(horizontal: BorderSide(color: Ink.line)),
                  ),
                  child: Text(rows.every((r) => _same(a, b, r)) ? 'No changes' : 'No more changes', style: Tx.tiny),
                ),
              ],
            ),
          ),
        ],
      ),
    );
  }

  static bool _same(List<String> a, List<String> b, DiffRow r) =>
      r.left != null && r.right != null && a[r.left!] == b[r.right!];

  Widget _head(String path, String sign, String note) => Expanded(
    child: Padding(
      padding: const EdgeInsets.symmetric(horizontal: 12),
      child: Row(
        spacing: 7,
        children: [
          Text(sign, style: mono(12, color: Ink.muted)),
          FileIcon(path, size: 14),
          Flexible(
            child: Text(
              '${Comparison._name(path)}$note',
              style: Tx.small,
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
            ),
          ),
        ],
      ),
    ),
  );

  Widget _line(List<String> of, int? i, String? other, DiffRow r, bool left) {
    if (i == null) return Container(height: 18, color: Ink.pit);
    final text = of[i], same = other == text;
    final part = same || other == null ? null : changedPart(text, other);
    final ground = same
        ? null
        : other == null
        ? (left ? Ink.bad : PdColors.ok).withValues(alpha: .13)
        : PdColors.warnC;
    return Container(
      height: 18,
      decoration: BoxDecoration(
        color: ground,
        border: Border(left: BorderSide(width: 2, color: same || other == null ? const Color(0x00000000) : Ink.warn)),
      ),
      child: Row(
        children: [
          SizedBox(
            width: 32,
            child: Text(
              '${i + 1}',
              textAlign: TextAlign.right,
              style: mono(11.5, color: Ink.dim),
            ),
          ),
          const SizedBox(width: 12),
          Expanded(
            child: Text.rich(
              TextSpan(
                children: [
                  if (part == null)
                    TextSpan(text: text)
                  else ...[
                    TextSpan(text: text.substring(0, part.$1)),
                    TextSpan(
                      text: text.substring(part.$1, part.$2),
                      style: const TextStyle(backgroundColor: PdColors.findMatchBg),
                    ),
                    TextSpan(text: text.substring(part.$2)),
                  ],
                ],
              ),
              maxLines: 1,
              softWrap: false,
              overflow: TextOverflow.clip,
              style: mono(11.5),
            ),
          ),
        ],
      ),
    );
  }
}
