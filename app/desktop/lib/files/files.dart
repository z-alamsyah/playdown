// Area 1: the left column and an open file. Owner: the files agent.

import 'package:flutter/widgets.dart';

import '../kit/kit.dart';
import '../state/commands.dart';
import '../state/window.dart';
import 'search.dart';
import 'tree.dart';

export 'commands.dart';
export 'desk.dart' show FilesDesk;
export 'file_pane.dart' show FilePane;

/// The left column of the Work view: Files | Search. Its tab is
/// WindowState.leftTab, its folder WindowState.place (null: no folder open).
/// The shell gives it its width and draws the line at its right.
class FilesColumn extends StatelessWidget {
  const FilesColumn({super.key});

  @override
  Widget build(BuildContext context) {
    final place = context.win((w) => w.place), tab = context.win((w) => w.leftTab);
    return ColoredBox(
      color: PdColors.low,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          ColumnTabs(
            tabs: const ['Files', 'Search'],
            index: tab.index,
            onPick: (i) => context.window.showLeft(LeftTab.values[i]),
          ),
          Expanded(
            child: place == null
                ? const _NoFolder()
                : switch (tab) {
                    LeftTab.files => FileTree(place: place),
                    LeftTab.search => SearchTab(place: place),
                  },
          ),
        ],
      ),
    );
  }
}

class _NoFolder extends StatelessWidget {
  const _NoFolder();

  @override
  Widget build(BuildContext context) => Padding(
    padding: const EdgeInsets.all(12),
    child: Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      spacing: 8,
      children: [
        Text('No folder open.', style: Tx.row),
        Btn('Open folder', small: true, icon: Ic.folder, onTap: () => context.run('place.open')),
      ],
    ),
  );
}
