// Quitting: first the unsaved files. Then Playdown goes on in the menu bar, or
// asks about the sessions that still work when that is switched off.

import 'package:flutter/widgets.dart';

import '../data/models.dart';
import '../data/sample/data.dart' show thisNode;
import '../files/saving.dart';
import '../kit/kit.dart';
import '../state/commands.dart';
import '../state/settings.dart';
import '../state/windows.dart';
import '../state/work.dart';

enum QuitPick {
  ask('Ask'),
  keep('Keep them running'),
  stop('Stop them');

  const QuitPick(this.label);

  final String label;
}

abstract final class QuitSettings {
  /// 'Quitting while agents work'; only asked without [background].
  static const pick = Setting<QuitPick>('quit.pick', QuitPick.ask, keep: true, values: QuitPick.values);

  /// The engine stays when the app is closed or killed, with its icon in the
  /// menu bar (macos/MenuBar). Stopping it is done there.
  static const background = Setting<bool>('engine.background', true, keep: true);
}

/// Asks what becomes of typed text in all windows; false: go on as it is.
Future<bool> settleUnsaved(CommandContext c, String title) async {
  final window = c.window;
  final unsaved = [
    for (final MapEntry(key: place, value: f) in c.files.state.entries)
      for (final path in f.drafts.keys) (place, path),
  ];
  if (unsaved.isNotEmpty) {
    final pick = await askChoice(
      window,
      title: title,
      child: _FileList(unsaved),
      choices: const ['Discard changes', 'Cancel', 'Save all'],
      danger: 'Discard changes',
    );
    if (pick == null || pick == 'Cancel') return false;
    for (final (place, path) in unsaved) {
      if (pick != 'Save all') {
        c.files.discard(place, path);
      } else if (!await saveFile(c.files, window, place, path)) {
        return false;
      }
    }
  }
  return true;
}

/// Quits, after the questions of the design.
Future<void> requestQuit(CommandContext c) async {
  final native = c.deps.read<NativeWindows>(), window = c.window;
  if (!await settleUnsaved(c, 'Save changes before quitting?')) return;

  final busy = [
    for (final s in c.sessions.state)
      if (s.ref.node == thisNode &&
          s.kind == SessionKind.chat &&
          (s.state == SessionState.work || s.state == SessionState.ask))
        s,
  ];
  final how = c.settings.get(QuitSettings.pick);
  final engine = c.deps.read<EngineCubit>(), always = c.settings.get(QuitSettings.background);
  Future<void> quit({required bool keep}) async {
    await engine.goodbye(keep: keep);
    native.quit();
  }

  if (always || busy.isEmpty || how != QuitPick.ask) {
    return quit(keep: always || busy.isNotEmpty && how == QuitPick.keep);
  }
  final elsewhere = c.sessions.state.where((s) => s.ref.node != thisNode).map((s) => s.ref.node).firstOrNull;
  final pick = await askChoice(
    window,
    title: 'Quit Playdown?',
    child: _Busy(busy, elsewhere: elsewhere == null ? null : c.deps.read<DevicesCubit>().nameOf(elsewhere)),
    choices: const ['Stop and quit', 'Cancel', 'Keep running in background'],
    danger: 'Stop and quit',
  );
  if (pick == null || pick == 'Cancel') return;
  await quit(keep: pick != 'Stop and quit');
}

class _FileList extends StatelessWidget {
  const _FileList(this.files);

  final List<(Place, String)> files;

  @override
  Widget build(BuildContext context) => Container(
    decoration: BoxDecoration(
      border: Border.all(color: Ink.line),
      borderRadius: BorderRadius.circular(6),
    ),
    constraints: const BoxConstraints(maxHeight: 240),
    child: ListView(
      shrinkWrap: true,
      children: [
        for (final (i, (place, path)) in files.indexed)
          Container(
            height: 30,
            padding: const EdgeInsets.symmetric(horizontal: 10),
            decoration: i == 0
                ? null
                : BoxDecoration(
                    border: Border(top: BorderSide(color: Ink.line)),
                  ),
            child: Row(
              spacing: 8,
              children: [
                FileIcon(path, size: 15),
                Text(path.split('/').last, style: Tx.body),
                Expanded(
                  child: Text(
                    [place.name, ...path.split('/')..removeLast()].join('/'),
                    style: Tx.small,
                    textAlign: TextAlign.right,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                  ),
                ),
              ],
            ),
          ),
      ],
    ),
  );
}

class _Busy extends StatelessWidget {
  const _Busy(this.sessions, {this.elsewhere});

  final List<Session> sessions;
  final String? elsewhere;

  @override
  Widget build(BuildContext context) => Column(
    mainAxisSize: MainAxisSize.min,
    crossAxisAlignment: CrossAxisAlignment.stretch,
    children: [
      Text(
        sessions.length == 1
            ? '1 session on this Mac is still working.'
            : '${sessions.length} sessions on this Mac are still working.',
      ),
      const SizedBox(height: 10),
      Flexible(
        child: SingleChildScrollView(
          child: Column(children: [for (final s in sessions) SessionCard(s, ask: false, outlined: true)]),
        ),
      ),
      if (elsewhere != null) ...[
        const SizedBox(height: 4),
        Text('Sessions on $elsewhere keep running.', style: Tx.rowMuted),
      ],
    ],
  );
}
