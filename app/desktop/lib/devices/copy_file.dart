// 'Copy a file there': a file of this Mac into a folder of another computer.

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../data/models.dart';
import '../kit/kit.dart';
import '../state/files.dart';
import '../state/window.dart';
import '../state/work.dart';

void copyFileTo(BuildContext context, Device to) =>
    context.window.open(Popup('copyFile', dim: true, (_) => _CopyFile(to)));

class _CopyFile extends StatefulWidget {
  const _CopyFile(this.to);

  final Device to;

  @override
  State<_CopyFile> createState() => _CopyFileState();
}

class _CopyFileState extends State<_CopyFile> {
  (Place, String)? _file;
  Place? _folder;

  Future<void> _copy() async {
    final files = context.read<FilesCubit>(), window = context.window, to = _folder!;
    final (place, path) = _file!;
    final name = path.split('/').last;
    window.closePopup();
    await files.load(place, path);
    final text = files.of(place).text(path);
    // A picture is there as text too, but not as what it is on the disk.
    if (text == null || text.startsWith('data:') && fileType(path) == FileType.image) {
      return window.toast('Only text files can be copied', bad: true);
    }
    final done = files.create(to, name, text: text);
    window.toast(done ? 'Copied $name to ${widget.to.name}' : '$name is already there', bad: !done);
  }

  @override
  Widget build(BuildContext context) {
    final files = context.read<FilesCubit>(), places = context.watch<PlacesCubit>().state;
    final here = context.read<DevicesCubit>().state.firstWhere((d) => d.isThis).id;
    final from = [
      for (final p in places)
        if (p.node == here)
          for (final f in files.of(p).saved.keys) (p, f),
    ];
    final to = [
      for (final p in places)
        if (p.node == widget.to.id) p,
    ];
    _file ??= from.firstOrNull;
    _folder ??= to.firstOrNull;
    Widget row(String name, Widget field) => Row(
      children: [
        SizedBox(width: 70, child: Text(name, style: Tx.rowMuted)),
        Expanded(child: field),
      ],
    );
    return DialogFrame(
      title: 'Copy to ${widget.to.name}',
      actions: [
        Btn('Cancel', small: true, onTap: context.window.closePopup),
        Btn('Copy', small: true, kind: BtnKind.primary, onTap: _file == null || _folder == null ? null : _copy),
      ],
      child: Column(
        mainAxisSize: MainAxisSize.min,
        spacing: 8,
        children: [
          row(
            'File',
            SelectField<(Place, String)?>(
              name: 'File',
              width: double.infinity,
              value: _file,
              choices: [for (final f in from) (f, '${f.$1.name}/${f.$2}')],
              leading: (f) => FileIcon(f?.$2 ?? '', size: 14),
              onPick: (f) => setState(() => _file = f),
            ),
          ),
          row(
            'Folder',
            SelectField<Place?>(
              name: 'Folder',
              width: double.infinity,
              value: _folder,
              choices: [for (final p in to) (p, p.path)],
              onPick: (p) => setState(() => _folder = p),
            ),
          ),
        ],
      ),
    );
  }
}
