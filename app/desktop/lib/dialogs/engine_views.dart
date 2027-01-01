// What the engine has to say: a band while work can go on, the whole middle
// of the window while it cannot (board O2-Engine).

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../data/models.dart';
import '../data/sample/data.dart' show thisNode;
import '../kit/kit.dart';
import '../state/links.dart';
import '../state/lost.dart';
import '../state/window.dart';
import '../state/work.dart';

void startEngine(Deps deps) => deps.read<EngineCubit>().start();

/// The one of this app in place of an older one that still runs.
Future<void> restartEngine(Deps deps, WindowCubit window) async {
  final n = deps.read<SessionsCubit>().state.where((s) {
    return s.ref.node == thisNode && (s.state == SessionState.work || s.state == SessionState.ask);
  }).length;
  final yes = await askFirst(
    window,
    title: 'Restart the engine?',
    text: n == 0
        ? 'Terminals close. Chats can be resumed.'
        : '$n working ${n == 1 ? 'session stops' : 'sessions stop'}. Chats can be resumed.',
    yes: 'Restart',
    danger: true,
  );
  if (yes) startEngine(deps);
}

/// Asks when sessions work; true once it is stopped.
Future<bool> stopEngine(Deps deps, WindowCubit window) async {
  final n = deps.read<SessionsCubit>().state.where((s) {
    return s.ref.node == 'mac' && (s.state == SessionState.work || s.state == SessionState.ask);
  }).length;
  if (n > 0) {
    final yes = await askFirst(
      window,
      title: 'Stop the engine?',
      text: '$n ${n == 1 ? 'session is' : 'sessions are'} still working and will stop.',
      yes: 'Stop anyway',
      danger: true,
    );
    if (!yes) return false;
  }
  await deps.read<EngineCubit>().stop();
  return true;
}

/// 'Restart into 1.1.0?'; true when it was done.
Future<bool> restartApp(WindowCubit window, String version, String note) => askFirst(
  window,
  title: 'Restart into $version?',
  text: 'Every Playdown window closes and opens again. $note',
  yes: 'Restart',
  no: 'Later',
);

Future<void> showEngineLog(WindowCubit window, EngineCubit engine) async {
  final words = await window.orSay(engine.log());
  if (words == null) return;
  window.open(
    Popup(
      'log',
      dim: true,
      (context) => DialogFrame(
        title: 'Engine log',
        width: 560,
        actions: [Btn('Close', small: true, autofocus: true, onTap: context.window.closePopup)],
        child: Container(
          padding: const EdgeInsets.all(12),
          decoration: BoxDecoration(color: Ink.terminalBg, borderRadius: BorderRadius.circular(6)),
          constraints: const BoxConstraints(maxHeight: 420),
          child: SingleChildScrollView(
            reverse: true,
            child: Text(words, style: mono(12, color: Ink.terminalText)),
          ),
        ),
      ),
    ),
  );
}

/// Under the title bar while the engine has something to say; no height else.
class EngineBand extends StatelessWidget {
  const EngineBand({super.key});

  @override
  Widget build(BuildContext context) {
    final engine = context.watch<EngineCubit>(), s = engine.state;
    if (s == EngineState.ready || engine.coversAt(context.win((w) => w.place))) return const SizedBox.shrink();
    // LostSessions says it, with the sessions.
    if (s == EngineState.restarted && context.watch<LostCubit>().state.sessions.isNotEmpty) {
      return const SizedBox.shrink();
    }
    void ready() => engine.dismiss();
    final (text, action, run) = switch (s) {
      EngineState.reconnecting => (
        'Not connected to the engine. Reconnecting… What you see may be out of date.',
        'Try now',
        () => startEngine(context.deps),
      ),
      EngineState.restarted => ('The engine stopped unexpectedly and was restarted.', null, ready),
      EngineState.updateWaiting => (
        'An engine update is waiting until no sessions are open.',
        'Restart now',
        () => restartEngine(context.deps, context.window),
      ),
      EngineState.noAccess => (
        'Playdown cannot read “${engine.troublePath}”. Allow it under Files and Folders.',
        'Open System Settings',
        () => openPrivacy(context.deps, context.window),
      ),
      EngineState.diskFull => ('Disk full: nothing can be saved. Sessions keep running.', null, ready),
      _ => (
        'The engine is older than this app. Some things are hidden.',
        'Restart engine',
        () => startEngine(context.deps),
      ),
    };
    return Band(
      text,
      children: [
        if (action != null) Btn(action, small: true, onTap: run),
        if (action == null || s == EngineState.noAccess || s == EngineState.updateWaiting)
          IconBtn(Ic.close, 'Close', size: 13, width: 22, height: 22, onTap: ready),
      ],
    );
  }
}

