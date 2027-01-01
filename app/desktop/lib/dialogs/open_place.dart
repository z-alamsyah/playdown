// Showing a folder, and the questions about files that are not saved.

import 'package:playdown_mobile/app/di/di.dart';

import '../data/models.dart';
import '../files/saving.dart';
import '../kit/kit.dart';
import '../state/commands.dart';
import '../state/files.dart';
import '../state/panes.dart';
import '../state/terminals.dart';
import '../state/window.dart';
import '../state/windows.dart';
import '../state/work.dart';
import '../terminal/extras.dart' show TermExtras;
import 'quit.dart';

const _dontSave = 'Don’t save';

String _nameOf(String path) => path.substring(path.lastIndexOf('/') + 1);

/// '“paging.ts”' or '2 files'
String _filesText(Iterable<String> paths) => paths.length == 1 ? _nameOf(paths.first) : '${paths.length} files';

/// Shows [place] in this window. With [deps] it asks about unsaved files of
/// the folder that goes away, and goes to the window that has it already.
Future<void> openPlace(WindowCubit window, Place place, [Deps? deps]) async {
  if (deps == null || window.state.place == place) return window.openPlace(place);
  final windows = deps.read<WindowsCubit>(), there = windows.windowOf(place);
  if (there != null && there != window.id) return windows.focus(there);
  final files = deps.read<FilesCubit>(), from = window.state.place;
  final open = _unsavedHere(deps, window, from);
  if (open.isNotEmpty) {
    final pick = await askChoice(
      window,
      title: 'Open “${place.name}” in this window?',
      text: '${_filesText(open)} ${open.length == 1 ? 'has' : 'have'} unsaved changes.',
      choices: const ['Discard and open', 'Cancel', 'Save and open'],
      danger: 'Discard and open',
    );
    if (pick == null || pick == 'Cancel') return;
    for (final f in open) {
      if (pick != 'Save and open') {
        files.discard(from!, f);
      } else if (!await saveFile(files, window, from!, f)) {
        return;
      }
    }
  }
  window.openPlace(place);
}

/// Unsaved files of [place] that no other window keeps open.
List<String> _unsavedHere(Deps deps, WindowCubit window, Place? place) {
  if (place == null) return const [];
  final elsewhere = deps.read<WindowsCubit>().state.work.any(
    (w) => w.id != window.id && deps.read<WindowCubit>(w.id).state.place == place,
  );
  return elsewhere ? const [] : [...deps.read<FilesCubit>().of(place).drafts.keys];
}

/// Closes tabs of pane [pane]: asks about unsaved files, and about terminals
/// in which something runs.
Future<void> closeTabs(CommandContext c, int pane, List<PaneTab> tabs) async {
  final place = c.state.place!;
  for (final t in [...tabs]) {
    if (t case TerminalTab(:final id)) {
      if (!await endTerminal(c.deps, c.window, id)) return;
      continue;
    }
    if (t case FileTab(:final path) when c.files.of(place).isUnsaved(path) && _shownOnce(c, t)) {
      final pick = await askChoice(
        c.window,
        title: 'Save ${_nameOf(path)}?',
        text: 'Your changes are lost if you do not save.',
        choices: const [_dontSave, 'Cancel', 'Save'],
        danger: _dontSave,
      );
      if (pick == null || pick == 'Cancel') return;
      if (pick != 'Save') {
        c.files.discard(place, path);
      } else if (!await saveFile(c.files, c.window, place, path)) {
        return;
      }
    }
    c.window.closeTab(pane, t);
  }
}

bool _shownOnce(CommandContext c, PaneTab t) => c.state.panes.leaves.where((l) => l.tabs.contains(t)).length == 1;

/// Ends a terminal and the session in it; asks while something runs. False
/// when the person kept it.
Future<bool> endTerminal(Deps deps, WindowCubit window, String id) async {
  final terms = deps.read<TerminalsCubit>(), sessions = deps.read<SessionsCubit>(), term = terms.find(id);
  if (term == null) return true;
  final session = sessions.state.where((s) => s.terminal == id && s.place == term.place).firstOrNull;
  if (TermExtras.from(deps).busy(term) || session?.state == SessionState.work) {
    final yes = await askFirst(
      window,
      title: 'End “${term.name}”?',
      text: 'What runs in the terminal stops.',
      yes: 'End terminal',
      danger: true,
    );
    if (!yes) return false;
  }
  if (session != null) sessions.end(session.ref);
  terms.end(id);
  return true;
}

/// Closes window [id]. Sessions keep running; unsaved files are asked about.
/// The last window: the same as quitting.
Future<void> requestClose(Deps deps, String id) async {
  final windows = deps.read<WindowsCubit>();
  if (windows.state.all.every((w) => w.id == id)) return requestQuit(CommandContext(deps, id));
  if (windows.state.work.any((w) => w.id == id)) {
    final window = deps.read<WindowCubit>(id), place = window.state.place, open = _unsavedHere(deps, window, place);
    if (open.isNotEmpty) {
      final files = deps.read<FilesCubit>();
      final pick = await askChoice(
        window,
        title: 'Save ${_filesText(open)}?',
        text: 'Your changes are lost if you do not save.',
        choices: const [_dontSave, 'Cancel', 'Save'],
        danger: _dontSave,
      );
      if (pick == null || pick == 'Cancel') return;
      for (final f in open) {
        if (pick != 'Save') {
          files.discard(place!, f);
        } else if (!await saveFile(files, window, place!, f)) {
          return;
        }
      }
    }
  }
  windows.closeWindow(id);
}
