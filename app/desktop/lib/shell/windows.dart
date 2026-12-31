// The native windows. The ONLY file that uses Flutter's window API, which is
// internal in 3.50.4 and will change: everything else asks WindowsCubit and
// NativeWindows (lib/state/windows.dart).
//
// The Mac side is macos/Runner/AppDelegate.swift: it lets our title bar take
// the place of the native one, drags and zooms.
// ignore_for_file: invalid_use_of_internal_member, implementation_imports

import 'dart:async';
import 'dart:io' show Platform;
import 'dart:ui' show AppExitType;

import 'package:flutter/services.dart';
import 'package:flutter/src/foundation/_features.dart' as features;
import 'package:flutter/src/widgets/_window.dart';
import 'package:flutter/src/widgets/_window_macos.dart' show BaseWindowControllerMacOS;
import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../commands/commands.dart';
import '../data/models.dart' show Place;
import '../data/sample/data.dart';
import '../dialogs/dialogs.dart';
import '../engine/at_login.dart';
import '../engine/engine.dart';
import '../kit/kit.dart';
import '../state/commands.dart';
import '../state/dictation.dart';
import '../state/drops.dart';
import '../state/keep.dart';
import '../state/window.dart';
import '../state/windows.dart';
import '../state/work.dart';
import 'app.dart';
import 'microphone.dart';
import 'notices.dart';
import 'pace.dart';

/// Starts the app with the windows of last time, or one on the sample folder.
void runPlaydown() {
  features.isWindowingEnabled = true;
  PacedBinding();
  // Carets stand still, here and in the editor (third_party/re_editor). Each
  // blink draws the whole window, for as long as a field has the focus.
  EditableText.debugDeterministicCursor = true;
  final engine = EngineProgram.find();
  final deps = desktopDeps([
    make<NativeWindows>(_MacWindows.new),
    // The sample and the engine each have their own folders and tabs.
    make<Keep>((_) {
      final keep = Keep(Keep.place(engine == null ? 'desktop' : 'engine')), person = Platform.environment['HOME'];
      if (engine != null && person != null) {
        takeOver(keep, person: person, home: engine.home, commands: allCommands);
      }
      return keep;
    }),
    // The sample never listens.
    if (engine != null) ...[
      ...engineSetups(engine, icon: IconAtLogin.find()),
      make<Microphone>((_) => MacMicrophone()),
    ],
  ]);
  if (engine != null) startWithEngine(deps);
  final windows = deps.read<WindowsCubit>();
  if (!windows.openKept()) windows.openWork(withSample && engine == null ? webApp : null);
  final notices = deps.read<Notices>();
  // A notification of the menu bar's icon was clicked, and that opened the app.
  if (Platform.environment['PLAYDOWN_OPEN'] case final id?) notices.openSoon(id);
  runWidget(
    DepsScope(
      deps: deps,
      child: const PaletteHost(child: AppMenus(child: _Windows())),
    ),
  );
}

class _MacWindows extends NativeWindows {
  _MacWindows(this._deps);

  final Deps _deps;
  static const _channel = MethodChannel('playdown/window');

  final Map<String, WindowController> _open = {};

  Future<void> _do(String what, String id, [Map<String, Object> more = const {}]) async {
    final c = _open[id];
    if (c is! BaseWindowControllerMacOS) return;
    await _channel.invokeMethod<void>(what, {'window': (c as BaseWindowControllerMacOS).windowHandle.address, ...more});
  }

  @override
  void drag(String id) => _do('drag', id);
  @override
  void zoom(String id) => _do('zoom', id);
  @override
  void minimize(String id) => _open[id]?.setMinimized(true);
  @override
  void focus(String id) => _open[id]?.activate();
  @override
  Future<bool> openUrl(String url) async => await _channel.invokeMethod<bool>('openUrl', {'url': url}) ?? false;
  @override
  Future<bool> reveal(String path) async => await _channel.invokeMethod<bool>('reveal', {'path': path}) ?? false;
  @override
  Future<bool> openFile(String path) async => await _channel.invokeMethod<bool>('openFile', {'path': path}) ?? false;
  @override
  bool get picksFolders => true;
  @override
  Future<String?> pickFolder() => _channel.invokeMethod<String>('pickFolder');
  @override
  Future<Pasted?> pasted() => _files('pasted');
  @override
  Future<Pasted?> pickFiles(int limit) => _files('pickFiles', {'limit': limit});

  Future<Pasted?> _files(String how, [Map<String, Object>? more]) async {
    final got = await _channel.invokeMapMethod<String, Object?>(how, more);
    if (got == null) return null;
    return Pasted(
      pictures: [
        for (final p in (got['pictures'] as List).cast<Map<Object?, Object?>>())
          (p['name'] as String, p['bytes'] as Uint8List),
      ],
      paths: (got['paths'] as List).cast(),
    );
  }

  @override
  void notify(String id, String title, String body, {bool front = false}) =>
      unawaited(_channel.invokeMethod<void>('notify', {'id': id, 'title': title, 'body': body, 'front': front}));
  @override
  Future<void> menuBar(List<String> args) => _channel.invokeMethod<void>('menuBar', {'args': args});
  @override
  void forgetFrame(String id) => unawaited(_channel.invokeMethod<void>('forgetFrame', {'name': id}));
  @override
  void quit() {
    _deps.read<Keep>().write();
    unawaited(ServicesBinding.instance.exitApplication(AppExitType.required));
  }
}

