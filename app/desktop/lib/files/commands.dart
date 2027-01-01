// File, find and editor commands.

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../kit/kit.dart' show FileType, fileType;
import '../state/commands.dart';
import '../state/panes.dart';
import '../state/window.dart';
import 'desk.dart';
import 'file_pane.dart' show hasPreview;
import 'json_text.dart';
import 'saving.dart';
import 'search.dart' show typeInSearch;
import 'tree_actions.dart';

void registerFilesCommands(Commands all) {
  bool hasFile(CommandContext c) => c.state.file != null;
  bool hasPlace(CommandContext c) => c.state.place != null;
  bool isPage(CommandContext c) => c.state.file != null && hasPreview(c.state.file!);
  bool isJson(CommandContext c) => c.state.file != null && fileType(c.state.file!) == FileType.json;
  void startNew(CommandContext c, {required bool isFolder}) =>
      TreeActions.startNew(c.window, FilesDesk.from(c.files), isFolder: isFolder);

  /// A switch over the file in front.
  void flip(
    String id,
    String title,
    FileView Function(FileView v) how,
    bool Function(FileView v) on, {
    String group = 'View',
    SingleActivator? keys,
    bool Function(CommandContext c)? enabled,
  }) => all.add(
    Command(
      id,
      title,
      group: group,
      shortcut: keys,
      enabled: enabled ?? hasFile,
      checked: (c) => hasFile(c) && on(c.state.fileView(c.state.file!)),
      run: (c) => c.window.changeFile(c.state.file!, how),
    ),
  );

  all
    ..add(Command('file.new', 'New file', group: 'File', enabled: hasPlace, run: (c) => startNew(c, isFolder: false)))
    ..add(
      Command(
        'file.newFolder',
        'New folder',
        group: 'File',
        enabled: hasPlace,
        run: (c) => startNew(c, isFolder: true),
      ),
    )
    ..add(
      Command(
        'edit.formatJson',
        'Format JSON',
        group: 'Edit',
        shortcut: const SingleActivator(LogicalKeyboardKey.keyF, alt: true, shift: true),
        enabled: isJson,
        run: (c) => rewriteJson(c.window, c.deps.read, c.state.file!),
      ),
    )
    ..add(
      Command(
        'edit.minifyJson',
        'Minify JSON',
        group: 'Edit',
        shortcut: const SingleActivator(LogicalKeyboardKey.keyM, meta: true, shift: true),
        enabled: isJson,
        run: (c) => rewriteJson(c.window, c.deps.read, c.state.file!, small: true),
      ),
    )
    ..add(
      Command(
        'file.save',
        'Save',
        group: 'File',
        shortcut: const SingleActivator(LogicalKeyboardKey.keyS, meta: true),
        enabled: hasFile,
        run: (c) async {
          final place = c.state.place!, path = c.state.file!, unsaved = c.files.of(place).isUnsaved(path);
          if (await saveFile(c.files, c.window, place, path)) c.window.toast(unsaved ? 'Saved' : 'Nothing to save');
        },
      ),
    )
    ..add(
      Command(
        'edit.findInFiles',
        'Find in files',
        group: 'Edit',
        shortcut: const SingleActivator(LogicalKeyboardKey.keyF, meta: true, shift: true),
        enabled: hasPlace,
        run: (c) {
          c.window.showLeft(LeftTab.search);
          // It takes the keyboard when it appears, but it may be there already.
          WidgetsBinding.instance
            ..addPostFrameCallback((_) => typeInSearch(c.windowId))
            ..scheduleFrame();
        },
      ),
    )
    ..add(
      // In what has the focus: a file or a chat.
      Command(
        'edit.find',
        'Find',
        group: 'Edit',
        shortcut: const SingleActivator(LogicalKeyboardKey.keyF, meta: true),
        enabled: (c) => c.state.tab is FileTab || c.state.tab is ChatTab,
        run: (c) => switch (c.state.tab) {
          // A web page has its own text; Markdown is searched as it reads.
          FileTab(:final path) => c.window.changeFile(
            path,
            (v) => v.copyWith(find: true, preview: v.preview && !path.endsWith('.html')),
          ),
          ChatTab(:final session) => c.window.changeChat(session, (v) => v.copyWith(find: true)),
          _ => null,
        },
      ),
    );
  flip(
    'file.outline',
    'Outline',
    (v) => v.copyWith(outline: !v.outline),
    (v) => v.outline,
    keys: const SingleActivator(LogicalKeyboardKey.keyO, meta: true, shift: true),
  );
  flip(
    'file.preview',
    'Edit or preview',
    (v) => v.copyWith(preview: !v.preview),
    (v) => v.preview,
    keys: const SingleActivator(LogicalKeyboardKey.keyE, meta: true),
    enabled: isPage,
  );
  flip(
    'file.annotate',
    'Annotate',
    (v) => v.copyWith(annotate: !v.annotate),
    (v) => v.annotate,
    keys: const SingleActivator(LogicalKeyboardKey.keyA, meta: true, shift: true),
  );
}
