// The rows of the tree: an entry, and one whose name is being typed.

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:material_ui/material_ui.dart' show InputBorder, InputDecoration, TextField;

import '../kit/kit.dart';
import 'tree_model.dart';

double _indent(int depth) => 8 + 14.0 * depth;

class _Marks extends StatelessWidget {
  const _Marks({required this.name, required this.isFolder, this.isOpen = false});

  final String name;
  final bool isFolder, isOpen;

  @override
  Widget build(BuildContext context) => Row(
    mainAxisSize: MainAxisSize.min,
    children: [
      SizedBox(width: 14, child: isFolder ? PdIcon(isOpen ? Ic.down : Ic.right, size: 13, color: Ink.muted) : null),
      const SizedBox(width: 4),
      isFolder ? FolderIcon(name) : FileIcon(name),
      const SizedBox(width: 6),
    ],
  );
}

class EntryRow extends StatelessWidget {
  const EntryRow({
    super.key,
    required this.row,
    required this.picked,
    required this.onTap,
    required this.onMenu,
    this.onDouble,
    this.dropHere = false,
    this.dropIn = false,
  });

  final TreeRow row;
  final bool picked;

  /// A dragged file would go into this folder; or: this row is in that folder.
  final bool dropHere, dropIn;
  final VoidCallback onTap;
  final VoidCallback? onDouble;
  final void Function(Offset at) onMenu;

  @override
  Widget build(BuildContext context) => Tap(
    onTap: onTap,
    onDouble: onDouble,
    onSecondary: onMenu,
    // The tree has the focus and moves with the arrows.
    focusable: false,
    selected: picked,
    radius: 0,
    builder: (context, s) => Container(
      height: Sz.treeRow,
      padding: EdgeInsets.only(left: _indent(row.depth), right: 8),
      decoration: BoxDecoration(
        color: dropHere
            ? context.accent.main.withValues(alpha: .14)
            : dropIn
            ? context.accent.main.withValues(alpha: .08)
            : picked
            ? context.accent.soft
            : (s.hovered ? Ink.hover : null),
        border: dropHere ? Border.all(color: context.accent.main) : null,
      ),
      child: Row(
        children: [
          _Marks(name: row.name, isFolder: row.isFolder, isOpen: row.isOpen),
          Expanded(
            child: Text(
              row.name,
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
              style: ui(12.5, color: row.isFolder || picked ? PdColors.text : PdColors.softText),
            ),
          ),
        ],
      ),
    ),
  );
}

/// A name typed in place. Enter takes it, Escape and leaving do not.
class NameRow extends StatefulWidget {
  const NameRow({
    super.key,
    required this.depth,
    required this.isFolder,
    this.isOpen = false,
    required this.name,
    required this.check,
    required this.onDone,
  });

  final int depth;
  final bool isFolder, isOpen;
  final String name;

  /// What is wrong with a name; null: it can be used.
  final String? Function(String name) check;

  /// Null: given up.
  final void Function(String? name) onDone;

  @override
  State<NameRow> createState() => _NameRowState();
}

class _NameRowState extends State<NameRow> {
  late final _text = TextEditingController(text: widget.name);
  // Not `autofocus`: the tree has the keyboard already.
  final _focus = FocusNode()..requestFocus();
  bool _done = false;

  @override
  void initState() {
    super.initState();
    // The name without its extension, as one mostly wants to change that.
    final dot = widget.isFolder ? -1 : widget.name.lastIndexOf('.');
    _text.selection = TextSelection(baseOffset: 0, extentOffset: dot > 0 ? dot : widget.name.length);
    _focus.addListener(() => _focus.hasFocus ? null : _finish(null));
  }

  @override
  void dispose() {
    _done = true;
    _text.dispose();
    _focus.dispose();
    super.dispose();
  }

  void _finish(String? name) {
    if (_done) return;
    _done = true;
    // Not while the field is being taken away.
    WidgetsBinding.instance.addPostFrameCallback((_) => widget.onDone(name));
    WidgetsBinding.instance.scheduleFrame();
  }

  void _enter(String name) {
    if (name.trim().isEmpty) return _finish(null);
    if (widget.check(name.trim()) != null) return _focus.requestFocus();
    _finish(name.trim());
  }

  @override
  Widget build(BuildContext context) {
    final wrong = _text.text.trim().isEmpty ? null : widget.check(_text.text.trim());
    final color = wrong == null ? context.accent.main : PdColors.danger;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Container(
          height: Sz.treeRow,
          padding: EdgeInsets.only(left: _indent(widget.depth), right: 10),
          child: Row(
            children: [
              _Marks(name: _text.text, isFolder: widget.isFolder, isOpen: widget.isOpen),
              Expanded(
                child: Container(
                  height: 20,
                  padding: const EdgeInsets.symmetric(horizontal: 6),
                  alignment: Alignment.centerLeft,
                  decoration: BoxDecoration(
                    color: PdColors.bg,
                    border: Border.all(color: color),
                    borderRadius: BorderRadius.circular(4),
                  ),
                  child: CallbackShortcuts(
                    bindings: {const SingleActivator(LogicalKeyboardKey.escape): () => _finish(null)},
                    child: Semantics(
                      label: widget.isFolder ? 'Folder name' : 'File name',
                      child: TextField(
                        controller: _text,
                        focusNode: _focus,
                        // The extension stays as it is.
                        selectAllOnFocus: false,
                        style: ui(12.5, line: 16),
                        cursorColor: context.accent.main,
                        cursorWidth: 1.5,
                        cursorHeight: 14,
                        onChanged: (_) => setState(() {}),
                        onEditingComplete: () {},
                        onSubmitted: _enter,
                        decoration: const InputDecoration(isCollapsed: true, border: InputBorder.none),
                      ),
                    ),
                  ),
                ),
              ),
            ],
          ),
        ),
        if (wrong != null)
          Container(
            margin: EdgeInsets.fromLTRB(_indent(widget.depth) + 4, 2, 8, 4),
            padding: const EdgeInsets.symmetric(horizontal: 9, vertical: 5),
            decoration: BoxDecoration(
              color: PdColors.bg,
              border: Border.all(color: color),
              borderRadius: BorderRadius.circular(6),
            ),
            child: Text(wrong, style: ui(12)),
          ),
      ],
    );
  }
}