/// Words over the whole width of a window, with what can be done.
class Band extends StatelessWidget {
  const Band(this.text, {super.key, this.warns = true, required this.children});

  final String text;
  final bool warns;
  final List<Widget> children;

  @override
  Widget build(BuildContext context) => Semantics(
    liveRegion: true,
    child: Container(
      color: warns ? PdColors.warnC : PdColors.elev,
      padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 6),
      constraints: const BoxConstraints(minHeight: 34),
      child: Row(
        spacing: 10,
        children: [
          PdIcon(warns ? Ic.warn : Ic.history, size: 16, color: warns ? Ink.warn : Ink.muted),
          Expanded(child: Text(text, style: Tx.row)),
          ...children,
        ],
      ),
    ),
  );
}

void openPrivacy(Deps deps, WindowCubit window) =>
    openInBrowser(deps, window, 'x-apple.systempreferences:com.apple.preference.security?Privacy_FilesAndFolders');

/// In place of everything between the title bar and the status bar while
/// EngineState.covers.
class EngineCover extends StatelessWidget {
  const EngineCover({super.key, required this.state});

  final EngineState state;

  @override
  Widget build(BuildContext context) {
    final deps = context.deps, window = context.window, engine = context.read<EngineCubit>();
    void ready() => engine.dismiss();
    void start() => startEngine(deps);
    final sessions = context.select((SessionsCubit c) => c.state.where((s) => s.ref.node == 'mac').length);
    final place = context.win((w) => w.place?.name) ?? 'the folder';
    final (icon, title, text, buttons) = switch (state) {
      EngineState.starting => (
        Ic.server,
        'Starting the engine…',
        'Sessions appear in a moment.',
        const <(String, VoidCallback)>[],
      ),
      EngineState.failed => (
        Ic.error,
        'The engine did not start',
        engine.trouble,
        [('Show log', () => showEngineLog(window, engine)), ('Try again', start)],
      ),
      EngineState.stopped => (
        Ic.server,
        'The engine is stopped',
        'No agents or terminals are running.',
        [('Start engine', start)],
      ),
      EngineState.tooOld => (
        Ic.update,
        'The engine needs a restart',
        '$sessions sessions will stop. Chats can be resumed.',
        [('Not now', () => engine.show(EngineState.older)), ('Restart engine', start)],
      ),
      EngineState.noAccess => (
        Ic.lock,
        'Playdown cannot read “$place”',
        'Allow it under Files and Folders.',
        [('Close', ready), ('Open System Settings', () => openPrivacy(deps, window))],
      ),
      EngineState.dataDamaged => (
        Ic.warn,
        'Engine data was damaged',
        [
          'It started again empty. Pair your devices again.',
          if (engine.troublePath.isNotEmpty) 'The old file: ${engine.troublePath}',
        ].join('\n'),
        [('OK', ready)],
      ),
      _ => (
        Ic.update,
        'Engine data is from a newer version',
        'Update Playdown to open it.',
        [('Check for update', ready)],
      ),
    };
    return ColoredBox(
      color: PdColors.bg,
      child: Center(
        child: SingleChildScrollView(
          padding: const EdgeInsets.all(24),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              PdIcon(
                icon,
                size: 26,
                color: state == EngineState.failed || state == EngineState.dataDamaged ? Ink.warn : Ink.muted,
              ),
              const SizedBox(height: 12),
              Semantics(liveRegion: true, child: Text(title, style: Tx.title)),
              const SizedBox(height: 4),
              Text(text, style: Tx.rowMuted, textAlign: TextAlign.center),
              if (buttons.isNotEmpty) ...[
                const SizedBox(height: 14),
                Row(
                  mainAxisSize: MainAxisSize.min,
                  spacing: 8,
                  children: [
                    for (final (i, (name, run)) in buttons.indexed)
                      Btn(name, onTap: run, kind: i == buttons.length - 1 ? BtnKind.primary : BtnKind.plain),
                  ],
                ),
              ],
            ],
          ),
        ),
      ),
    );
  }
}
