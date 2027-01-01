// The parts of the app that do not know about native windows: the container
// with every cubit, and what is inside one window. Tests start here.

import 'package:flutter/widgets.dart';
import 'package:material_ui/material_ui.dart' show Material, MaterialApp, MaterialPageRoute, MaterialType;
import 'package:playdown_mobile/app/di/app_deps.dart' show appDeps;
import 'package:playdown_mobile/app/di/di.dart';
import 'package:playdown_mobile/data/sync/chat_sync.dart' show ChatSyncHub;
import 'package:playdown_mobile/data/sync/store.dart' show ChatStore;
import 'package:playdown_mobile/features/composer/voice.dart' show VoiceEngine;

import '../chat/composer_menus.dart' show DeskNavigator;
import '../commands/commands.dart';
import '../data/caps.dart';
import '../data/sample/engine.dart';
import '../kit/kit.dart';
import '../settings/settings.dart';
import '../state/access.dart';
import '../state/accounts.dart';
import '../state/commands.dart';
import '../state/files.dart';
import '../state/keep.dart';
import '../state/settings.dart';
import '../state/dictation.dart';
import '../state/lost.dart';
import '../state/own_use.dart';
import '../state/setup.dart';
import '../state/shell_command.dart';
import '../state/skills.dart';
import '../state/terminals.dart';
import '../state/tools.dart';
import '../state/window.dart';
import '../state/windows.dart';
import '../state/work.dart';
import '../voice/voice.dart';
import 'notices.dart';
import 'work_window.dart';

/// Everything the app is made of: the phone app's own container (its chat
/// needs it) and ours over it.
Deps desktopDeps([List<Setup> setups = const []]) => appDeps([
  if (withSample) _sample,
  (deps) {
    deps
      ..lazy<ChatSyncHub>((d) {
        final engine = d.read<SessionSource>();
        // No store on disk: the engine is on this computer.
        return ChatSyncHub(store: Future<ChatStore>.error('none')..ignore(), linkOf: engine.linkOf);
      })
      ..lazy<VoiceEngine>(DictationButton.new)
      ..lazy<Microphone>((_) => Microphone())
      ..lazy<DictationCubit>((d) => DictationCubit(d.read<VoiceCubit>(), d.read<Microphone>()))
      ..lazy<SessionsCubit>((d) => SessionsCubit(d.read<SessionSource>()))
      ..lazy<Keep>((_) => Keep())
      ..lazy<SettingsCubit>((d) => SettingsCubit(d.read<Keep>()))
      ..lazy<ShortcutsCubit>((d) => ShortcutsCubit(d.read<Keep>()))
      ..lazy<Commands>((d) => allCommands(d.read<Caps>()))
      ..lazy<NativeWindows>((_) => NativeWindows())
      ..lazy<WindowsCubit>(WindowsCubit.new)
      ..lazy<Notices>(Notices.new)
      ..keyed<WindowCubit, String>(WindowCubit.new);
    registerTheme(deps);
  },
  ...setups,
]);

/// The made-up ones, in place of an engine.
void _sample(Deps deps) {
  deps
    ..lazy<Caps>((_) => Caps())
    ..lazy<SampleEngine>((d) {
      final e = SampleEngine(group: d.read<Caps>().group);
      d.onClose(e.dispose);
      return e;
    })
    ..lazy<SessionSource>((d) => d.read<SampleEngine>())
    ..lazy<HistoryCubit>((d) => HistoryCubit(group: d.read<Caps>().group))
    ..lazy<DevicesCubit>((d) => DevicesCubit(group: d.read<Caps>().group))
    ..lazy<AccessCubit>((d) => AccessCubit(d.read<DevicesCubit>(), group: d.read<Caps>().group))
    ..lazy<AccountsCubit>((_) => AccountsCubit())
    ..lazy<VoiceCubit>((_) => VoiceCubit())
    ..lazy<UpdatesCubit>((_) => UpdatesCubit())
    ..lazy<SetupCubit>((_) => SetupCubit())
    ..lazy<LostCubit>((_) => LostCubit())
    ..lazy<SkillsCubit>((_) => SkillsCubit())
    ..lazy<LoadsCubit>((_) => LoadsCubit())
    ..lazy<OwnUseCubit>((_) => OwnUseCubit())
    ..lazy<ShellCommand>((_) => ShellCommand())
    ..lazy<LimitsCubit>((_) => LimitsCubit())
    ..lazy<PlacesCubit>((d) => PlacesCubit(group: d.read<Caps>().group))
    ..lazy<EngineCubit>((_) => EngineCubit())
    ..lazy<FilesCubit>((d) => FilesCubit()..keep = d.read<Keep>())
    ..lazy<TerminalsCubit>((d) => TerminalsCubit(d.read<FilesCubit>()));
}

/// The content of window [info], from its MaterialApp down.
class WindowContent extends StatelessWidget {
  const WindowContent(this.info, {super.key});

  final WindowInfo info;

  @override
  Widget build(BuildContext context) {
    // Settings are in the colour of the window they are about.
    final of = switch (info.kind) {
      WindowKind.work => info.id,
      WindowKind.settings => context.select((WindowsCubit _) => context.read<WindowsCubit>().frontWork ?? ''),
    };
    final accent = Accent(context.select((SettingsCubit s) => s.get(WindowsCubit.colourOf(of))));
    return MaterialApp(
      debugShowCheckedModeBanner: false,
      scrollBehavior: const DeskScroll(),
      theme: PaletteHost.themeOf(context, accent.main),
      // Both above the Navigator, so that menus and dialogs have them too.
      builder: (context, _) => AccentScope(
        accent: accent,
        child: WindowScope(
          id: info.id,
          child: _Zoomed(
            child: DeskNavigator(
              onGenerateRoute: (to) => MaterialPageRoute(settings: to, builder: _page),
            ),
          ),
        ),
      ),
    );
  }

  Widget _page(BuildContext context) => Material(
    type: MaterialType.transparency,
    child: DefaultTextStyle(
      style: Tx.body,
      child: switch (info.kind) {
        WindowKind.work => const WorkWindow(),
        WindowKind.settings => const _Settings(),
      },
    ),
  );
}

class _Settings extends StatelessWidget {
  const _Settings();

  @override
  Widget build(BuildContext context) => CommandKeys(
    child: Focus(
      autofocus: true,
      child: WindowCanvas(
        child: Stack(
          children: [
            Positioned.fill(child: SettingsWindow(section: context.select((WindowsCubit w) => w.state.settings))),
            const Positioned.fill(child: PopupLayer()),
          ],
        ),
      ),
    ),
  );
}

/// Zoom in, zoom out: the whole window larger or smaller.
class _Zoomed extends StatelessWidget {
  const _Zoomed({required this.child});

  final Widget child;

  @override
  Widget build(BuildContext context) {
    final zoom = context.select((SettingsCubit s) => s.get(Settings.zoom));
    // The same widgets at 100% too: else everything in the window would start anew.
    final media = MediaQuery.of(context), size = media.size / zoom;
    return MediaQuery(
      data: media.copyWith(size: size),
      child: SizedBox.expand(
        child: FittedBox(
          fit: BoxFit.fill,
          child: SizedBox.fromSize(size: size, child: child),
        ),
      ),
    );
  }
}
