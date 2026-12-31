// The engine in place of the sample. It is a setting which one the app talks
// to (program.dart); everything else is the same.

import 'package:playdown_mobile/app/di/di.dart';

import '../dialogs/quit.dart' show QuitSettings;
import '../state/access.dart';
import '../state/accounts.dart';
import '../state/files.dart';
import '../state/keep.dart';
import '../state/lost.dart';
import '../state/own_use.dart';
import '../state/settings.dart';
import '../state/setup.dart';
import '../state/shell_command.dart';
import '../state/skills.dart';
import '../state/terminals.dart';
import '../state/tools.dart';
import '../state/window.dart';
import '../state/windows.dart';
import '../state/work.dart';
import '../data/caps.dart';
import '../data/sample/data.dart' show thisNode;
import '../settings/general.dart' show GeneralSettings;
import '../voice/voice.dart' show VoiceSettings;
import 'access.dart';
import 'at_login.dart';
import 'files.dart';
import 'group.dart';
import 'lists.dart';
import 'local.dart';
import 'lost.dart';
import 'names.dart';
import 'own_use.dart';
import 'program.dart';
import 'sessions.dart';
import 'settings.dart';
import 'setup.dart';
import 'shell_command.dart';
import 'terminals.dart';
import 'tools.dart';

export 'before.dart';
export 'local.dart';
export 'program.dart';

/// For `desktopDeps`: the cubits that ask [program]. [icon]: the one that starts
/// at login, where there is one.
List<Setup> engineSetups(EngineProgram program, {IconAtLogin? icon}) => [
  make<LocalEngine>((_) => LocalEngine(program)),
  make<Engines>((d) {
    final all = Engines(d.read<LocalEngine>());
    d.onClose(all.dispose);
    return all;
  }),
  make<Caps>((d) => LiveCaps(d.read<Engines>(), d.read<Keep>().took)),
  make<SettingsCubit>((d) => LiveSettings(d.read<LocalEngine>(), d.read<Keep>())),
  make<AccessCubit>((d) => LiveAccess(d.read<Engines>(), d.read<DevicesCubit>(), d.read<SettingsCubit>().troubles.add)),
  make<AccountsCubit>((d) => LiveAccounts(d.read<LocalEngine>())),
  make<VoiceCubit>(
    (d) => LiveVoice(
      d.read<LocalEngine>(),
      () => const [null, 'id', 'en'][d.read<SettingsCubit>().get(VoiceSettings.language)],
    ),
  ),
  make<UpdatesCubit>((d) => LiveUpdates(d.read<LocalEngine>(), d.read<EngineCubit>())),
  make<LostCubit>((d) => LiveLost(d.read<LocalEngine>())),
  make<SkillsCubit>((d) => LiveSkills(d.read<Engines>())),
  make<SetupCubit>((d) {
    final windows = d.read<WindowsCubit>(), files = d.read<FilesCubit>(), engine = d.read<LocalEngine>();
    return LiveSetup(
      engine,
      () {
        final front = windows.frontWork;
        return front == null ? null : d.read<WindowCubit>(front).state.place;
      },
      (path) => files.state.entries.any(
        (e) => e.key.node == thisNode && e.value.drafts.keys.any((f) => engine.pathOf(e.key, f) == path),
      ),
    );
  }),
  make<EngineCubit>((d) {
    final settings = d.read<SettingsCubit>();
    if (icon != null) {
      // Only what the engine has said: before that it is just not known.
      final sub = settings.stream.listen((all) {
        if (all[GeneralSettings.atLogin.id] case final bool on) icon.set(on, _iconArgs(program, d));
      });
      d.onClose(sub.cancel);
    }
    return LiveEngineCubit(d.read<LocalEngine>())
      ..keep = (() => settings.get(QuitSettings.background))
      ..menuBar = () => d.read<NativeWindows>().menuBar(_iconArgs(program, d));
  }),
  make<SessionNames>((d) => SessionNames(d.read<Keep>())),
  make<OwnUseCubit>((d) => LiveOwnUse(program.home, d.read<Keep>().file?.parent)),
  make<ShellCommand>((_) => LiveShellCommand()),
  make<SessionSource>((d) {
    final s = LiveSessions(d.read<Engines>(), d.read<SessionNames>());
    d.onClose(s.dispose);
    return s;
  }),
  make<TerminalsCubit>((d) => LiveTerminals(d.read<Engines>())),
  make<FilesCubit>((d) => LiveFiles(d.read<Engines>())..keep = d.read<Keep>()),
  make<DevicesCubit>((d) => LiveDevices(d.read<Engines>(), d.read<Keep>())),
  make<PlacesCubit>((d) => LivePlaces(d.read<Engines>(), d.read<Keep>())),
  make<HistoryCubit>((d) => LiveHistory(d.read<Engines>(), d.read<SessionNames>())),
  make<LoadsCubit>((d) => LiveLoads(d.read<Engines>())),
  make<LimitsCubit>((d) => LiveLimits(d.read<LocalEngine>(), d.read<AccountsCubit>())),
];

/// What the icon in the menu bar is started with.
List<String> _iconArgs(EngineProgram program, Deps d) => [program.socket, ?d.read<Keep>().file?.path];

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
    ..read<OwnUseCubit>()
    ..read<LimitsCubit>()
    ..read<VoiceCubit>()
    ..read<LostCubit>()
    ..read<AccountsCubit>();
  engine.start();
}
