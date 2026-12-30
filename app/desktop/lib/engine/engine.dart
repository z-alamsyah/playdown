// The engine in place of the sample. It is a setting which one the app talks
// to (program.dart); everything else is the same.

import 'package:playdown_mobile/app/di/di.dart';
import 'package:playdown_mobile/features/composer/voice.dart' show VoiceEngine;

import '../dialogs/quit.dart' show QuitSettings;
import '../state/access.dart';
import '../state/accounts.dart';
import '../state/files.dart';
import '../state/keep.dart';
import '../state/settings.dart';
import '../state/setup.dart';
import '../state/skills.dart';
import '../state/terminals.dart';
import '../state/tools.dart';
import '../state/window.dart';
import '../state/windows.dart';
import '../state/work.dart';
import '../data/caps.dart';
import 'access.dart';
import 'files.dart';
import 'lists.dart';
import 'local.dart';
import 'program.dart';
import 'sessions.dart';
import 'settings.dart';
import 'setup.dart';
import 'terminals.dart';
import 'tools.dart';

export 'local.dart';
export 'program.dart';

/// For `desktopDeps`: the cubits that ask [program].
List<Setup> engineSetups(EngineProgram program) => [
  make<LocalEngine>((d) {
    final e = LocalEngine(program);
    d.onClose(e.link.dispose);
    return e;
  }),
  // Groups come after the first engine.
  make<Caps>((_) => const Caps(group: false, imports: false)),
  make<SettingsCubit>((d) => LiveSettings(d.read<LocalEngine>(), d.read<Keep>())),
  make<AccessCubit>((d) => LiveAccess(d.read<LocalEngine>(), d.read<DevicesCubit>())),
  make<AccountsCubit>((d) => LiveAccounts(d.read<LocalEngine>())),
  make<VoiceCubit>((d) => LiveVoice(d.read<LocalEngine>())),
  make<UpdatesCubit>((d) => LiveUpdates(d.read<LocalEngine>(), d.read<EngineCubit>())),
  make<VoiceEngine>((_) => NoVoice()),
  make<SkillsCubit>((d) => LiveSkills(d.read<LocalEngine>())),
  make<SetupCubit>((d) {
    final windows = d.read<WindowsCubit>(), files = d.read<FilesCubit>(), engine = d.read<LocalEngine>();
    return LiveSetup(engine, () {
      final front = windows.frontWork;
      return front == null ? null : d.read<WindowCubit>(front).state.place;
    }, (path) => files.state.entries.any((e) => e.value.drafts.keys.any((f) => engine.pathOf(e.key, f) == path)));
  }),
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
  make<LimitsCubit>((d) => LiveLimits(d.read<LocalEngine>(), d.read<AccountsCubit>())),
];

/// Starts the engine. First everything that listens to it is there, the one
/// that holds it before the others.
void startWithEngine(Deps deps) {
  final engine = deps.read<EngineCubit>();
  deps
    ..read<SessionsCubit>()
    ..read<TerminalsCubit>()
    ..read<FilesCubit>()
    ..read<SettingsCubit>()
    ..read<DevicesCubit>()
    ..read<AccessCubit>()
    ..read<PlacesCubit>()
    ..read<HistoryCubit>()
    ..read<LoadsCubit>()
    ..read<LimitsCubit>()
    ..read<AccountsCubit>();
  engine.start();
}
