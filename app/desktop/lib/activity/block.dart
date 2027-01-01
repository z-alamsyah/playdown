// The parts the right column is stacked of. A click on a title folds its
// block; folded, it still says the one number that matters.

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../kit/kit.dart';
import '../state/settings.dart';

/// Blocks with a gap between them; the last one fills what is left.
class BlockColumn extends StatelessWidget {
  const BlockColumn(this.blocks, {super.key});

  final List<Widget> blocks;

  @override
  Widget build(BuildContext context) => ColoredBox(
    color: Ink.pit,
    child: CustomScrollView(
      slivers: [
        for (final b in blocks.take(blocks.length - 1))
          SliverToBoxAdapter(
            child: Padding(padding: const EdgeInsets.only(bottom: 6), child: b),
          ),
        SliverFillRemaining(
          hasScrollBody: false,
          child: ColoredBox(
            color: PdColors.low,
            child: Align(alignment: Alignment.topCenter, child: blocks.last),
          ),
        ),
      ],
    ),
  );
}

class Block extends StatelessWidget {
  const Block({
    super.key,
    required this.id,
    required this.title,
    required this.note,
    this.link,
    this.onLink,
    this.aside,
    required this.child,
  });

  final String id, title;

  /// At the end while folded: '38% used'.
  final String note;

  /// 'All 8'
  final String? link;
  final VoidCallback? onLink;

  /// Grey words at the end: 'Max plan'.
  final String? aside;
  final Widget child;

  @override
  Widget build(BuildContext context) {
    final setting = Setting<bool>('activity.folded.$id', false, keep: true);
    final folded = context.select((SettingsCubit s) => s.get(setting));
    return Container(
      width: double.infinity,
      color: PdColors.low,
      padding: folded ? const EdgeInsets.fromLTRB(14, 6, 14, 6) : const EdgeInsets.fromLTRB(14, 11, 14, 13),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            children: [
              Expanded(
                child: Tap(
                  onTap: () => context.read<SettingsCubit>().set(setting, !folded),
                  label: folded ? 'Show $title' : 'Hide $title',
                  radius: 4,
                  builder: (_, s) => ExcludeSemantics(
                    child: SizedBox(
                      height: 22,
                      child: Row(
                        spacing: 6,
                        children: [
                          if (folded) PdIcon(Ic.right, size: 14, color: Ink.muted),
                          Flexible(
                            child: Text(title, style: Tx.strong, maxLines: 1, overflow: TextOverflow.ellipsis),
                          ),
                          if (!folded && (s.hovered || s.focused)) PdIcon(Ic.down, size: 14, color: Ink.muted),
                        ],
                      ),
                    ),
                  ),
                ),
              ),
              if (folded)
                Text(note, style: ui(11.5, color: Ink.muted))
              else if (aside != null)
                Text(aside!, style: ui(12, color: Ink.muted))
              else if (link != null)
                Tap(
                  onTap: onLink,
                  radius: 4,
                  cursor: SystemMouseCursors.click,
                  builder: (_, s) => Text(
                    link!,
                    style: ui(
                      12,
                      w: FontWeight.w500,
                      color: context.accent.main,
                    ).copyWith(decoration: s.hovered ? TextDecoration.underline : null),
                  ),
                ),
            ],
          ),
          if (!folded) ...[const SizedBox(height: 8), child],
        ],
      ),
    );
  }
}
