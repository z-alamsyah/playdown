// The file tree: folders open and close, names are typed in place, files are
// moved by dragging.

import 'dart:async';

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../data/models.dart';
import '../kit/kit.dart';
import '../state/commands.dart';
import '../state/drops.dart';
import '../state/files.dart';
import '../state/panes.dart';
import '../state/window.dart';
import 'copying.dart';
import 'desk.dart';
import 'path_drag.dart';
import '../state/sources.dart' show withSample;
import 'sample_disk.dart';
import 'tree_actions.dart';
import 'tree_model.dart';
import 'tree_rows.dart';

class FileTree extends StatefulWidget {
  const FileTree({super.key, required this.place});

  final Place place;

  @override
  State<FileTree> createState() => _FileTreeState();
}

class _FileTreeState extends State<FileTree> {
  final _filter = TextEditingController();
  final _focus = FocusNode(debugLabel: 'File tree');
  final _dropName = ValueNotifier<String?>(null);
  final _scroll = ScrollController();
  final _list = GlobalKey();
  Set<String> _picked = {};

  /// Where the arrows and a shift-click start from.
  String? _at;
  String? _renaming, _shown, _dropOn;

  FilesDesk get _desk => FilesDesk.of(context);
  FolderFiles get _files => _desk.files.of(widget.place);
  TreeActions get _do => TreeActions(context, widget.place);

  List<TreeRow> _rows() {
    final m = _desk.making;
    return treeRows(
      _files,
      _desk.openFolders(widget.place),
      filter: _filter.text,
      making: m != null && m.window == context.windowId ? m.entry : null,
    );
  }

  @override
  void initState() {
    super.initState();
    FinderDrops.add(_fromFinder);
    if (withSample) {
      WidgetsBinding.instance.addPostFrameCallback((_) => mounted ? followSampleDisk(context.deps, _desk) : null);
    }
  }

  @override
  void didUpdateWidget(FileTree old) {
    super.didUpdateWidget(old);
    if (old.place == widget.place) return;
    _filter.clear();
    _picked = {};
    _at = _renaming = _shown = null;
  }

  @override
  void dispose() {
    FinderDrops.remove(_fromFinder);
    _filter.dispose();
    _focus.dispose();
    _dropName.dispose();
    _scroll.dispose();
    super.dispose();
  }

  /// The tree follows the file in front.
  void _follow(String? file) {
    if (file == _shown) return;
    _shown = file;
    if (file == null || !_files.exists(file)) return;
    _picked = {_at = file};
    WidgetsBinding.instance.addPostFrameCallback((_) => mounted ? _desk.reveal(widget.place, file) : null);
  }

  void _scrollTo(int i) => WidgetsBinding.instance.addPostFrameCallback((_) {
    if (i < 0 || !mounted || !_scroll.hasClients) return;
    final p = _scroll.position, y = 4 + i * Sz.treeRow;
    if (y >= p.pixels && y + Sz.treeRow <= p.pixels + p.viewportDimension) return;
    p.jumpTo((y - p.viewportDimension / 3).clamp(0, p.maxScrollExtent));
  });

  void _pick(TreeRow r, {bool open = true}) {
    final keys = HardwareKeyboard.instance;
    _focus.requestFocus();
    if (keys.isMetaPressed) {
      return setState(() => _picked = _picked.contains(r.path) ? ({..._picked}..remove(r.path)) : {..._picked, r.path});
    }
    if (keys.isShiftPressed && _at != null) {
      final all = [for (final x in _rows()) x.path], a = all.indexOf(_at!), b = all.indexOf(r.path);
      if (a >= 0 && b >= 0) return setState(() => _picked = {...all.sublist(a < b ? a : b, (a < b ? b : a) + 1)});
    }
    setState(() => _picked = {_at = r.path});
    if (open) _open(r);
  }

  void _open(TreeRow r) =>
      r.isFolder ? _desk.toggleFolder(widget.place, r.path) : context.window.openTab(FileTab(_shown = r.path));

