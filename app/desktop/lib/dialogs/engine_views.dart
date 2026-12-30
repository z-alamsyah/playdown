// What the engine has to say: a band while work can go on, the whole middle
// of the window while it cannot (board O2-Engine).

import 'dart:async';

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../data/models.dart';
import '../kit/kit.dart';
import '../state/window.dart';
import '../state/work.dart';

/// Shows the starting state, and the ready one a moment later.
void startEngine(Deps deps) {
  final engine = deps.read<EngineCubit>()..show(EngineState.starting);
  Timer(const Duration(milliseconds: 1500), () {
    if (!engine.isClosed && engine.state == EngineState.starting) engine.show(EngineState.ready);
  });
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
  deps.read<EngineCubit>().show(EngineState.stopped);
  return true;
}

/// 'Restart into 1.1.0?'; true when it was done.
Future<bool> restartApp(WindowCubit window, String version) => askFirst(
  window,
  title: 'Restart into $version?',
  text: 'Every Playdown window closes and opens again. The engine keeps your sessions running.',
  yes: 'Restart',
  no: 'Later',
);

const _log = '''
10:41:58  playdown-engine 0.9.2
10:41:58  data folder ~/.playdown
10:41:58  6 sessions, 5 terminals
10:41:59  listening on 127.0.0.1:7423
10:42:01  window 1 connected
10:42:03  mini connected, direct, 18 ms''';

const _failedLog = '''
10:42:01  playdown-engine 0.9.2
10:42:01  data folder ~/.playdown
10:42:01  port 7423 is in use by “node” (4121)
10:42:01  stopped''';

void showEngineLog(WindowCubit window, {bool failed = false}) => window.open(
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
        child: Text(failed ? _failedLog : _log, style: mono(12, color: Ink.terminalText)),
      ),
    ),
  ),
);

/// Under the title bar while the engine has something to say; no height else.
class EngineBand extends StatelessWidget {
  const EngineBand({super.key});

  @override
  Widget build(BuildContext context) {
    final engine = context.watch<EngineCubit>(), s = engine.state;
    if (s == EngineState.ready || s.covers) return const SizedBox.shrink();
    void ready() => engine.show(EngineState.ready);
    final (text, action, run) = switch (s) {
      EngineState.reconnecting => (
        'Not connected to the engine. Reconnecting… What you see may be out of date.',
        'Try now',
        ready,
      ),
      EngineState.restarted => ('The engine stopped unexpectedly and was restarted.', null, ready),
      EngineState.updateWaiting => (
        'An engine update is waiting until no sessions are open.',
        'Restart now',
        () => startEngine(context.deps),
      ),
      EngineState.diskFull => ('Disk full: CPU and memory history stopped. Sessions keep running.', null, ready),
      _ => (
        'The engine is older than this app. Some things are hidden.',
        'Restart engine',
        () => startEngine(context.deps),
      ),
    };
    return Semantics(
      liveRegion: true,
      child: Container(
        color: PdColors.warnC,
        padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 6),
        constraints: const BoxConstraints(minHeight: 34),
        child: Row(
          spacing: 10,
          children: [
            PdIcon(Ic.warn, size: 16, color: Ink.warn),
            Expanded(child: Text(text, style: Tx.row)),
            if (action != null)
              Btn(action, small: true, onTap: run)
            else
              IconBtn(Ic.close, 'Close', size: 13, width: 22, height: 22, onTap: run),
          ],
        ),
      ),
    );
  }
}

/// In place of everything between the title bar and the status bar while
/// EngineState.covers.
class EngineCover extends StatelessWidget {
  const EngineCover({super.key, required this.state});

  final EngineState state;

  @override
  Widget build(BuildContext context) {
    final deps = context.deps, window = context.window, engine = context.read<EngineCubit>();
    void ready() => engine.show(EngineState.ready);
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
        'Port 7423 is in use by another program.',
        [('Show log', () => showEngineLog(window, failed: true)), ('Try again', start)],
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
        [('Open System Settings', ready)],
      ),
      EngineState.dataDamaged => (
        Ic.warn,
        'Engine data was damaged',
        'It started again empty. Pair your devices again.',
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
