// Files and folders in a drag. A single file is also a TabDrag, so the panes
// take it as a tab; the message field of a chat takes both.

import 'package:flutter/widgets.dart';

import '../kit/kit.dart';
import '../shell/tab_drag.dart';
import '../state/panes.dart';

abstract interface class PathsDrag {
  List<String> get paths;
}

class FileDrag extends TabDrag implements PathsDrag {
  FileDrag(String path) : paths = [path], super(FileTab(path));

  @override
  final List<String> paths;
}

class FolderDrag implements PathsDrag {
  const FolderDrag(this.paths);

  @override
  final List<String> paths;
}

/// The paths of anything that is dragged; empty when there are none.
List<String> pathsOf(Object? drag) => switch (drag) {
  PathsDrag(:final paths) => paths,
  TabDrag(tab: FileTab(:final path)) => [path],
  _ => const [],
};

/// Under the mouse: 'plan.md + 1 more → api'. [to] is the folder below it.
class PathsGhost extends StatelessWidget {
  const PathsGhost({super.key, required this.name, required this.isFolder, required this.more, required this.to});

  final String name;
  final bool isFolder;
  final int more;
  final ValueNotifier<String?> to;

  @override
  Widget build(BuildContext context) => Transform.translate(
    offset: const Offset(12, 10),
    child: Container(
      height: 30,
      padding: const EdgeInsets.symmetric(horizontal: 12),
      decoration: BoxDecoration(
        color: PdColors.highest,
        border: Border.all(color: PdColors.outline),
        borderRadius: BorderRadius.circular(6),
        boxShadow: popShadows,
      ),
      child: ValueListenableBuilder(
        valueListenable: to,
        builder: (context, to, _) => Row(
          mainAxisSize: MainAxisSize.min,
          spacing: 7,
          children: [
            isFolder ? FolderIcon(name) : FileIcon(name),
            Text(more > 0 ? '$name + $more more' : name, style: Tx.row),
            if (to != null) ...[
              PdIcon(Ic.forward, size: 13, color: PdColors.text),
              FolderIcon(to),
              Text(to, style: Tx.row),
            ],
          ],
        ),
      ),
    ),
  );
}