  KeyEventResult _key(FocusNode node, KeyEvent e) {
    if (e is KeyUpEvent || !node.hasPrimaryFocus) return KeyEventResult.ignored;
    final rows = _rows(), i = rows.indexWhere((r) => r.path == _at), keys = HardwareKeyboard.instance;
    final row = i < 0 ? null : rows[i];
    void go(int to) {
      if (rows.isEmpty) return;
      setState(() => _picked = {_at = rows[to.clamp(0, rows.length - 1)].path});
    }

    switch (e.logicalKey) {
      case LogicalKeyboardKey.keyC when keys.isMetaPressed && keys.isAltPressed && _picked.isNotEmpty:
        _copy();
      // The app's, such as ⌥⌘↓ to the next session.
      case _ when keys.isMetaPressed && keys.isAltPressed:
        return KeyEventResult.ignored;
      case LogicalKeyboardKey.arrowDown when !keys.isMetaPressed:
        go(i + 1);
      case LogicalKeyboardKey.arrowUp when !keys.isMetaPressed:
        go(i < 0 ? 0 : i - 1);
      case LogicalKeyboardKey.arrowRight when row != null && !keys.isMetaPressed && !keys.isAltPressed:
        if (row.isFolder && !row.isOpen) {
          _desk.toggleFolder(widget.place, row.path, true);
        } else if (row.isFolder) {
          go(i + 1);
        }
      case LogicalKeyboardKey.arrowLeft when row != null && !keys.isMetaPressed && !keys.isAltPressed:
        if (row.isFolder && row.isOpen) {
          _desk.toggleFolder(widget.place, row.path, false);
        } else if (row.parent.isNotEmpty) {
          go(rows.indexWhere((r) => r.path == row.parent));
        }
      // As in Finder: Enter renames, Space and ⌘↓ open.
      case LogicalKeyboardKey.enter when row != null:
        setState(() => _renaming = row.path);
      case LogicalKeyboardKey.space || LogicalKeyboardKey.arrowDown when row != null:
        _open(row);
      case LogicalKeyboardKey.backspace when keys.isMetaPressed && _picked.isNotEmpty:
        _do.delete(outermost(_picked));
      default:
        return KeyEventResult.ignored;
    }
    return KeyEventResult.handled;
  }

  void _copy() => _picked.isEmpty ? null : _do.copyPaths(_picked);

  /// Into the folder that is picked, or next to the file.
  void _paste() {
    final row = _rows().where((r) => r.path == _at && _picked.contains(r.path)).firstOrNull;
    unawaited(_do.paste(row == null ? '' : (row.isFolder ? row.path : row.parent)));
  }

  /// Files from Finder are copied into the folder under the mouse.
  bool _fromFinder(String windowId, Offset at, List<String> paths) {
    final all = mounted && context.windowId == windowId ? context.findRenderObject() as RenderBox? : null;
    if (all == null || !all.attached || context.window.state.view != MainView.work) return false;
    if (!(Offset.zero & all.size).contains(all.globalToLocal(at))) return false;
    var folder = '';
    if (_list.currentContext?.findRenderObject() case final RenderBox list when _scroll.hasClients) {
      final y = list.globalToLocal(at).dy, rows = _rows(), i = ((y + _scroll.offset - 4) / Sz.treeRow).floor();
      if (y >= 0 && i >= 0 && i < rows.length) folder = rows[i].isFolder ? rows[i].path : rows[i].parent;
    }
    unawaited(
      copyFiles(context.deps, context.window, from: fromFinder, paths: paths, to: widget.place, folder: folder),
    );
    return true;
  }

  void _menu(TreeRow r, Offset at) {
    if (!_picked.contains(r.path)) setState(() => _picked = {_at = r.path});
    showMenuAt(context, at, _do.menu(r, _picked, rename: () => setState(() => _renaming = r.path)));
  }

  void _over(String? folder) {
    if (folder == _dropOn) return;
    _dropName.value = folder == null
        ? null
        : (folder.isEmpty ? widget.place.name : folder.substring(folder.lastIndexOf('/') + 1));
    setState(() => _dropOn = folder);
  }

  /// Takes files let go over [folder]; the whole tree is the folder ''.
  Widget _target(String folder, Widget child) => DragTarget<PathsDrag>(
    onWillAcceptWithDetails: (d) {
      final can = d.data.paths.any((p) => parentOf(p) != folder && p != folder && !folder.startsWith('$p/'));
      if (can) _over(folder);
      return can;
    },
    onMove: (_) => _over(folder),
    onLeave: (_) => _dropOn == folder ? _over(null) : null,
    onAcceptWithDetails: (d) {
      _over(null);
      _do.moveTo(d.data.paths, folder);
    },
    builder: (context, _, _) => child,
  );

