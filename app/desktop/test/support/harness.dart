// Shows a whole window or one widget in a test, with the Mac's own fonts, and
// saves pictures of it. README.md, "How to check".
//
//   testWidgets('…', (tester) async {
//     final app = await pumpWindow(tester);              // the shell, 1440 x 876
//     await app.shot('files-main');                      // → $PD_SHOTS/files-main.png
//     await tester.tap(find.text('Outline'));
//     await app.settle();
//     expect(app.window.state.fileView('src/api/paging.ts').outline, isTrue);
//   });

import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/foundation.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart' show Material, MaterialApp;
import 'package:playdown_desktop/data/models.dart';
import 'package:playdown_desktop/data/sample/data.dart';
import 'package:playdown_desktop/kit/kit.dart';
import 'package:playdown_desktop/shell/app.dart';
import 'package:playdown_desktop/state/commands.dart';
import 'package:playdown_desktop/state/settings.dart';
import 'package:playdown_desktop/state/window.dart';
import 'package:playdown_desktop/state/windows.dart';
import 'package:playdown_mobile/app/di/di.dart';

export 'package:playdown_desktop/data/sample/data.dart';
export 'package:playdown_desktop/state/settings.dart';
export 'package:playdown_desktop/state/window.dart';

bool _fonts = false;

/// San Francisco, Menlo and the emoji of this Mac, under the names the app
/// uses. Without it flutter_test draws boxes.
Future<void> loadMacFonts() async {
  if (_fonts) return;
  _fonts = true;
  const all = {
    'CupertinoSystemText': '/System/Library/Fonts/SFNS.ttf',
    'CupertinoSystemDisplay': '/System/Library/Fonts/SFNS.ttf',
    'Menlo': '/System/Library/Fonts/Menlo.ttc',
    '.AppleSystemUIFontMonospaced': '/System/Library/Fonts/SFNSMono.ttf',
    'Apple Color Emoji': '/System/Library/Fonts/Apple Color Emoji.ttc',
  };
  for (final MapEntry(:key, :value) in all.entries) {
    final file = File(value);
    if (!file.existsSync()) continue;
    await (FontLoader(key)..addFont(Future.value(ByteData.sublistView(file.readAsBytesSync())))).load();
  }
  await (FontLoader('MaterialIcons')..addFont(rootBundle.load('fonts/MaterialIcons-Regular.otf'))).load();
}

/// What a test holds: the app's container, a window, and the camera.
class TestApp {
  TestApp._(this.tester, this.deps, this.windowId);

  final WidgetTester tester;
  final Deps deps;
  final String windowId;
  final _camera = GlobalKey();

  T read<T extends Object>([Object? key]) => deps.read<T>(key);
  WindowCubit get window => deps.read<WindowCubit>(windowId);
  bool run(String command) => deps.read<Commands>().run(command, CommandContext(deps, windowId));

  /// Lets changes arrive and be drawn. (Not pumpAndSettle: a working session
  /// has a mark that never stops turning.)
  Future<void> settle([Duration more = const Duration(milliseconds: 300)]) async {
    for (var i = 0; i < 4; i++) {
      await tester.pump();
    }
    await tester.pump(more);
    await tester.pump();
  }

  /// Saves $PD_SHOTS/[name].png; does nothing when that is not set.
  Future<void> shot(String name, {double scale = 1}) async {
    final folder = Platform.environment['PD_SHOTS'];
    if (folder == null || folder.isEmpty) return;
    final box = _camera.currentContext!.findRenderObject()! as RenderRepaintBoundary;
    await tester.runAsync(() async {
      final image = await box.toImage(pixelRatio: scale);
      final png = await image.toByteData(format: ui.ImageByteFormat.png);
      image.dispose();
      Directory(folder).createSync(recursive: true);
      File('$folder/$name.png').writeAsBytesSync(png!.buffer.asUint8List());
    });
  }
}

/// One window of the app, filled with the sample. [place] null: the start
/// screen. [kind] settings: the Settings window, on [section].
Future<TestApp> pumpWindow(
  WidgetTester tester, {
  Size size = const Size(Sz.windowWidth, Sz.windowHeight),
  Place? place = webApp,
  ThemePick theme = ThemePick.dark,
  WindowKind kind = WindowKind.work,
  String section = 'General',
  List<Setup> setups = const [],

  /// The second window of the design, on Mac mini's api.
  bool secondWindow = false,

  /// Paints lights where the native ones are, for comparing pictures.
  bool lights = true,
}) async {
  final deps = await _start(tester, size, theme, setups);
  final windows = deps.read<WindowsCubit>();
  var id = windows.openWork(place);
  if (secondWindow) windows.openWork(apiMini);
  if (kind == WindowKind.settings) {
    windows.openSettings(section);
    id = 'settings';
  } else {
    windows.activated(id);
  }
  final info = windows.state.all.firstWhere((w) => w.id == id);
  final app = TestApp._(tester, deps, id);
  await tester.pumpWidget(
    _frame(
      app,
      Stack(
        textDirection: TextDirection.ltr,
        children: [
          Positioned.fill(child: WindowContent(info)),
          if (lights) const Positioned(left: 13, top: 14, child: IgnorePointer(child: _Lights())),
        ],
      ),
    ),
  );
  await app.settle();
  return app;
}

