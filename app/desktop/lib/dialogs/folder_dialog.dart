// 'Open folder': the folders of a computer. The Mac's own file panel has no
// folders of another computer, so the app has one list for all of them.

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../data/models.dart';
import '../data/sample/data.dart' show thisNode;
import '../kit/kit.dart';
import '../state/window.dart';
import '../state/windows.dart';
import '../state/work.dart';
import 'open_place.dart';

void openFolderDialog(WindowCubit window, {String? node}) {
  window.closePopup();
  window.open(Popup('folder', dim: true, (_) => FolderDialog(node: node ?? thisNode)));
}

/// Folders that were never opened, for the sample.
const _more = {
  'mac': ['~/code/design-kit', '~/code/scripts', '~/Documents/letters'],
  'mini': ['~/code/billing', '~/backups'],
};

class FolderDialog extends StatefulWidget {
  const FolderDialog({super.key, required this.node});

  final String node;

  @override
  State<FolderDialog> createState() => _FolderDialogState();
}

class _FolderDialogState extends State<FolderDialog> {
  late String _node = widget.node;
  final _path = TextEditingController();
  Place? _picked;

  @override
  void dispose() {
    _path.dispose();
    super.dispose();
  }

  Place? get _place {
    final typed = _path.text.trim().replaceFirst(RegExp(r'/+$'), '');
    return typed.isEmpty ? _picked : Place(_node, typed);
  }

  void _open({bool newWindow = false}) {
    final place = _place, window = context.window, deps = context.deps;
    if (place == null) return;
    window.closePopup();
    newWindow ? deps.read<WindowsCubit>().openWork(place) : openPlace(window, place, deps);
  }

  @override
  Widget build(BuildContext context) {
    final computers = [
      for (final d in context.watch<DevicesCubit>().state)
        if (d.isOpen && d.isUp) d,
    ];
    final paths = [
      for (final p in context.watch<PlacesCubit>().state)
        if (p.node == _node) p.path,
      ...?_more[_node],
    ];
    return DialogFrame(
      title: 'Open folder',
      actions: [
        Btn('Cancel', small: true, onTap: context.window.closePopup),
        Btn('Open in new window', small: true, onTap: _place == null ? null : () => _open(newWindow: true)),
        Btn('Open', small: true, kind: BtnKind.primary, onTap: _place == null ? null : _open),
      ],
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: 8,
        children: [
          if (computers.length > 1)
            Align(
              alignment: Alignment.centerLeft,
              child: Seg(
                name: 'Computer',
                items: [for (final d in computers) SegItem(d.name)],
                index: computers.indexWhere((d) => d.id == _node),
                onPick: (i) => setState(() {
                  _node = computers[i].id;
                  _picked = null;
                }),
              ),
            ),
          Field(
            controller: _path,
            hint: '~/code/…',
            name: 'Path',
            code: true,
            autofocus: true,
            onChanged: (_) => setState(() {}),
            onSubmitted: (_) => _open(),
          ),
          Flexible(
            child: Container(
              constraints: const BoxConstraints(maxHeight: 260),
              decoration: BoxDecoration(
                color: PdColors.elev,
                border: Border.all(color: Ink.line),
                borderRadius: BorderRadius.circular(7),
              ),
              child: ListView(
                shrinkWrap: true,
                padding: const EdgeInsets.all(4),
                children: [
                  for (final path in {...paths})
                    Tap(
                      onTap: () => setState(() {
                        _path.clear();
                        _picked = Place(_node, path);
                      }),
                      onDouble: _open,
                      selected: _place?.path == path,
                      radius: 5,
                      builder: (_, s) => Container(
                        height: 28,
                        padding: const EdgeInsets.symmetric(horizontal: 8),
                        decoration: BoxDecoration(
                          color: _place?.path == path ? PdColors.sc : (s.hovered ? Ink.hover : null),
                          borderRadius: BorderRadius.circular(5),
                        ),
                        child: Row(
                          spacing: 8,
                          children: [
                            PdIcon(Ic.folder, size: 15, color: Ink.muted),
                            Text(path.split('/').last, style: Tx.body),
                            Expanded(
                              child: Text(
                                path,
                                style: mono(11.5, color: Ink.muted),
                                textAlign: TextAlign.right,
                                maxLines: 1,
                                overflow: TextOverflow.ellipsis,
                              ),
                            ),
                          ],
                        ),
                      ),
                    ),
                ],
              ),
            ),
          ),
        ],
      ),
    );
  }
}
