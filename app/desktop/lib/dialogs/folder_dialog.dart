// 'Open folder': the Mac's own panel for this Mac. It has no folders of another
// computer, so for those the app has a list.

import 'dart:async';

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../data/models.dart';
import '../data/sample/data.dart' show thisNode;
import '../kit/kit.dart';
import '../state/window.dart';
import '../state/windows.dart';
import '../state/work.dart';
import 'open_place.dart';

Future<void> openFolderDialog(WindowCubit window, Deps deps, {String? node}) async {
  window.closePopup();
  final mac = deps.read<NativeWindows>();
  if ((node ?? thisNode) == thisNode && mac.picksFolders) {
    final path = await mac.pickFolder();
    if (path == null || window.isClosed) return;
    final place = await window.orSay(deps.read<PlacesCubit>().real(Place(thisNode, path)));
    if (place != null) await openPlace(window, place, deps);
    return;
  }
  window.open(Popup('folder', dim: true, (_) => FolderDialog(node: node ?? thisNode)));
}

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

  /// The folder that is looked into and what is in it.
  String? _looked;
  var _inside = const <String>[];

  @override
  void initState() {
    super.initState();
    _look();
  }

  /// '~/code/we' is looked for in '~/code'.
  Future<void> _look() async {
    final typed = _path.text.trim(), cut = typed.lastIndexOf('/');
    final folder = switch (cut) {
      < 0 => '~',
      0 => '/',
      _ => typed.substring(0, cut),
    };
    if (folder == _looked) return;
    _looked = folder;
    final node = _node, got = await context.read<PlacesCubit>().inside(node, folder);
    // Something else was typed, or another computer picked, in the meantime.
    if (mounted && _looked == folder && _node == node) setState(() => _inside = got);
  }

  void _typed() {
    setState(() => _picked = null);
    _look();
  }

  void _into(String path) {
    _path.value = TextEditingValue(
      text: '$path/',
      selection: TextSelection.collapsed(offset: path.length + 1),
    );
    _typed();
  }

  /// Folders opened before, and those of the folder that is typed.
  List<String> _shown(List<Place> before) {
    final typed = _path.text.trim(), hidden = typed.split('/').last.startsWith('.');
    return {
      for (final p in before)
        if (p.node == _node && p.path.startsWith(typed)) p.path,
      for (final path in _inside)
        if (path.startsWith(typed) && (hidden || !path.split('/').last.startsWith('.'))) path,
    }.toList();
  }

  @override
  void dispose() {
    _path.dispose();
    super.dispose();
  }

  Place? get _place {
    if (_picked != null) return _picked;
    final typed = _path.text.trim(), path = typed.length > 1 ? typed.replaceFirst(RegExp(r'/+$'), '') : typed;
    return path.isEmpty ? null : Place(_node, path);
  }

  Future<void> _open({bool newWindow = false}) async {
    final typed = _place, window = context.window, deps = context.deps;
    if (typed == null) return;
    window.closePopup();
    final place = await window.orSay(deps.read<PlacesCubit>().real(typed));
    if (place == null) return;
    newWindow ? deps.read<WindowsCubit>().openWork(place) : unawaited(openPlace(window, place, deps));
  }

  @override
  Widget build(BuildContext context) {
    final computers = [
      for (final d in context.watch<DevicesCubit>().state)
        if (d.isOpen && d.isUp) d,
    ];
    final paths = _shown(context.watch<PlacesCubit>().state);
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
                onPick: (i) {
                  setState(() {
                    _node = computers[i].id;
                    _picked = null;
                    _looked = null;
                    _inside = const [];
                  });
                  _look();
                },
              ),
            ),
          Field(
            controller: _path,
            hint: '~/code/…',
            name: 'Path',
            height: Sz.searchField,
            code: true,
            autofocus: true,
            onChanged: (_) => _typed(),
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
                  for (final path in paths)
                    Tap(
                      onTap: () => setState(() => _picked = Place(_node, path)),
                      onDouble: _open,
                      selected: _place?.path == path,
                      radius: 5,
                      builder: (_, s) => Container(
                        height: 34,
                        padding: const EdgeInsets.symmetric(horizontal: 8),
                        decoration: BoxDecoration(
                          color: _place?.path == path ? context.accent.soft : (s.hovered ? Ink.hover : null),
                          borderRadius: BorderRadius.circular(5),
                        ),
                        child: Row(
                          spacing: 8,
                          children: [
                            PdIcon(Ic.folder, size: 15, color: Ink.muted),
                            Text(path.split('/').last, style: ui(14)),
                            Expanded(
                              child: Text(
                                path,
                                style: mono(11.5, color: Ink.muted),
                                textAlign: TextAlign.right,
                                maxLines: 1,
                                overflow: TextOverflow.ellipsis,
                              ),
                            ),
                            if (s.hovered) IconBtn(Ic.right, 'Look inside', onTap: () => _into(path)),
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