/// One widget alone, in the middle of [size], inside a window's scope: it can
/// use context.window, menus and popups as in the app.
Future<TestApp> pumpPiece(
  WidgetTester tester,
  Widget child, {
  Size size = const Size(600, 400),
  Place? place = webApp,
  ThemePick theme = ThemePick.dark,
  List<Setup> setups = const [],
  bool fill = false,
}) async {
  final deps = await _start(tester, size, theme, setups);
  final id = deps.read<WindowsCubit>().openWork(place);
  final app = TestApp._(tester, deps, id);
  await tester.pumpWidget(
    _frame(
      app,
      Builder(
        builder: (context) => MaterialApp(
          debugShowCheckedModeBanner: false,
          scrollBehavior: const DeskScroll(),
          theme: PaletteHost.themeOf(context, PdColors.primary),
          builder: (_, child) => WindowScope(id: id, child: child!),
          home: Material(
            color: PdColors.bg,
            child: DefaultTextStyle(
              style: Tx.body,
              child: WindowCanvas(
                child: fill ? SizedBox.expand(child: child) : Center(child: child),
              ),
            ),
          ),
        ),
      ),
    ),
  );
  await app.settle();
  return app;
}

Future<Deps> _start(WidgetTester tester, Size size, ThemePick theme, List<Setup> setups) async {
  debugDefaultTargetPlatformOverride = TargetPlatform.macOS;
  await tester.runAsync(loadMacFonts);
  tester.view
    ..physicalSize = size
    ..devicePixelRatio = 1;
  final deps = desktopDeps(setups);
  deps.read<SettingsCubit>().set(Settings.theme, theme);
  addTearDown(() {
    tester.view.reset();
    return deps.close();
  });
  return deps;
}

Widget _frame(TestApp app, Widget child) => DepsScope(
  deps: app.deps,
  child: PaletteHost(
    child: RepaintBoundary(key: app._camera, child: child),
  ),
);

/// Like testWidgets, and cleans up what a window leaves running: the mark that
/// turns, timers of the chat, the platform.
void testWindow(String name, Future<void> Function(WidgetTester tester) body) => testWidgets(name, (tester) async {
  // Real shadows; flutter_test draws hard black ones.
  debugDisableShadows = false;
  try {
    await body(tester);
    await tester.pumpWidget(const SizedBox());
    // The chat hub keeps a chat a minute after it was last shown.
    await tester.pump(const Duration(seconds: 61));
  } finally {
    debugDefaultTargetPlatformOverride = null;
    debugDisableShadows = true;
  }
});

Future<void> press(
  WidgetTester tester,
  LogicalKeyboardKey key, {
  bool meta = false,
  bool shift = false,
  bool alt = false,
  bool control = false,
}) async {
  final held = [
    if (control) LogicalKeyboardKey.controlLeft,
    if (meta) LogicalKeyboardKey.metaLeft,
    if (alt) LogicalKeyboardKey.altLeft,
    if (shift) LogicalKeyboardKey.shiftLeft,
  ];
  for (final k in held) {
    await tester.sendKeyDownEvent(k);
  }
  await tester.sendKeyEvent(key);
  for (final k in held.reversed) {
    await tester.sendKeyUpEvent(k);
  }
}

/// The text field with this name.
Finder field(String name) => find.descendant(
  of: find.byWidgetPredicate((w) => w is Semantics && w.properties.label == name),
  matching: find.byType(EditableText),
);

class _Lights extends StatelessWidget {
  const _Lights();

  @override
  Widget build(BuildContext context) => Row(
    textDirection: TextDirection.ltr,
    spacing: 8,
    children: [
      for (final c in const [0xFFFF5F57, 0xFFFEBC2E, 0xFF28C840])
        SizedBox.square(
          dimension: 12,
          child: DecoratedBox(
            decoration: BoxDecoration(color: Color(c), shape: BoxShape.circle),
          ),
        ),
    ],
  );
}