  Widget _row(TreeRow r) {
    if (r.isField) {
      return NameRow(
        key: const ValueKey('new'),
        depth: r.depth,
        isFolder: r.isFolder,
        name: '',
        check: (name) => _do.problem(r.path, name),
        onDone: (name) => _do.make(name),
      );
    }
    if (r.path == _renaming) {
      return NameRow(
        key: ValueKey('rename ${r.path}'),
        depth: r.depth,
        isFolder: r.isFolder,
        isOpen: r.isOpen,
        name: r.name,
        check: (name) => name == r.name ? null : _do.problem(r.parent, name),
        onDone: (name) {
          setState(() => _renaming = null);
          _focus.requestFocus();
          if (name == null || name == r.name) return;
          final to = joined(r.parent, name);
          if (_desk.files.move(widget.place, r.path, to)) setState(() => _picked = {_at = to});
        },
      );
    }
    final drop = _dropOn;
    final many = _picked.contains(r.path) && _picked.length > 1 ? outermost(_picked) : [r.path];
    final row = EntryRow(
      row: r,
      picked: _picked.contains(r.path),
      dropHere: drop != null && drop == r.path,
      dropIn: drop != null && drop.isNotEmpty && r.path.startsWith('$drop/'),
      onTap: () => _pick(r),
      onDouble: r.isFolder ? () => _pick(r) : null,
      onMenu: (at) => _menu(r, at),
    );
    return _target(
      r.isFolder ? r.path : r.parent,
      Draggable<Object>(
        data: many.length == 1 && !r.isFolder ? FileDrag(r.path) : FolderDrag(many),
        dragAnchorStrategy: pointerDragAnchorStrategy,
        maxSimultaneousDrags: 1,
        feedback: PathsGhost(name: r.name, isFolder: r.isFolder, more: many.length - 1, to: _dropName),
        child: row,
      ),
    );
  }

  @override
  Widget build(BuildContext context) {
    context.select((FilesCubit c) => c.of(widget.place));
    _follow(context.win((w) => w.tab is FileTab ? w.file : null) ?? _shown ?? context.window.state.file);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        SizedBox(
          height: 36,
          child: Padding(
            padding: const EdgeInsets.only(left: 10, right: 6),
            child: Row(
              children: [
                Expanded(
                  child: Field.filter(
                    controller: _filter,
                    hint: 'Filter files',
                    onChanged: (_) => setState(() {}),
                    onEscape: () => setState(_filter.clear),
                  ),
                ),
                const SizedBox(width: 4),
                IconBtn(Ic.newfile, 'New file', width: 24, onTap: () => context.run('file.new')),
                IconBtn(Ic.newfolder, 'New folder', width: 24, onTap: () => context.run('file.newFolder')),
              ],
            ),
          ),
        ),
        Expanded(
          child: ListenableBuilder(
            listenable: _desk,
            builder: (context, _) {
              final rows = _rows(), pointed = _desk.takePointed(widget.place);
              if (pointed != null) {
                _picked = {_at = pointed};
                _scrollTo(rows.indexWhere((r) => r.path == pointed));
              }
              return Actions(
                actions: {
                  // Cut is the same intent; files are not cut.
                  CopySelectionTextIntent: _OfFiles<CopySelectionTextIntent>(
                    (i) => i.collapseSelection ? null : _copy(),
                  ),
                  PasteTextIntent: _OfFiles<PasteTextIntent>((_) => _paste()),
                },
                child: Focus(
                  focusNode: _focus,
                  onKeyEvent: _key,
                  child: Semantics(
                    label: 'Files of ${widget.place.name}',
                    explicitChildNodes: true,
                    child: _target(
                      '',
                      GestureDetector(
                        behavior: HitTestBehavior.opaque,
                        onTap: () {
                          _focus.requestFocus();
                          setState(() => _picked = {});
                        },
                        onSecondaryTapDown: (d) => showMenuAt(context, d.globalPosition, [
                          MenuItem.command(context, 'file.new', text: 'New file…'),
                          MenuItem.command(context, 'file.newFolder', text: 'New folder…'),
                          ..._do.pasteItems(''),
                        ]),
                        child: rows.isEmpty
                            ? Padding(
                                padding: const EdgeInsets.all(12),
                                child: Text(
                                  _filter.text.isEmpty ? 'This folder is empty.' : 'No files match.',
                                  style: Tx.row,
                                ),
                              )
                            : ListView.builder(
                                key: _list,
                                controller: _scroll,
                                padding: const EdgeInsets.only(top: 4, bottom: 12),
                                itemCount: rows.length,
                                itemBuilder: (_, i) => _row(rows[i]),
                              ),
                      ),
                    ),
                  ),
                ),
              );
            },
          ),
        ),
      ],
    );
  }
}

/// ⌘C and ⌘V, and the same in the menu Edit. In a name that is being typed they
/// stay the field's own.
class _OfFiles<T extends Intent> extends Action<T> {
  _OfFiles(this._act);

  final void Function(T intent) _act;

  @override
  void invoke(T intent) {
    final text = callingAction;
    text == null ? _act(intent) : text.invoke(intent);
  }
}