/// One native window for each in WindowsCubit.
class _Windows extends StatefulWidget {
  const _Windows();

  @override
  State<_Windows> createState() => _WindowsState();
}

class _WindowsState extends State<_Windows> with Listens {
  late final _native = context.read<NativeWindows>() as _MacWindows;
  late final WindowsCubit _cubit = context.read<WindowsCubit>();
  final List<_Win> _shown = [];

  @override
  void initState() {
    super.initState();
    listen((WindowsCubit c) => c.state.all, (_, all) => setState(() => _follow(all)), now: true);
    // ⌘Q in the menu and Quit in the Dock ask here as well.
    _MacWindows._channel.setMethodCallHandler((call) async {
      switch (call.method) {
        case 'dropped':
          final a = call.arguments as Map;
          for (final MapEntry(:key, :value) in _native._open.entries) {
            if (value is! BaseWindowControllerMacOS) continue;
            if ((value as BaseWindowControllerMacOS).windowHandle.address != a['window']) continue;
            FinderDrops.dropped(key, Offset(a['x'] as double, a['y'] as double), (a['paths'] as List).cast());
          }
        case 'open':
          _openAll(((call.arguments as Map)['paths'] as List).cast());
        case 'notified':
          context.read<Notices>().open('${(call.arguments as Map)['id']}');
        case 'quit':
          final id = _cubit.state.active;
          if (id == null) return _native.quit();
          _native.focus(id);
          await requestQuit(CommandContext(context.deps, id));
      }
    });
    unawaited(_MacWindows._channel.invokeListMethod<String>('toOpen').then((paths) => _openAll(paths ?? const [])));
  }

  /// Folders from outside, each in a window of its own; the start screen makes
  /// room for one.
  Future<void> _openAll(List<String> paths) async {
    if (paths.isEmpty || !mounted) return;
    final places = context.read<PlacesCubit>(), engine = context.read<EngineCubit>();
    // It says where links lead.
    if (engine.state == EngineState.starting) {
      await engine.stream
          .firstWhere((s) => s != EngineState.starting)
          .timeout(const Duration(seconds: 20), onTimeout: () => engine.state);
    }
    for (final path in paths) {
      final Place place;
      try {
        place = await places.real(Place(thisNode, path));
      } on Refused {
        continue;
      }
      if (!mounted) return;
      final there = _cubit.windowOf(place);
      final front = _cubit.frontWork, empty = front == null ? null : context.read<WindowCubit>(front);
      if (there != null) {
        _native.focus(there);
      } else if (empty != null && empty.state.place == null) {
        await openPlace(empty, place, context.deps);
        if (!mounted) return;
        _native.focus(front!);
      } else {
        _cubit.openWork(place);
      }
    }
  }

  void _follow(List<WindowInfo> all) {
    for (final w in [..._shown]) {
      if (all.any((i) => i.id == w.info.id)) continue;
      _shown.remove(w);
      _native._open.remove(w.info.id);
      // After the frame that takes its content away.
      WidgetsBinding.instance.addPostFrameCallback((_) => w.controller.destroy());
    }
    for (final info in all) {
      if (_shown.any((w) => w.info.id == info.id)) continue;
      final w = _Win(info, this);
      _shown.add(w);
      _native._open[info.id] = w.controller;
      _native._do('style', info.id, {'bar': Sz.titleBar, 'lights': 13.0, 'name': info.id});
    }
  }

  @override
  Widget build(BuildContext context) => ViewCollection(
    views: [
      for (final w in _shown)
        Window(
          key: ValueKey(w.info.id),
          controller: w.controller,
          child: _Titled(info: w.info, controller: w.controller, child: WindowContent(w.info)),
        ),
    ],
  );
}

class _Win with WindowControllerDelegate {
  _Win(this.info, this.host) {
    final work = info.kind == WindowKind.work;
    controller = WindowController(
      size: work ? const Size(Sz.windowWidth, Sz.windowHeight) : const Size(Sz.settingsWidth, Sz.settingsHeight),
      constraints: work ? const BoxConstraints(minWidth: Sz.windowMinWidth, minHeight: Sz.windowMinHeight) : null,
      title: 'Playdown',
      delegate: this,
    );
    controller.addListener(_changed);
  }

  final WindowInfo info;
  final _WindowsState host;
  late final WindowController controller;

  void _changed() {
    if (!controller.isDestroyed && controller.isActivated) host._cubit.activated(info.id);
  }

  // The red light. The window goes when the cubit says so.
  @override
  void onWindowCloseRequested(WindowController controller) => requestClose(host.context.deps, info.id);
}

/// The name in the Window menu and Mission Control.
class _Titled extends StatelessWidget {
  const _Titled({required this.info, required this.controller, required this.child});

  final WindowInfo info;
  final WindowController controller;
  final Widget child;

  @override
  Widget build(BuildContext context) {
    final String title;
    if (info.kind == WindowKind.settings) {
      title = 'Settings';
    } else {
      final place = context.select((WindowCubit w) => w.state.place, info.id);
      title = place == null ? 'Playdown' : context.read<DevicesCubit>().placeName(place);
    }
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (context.mounted && controller.title != title) controller.setTitle(title);
    });
    return child;
  }
}
