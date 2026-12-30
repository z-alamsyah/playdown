// The engine in place of the sample. It is a setting which one the app talks
// to (program.dart); everything else is the same.

import 'package:playdown_mobile/app/di/di.dart';

import '../dialogs/quit.dart' show QuitSettings;
import '../state/files.dart';
import '../state/settings.dart';
import '../state/terminals.dart';
import '../state/work.dart';
import '../data/caps.dart';
import 'files.dart';
import 'lists.dart';
import 'local.dart';
import 'program.dart';
import 'sessions.dart';
import 'terminals.dart';

export 'local.dart';
export 'program.dart';

/// For `desktopDeps`: the cubits that ask [program].
List<Setup> engineSetups(EngineProgram program) => [
  make<LocalEngine>((d) {
    final e = LocalEngine(program);
    d.onClose(e.link.dispose);
    return e;
  }),
  // Groups come after the first engine; how Claude Code is set up it does not tell.
  make<Caps>((_) => const Caps(group: false, setup: false)),
  make<EngineCubit>((d) {
    final settings = d.read<SettingsCubit>();
    return LiveEngineCubit(d.read<LocalEngine>())..keep = () => settings.get(QuitSettings.background);
  }),
  make<SessionSource>((d) {
    final s = LiveSessions(d.read<LocalEngine>());
    d.onClose(s.dispose);
    return s;
  }),
  make<TerminalsCubit>((d) => LiveTerminals(d.read<LocalEngine>())),
  make<FilesCubit>((d) => LiveFiles(d.read<LocalEngine>())),
  make<DevicesCubit>((d) => LiveDevices(d.read<LocalEngine>())),
  make<PlacesCubit>((d) => LivePlaces(d.read<LocalEngine>())),
  make<HistoryCubit>((d) => LiveHistory(d.read<LocalEngine>())),
  make<LoadsCubit>((d) => LiveLoads(d.read<LocalEngine>())),
  make<LimitsCubit>((d) => LiveLimits(d.read<LocalEngine>())),
];

/// Starts the engine. First everything that listens to it is there, the one
/// that holds it before the others.
void startWithEngine(Deps deps) {
  final engine = deps.read<EngineCubit>();
  deps
    ..read<SessionsCubit>()
    ..read<TerminalsCubit>()
    ..read<FilesCubit>()
    ..read<DevicesCubit>()
    ..read<PlacesCubit>()
    ..read<HistoryCubit>()
    ..read<LoadsCubit>()
    ..read<LimitsCubit>();
  engine.start();
}
