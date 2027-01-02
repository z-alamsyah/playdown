// What the areas do together: settings that change the shell, closing a
// terminal, the keyboard in popups, files from Finder.

import 'package:flutter/gestures.dart' show PointerDeviceKind;
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:playdown_desktop/data/models.dart';
import 'package:playdown_desktop/files/files.dart';
import 'package:playdown_desktop/settings/general.dart';
import 'package:playdown_desktop/settings/tools.dart';
import 'package:playdown_desktop/shell/status_bar.dart';
import 'package:playdown_desktop/shell/title_bar.dart';
import 'package:playdown_desktop/state/drops.dart';
import 'package:playdown_desktop/state/files.dart';
import 'package:playdown_desktop/state/windows.dart';
import 'package:playdown_desktop/state/work.dart';
import 'package:playdown_desktop/kit/kit.dart';
import 'package:playdown_desktop/terminal/extras.dart';
import 'package:playdown_mobile/ui/chat/chat.dart' show Composer;

import 'support/harness.dart';

void main() {
  testWindow('the files column at the right', (t) async {
    final app = await pumpWindow(t);
    expect(t.getTopLeft(find.byType(FilesColumn)).dx, 0);
    app.read<SettingsCubit>().set(GeneralSettings.filesRight, true);
    await app.settle();
    expect(t.getTopRight(find.byType(FilesColumn)).dx, Sz.windowWidth);
    final was = app.window.state.leftWidth;
    await t.drag(find.bySemanticsLabel('Resize right column'), const Offset(-60, 0));
    await app.settle();
    expect(app.window.state.leftWidth, greaterThan(was));
    await app.shot('joined-files-right');
    await t.tap(find.bySemanticsLabel('Right column'));
    await app.settle();
    expect(find.byType(FilesColumn), findsNothing);
  });

  testWindow('colour of a window, meters', (t) async {
    final app = await pumpWindow(t);
    expect(find.text('CPU 34%'), findsNothing);
    app.read<SettingsCubit>()
      ..set(GeneralSettings.colour, 1)
      ..set(ToolSettings.meters, true);
    await app.settle();
    expect(find.text('CPU 34%'), findsOneWidget);
    expect(
      find.descendant(
        of: find.byType(TitleBar),
        matching: find.byWidgetPredicate((w) => w is ColoredBox && w.color == Accent.all[1].$2),
      ),
      findsOneWidget,
    );
    await app.shot('joined-colour');
  });

  testWindow('a new window on the last folder', (t) async {
    final app = await pumpWindow(t);
    final windows = app.read<WindowsCubit>();
    app.run('window.new');
    expect(app.read<WindowCubit>(windows.state.active).state.place, isNull);
    app.read<SettingsCubit>().set(GeneralSettings.newWindow, 'last');
    app.run('window.new');
    final place = app.read<WindowCubit>(windows.state.active).state.place;
    expect(place, isNotNull);
    expect(place, isNot(webApp), reason: 'that one is open already');
  });

  testWindow('sorted JSON', (t) async {
    final app = await pumpWindow(t);
    app.window.openFile('package.json');
    app.read<FilesCubit>().edit(webApp, 'package.json', '{"b":1,"a":{"d":1,"c":2}}');
    app.read<SettingsCubit>().set(ToolSettings.sortKeys, true);
    app.run('edit.minifyJson');
    expect(app.read<FilesCubit>().of(webApp).text('package.json'), '{"a":{"c":2,"d":1},"b":1}');
  });

  testWindow('files from Finder go in the message under the mouse', (t) async {
    final app = await pumpWindow(t);
    final field = find.byType(EditableText).evaluate().map((e) => e.widget as EditableText);
    expect(FinderDrops.dropped(app.windowId, const Offset(1000, 300), ['/tmp/a.png']), isFalse, reason: 'the editor');
    expect(FinderDrops.dropped('w9', const Offset(450, 300), ['/tmp/a.png']), isFalse, reason: 'another window');
    expect(FinderDrops.dropped(app.windowId, const Offset(450, 300), ['/tmp/a.png']), isTrue);
    await app.settle();
    expect(field.any((f) => f.controller.text.contains('/tmp/a.png')), isTrue);
  });

  testWindow('from a text field, a click moves the keyboard to the editor and the terminal', (t) async {
    final app = await pumpWindow(t);
    Future<void> click(Offset at) async {
      // As a hand does it: the button is up again some frames later.
      final g = await t.startGesture(at, kind: PointerDeviceKind.mouse);
      await app.settle(const Duration(milliseconds: 60));
      await g.up();
      await app.settle();
    }

    const composer = Offset(420, 594);
    await click(composer);
    final field = FocusManager.instance.primaryFocus!;
    expect(field.context!.findAncestorWidgetOfExactType<EditableText>(), isNotNull);
    await click(const Offset(1000, 160));
    final editor = FocusManager.instance.primaryFocus;
    expect(editor, FilesDesk.from(app.read<FilesCubit>()).doc(webApp, 'src/api/paging.ts').editor);
    await click(composer);
    expect(FocusManager.instance.primaryFocus, field);
    await click(const Offset(700, 780));
    expect(FocusManager.instance.primaryFocus, TermExtras.from(app.deps).info('dev').focus);
  });

  testWindow('a field in a popup has the keyboard at once', (t) async {
    final app = await pumpWindow(t);
    app.run('go.search');
    await app.settle();
    t.testTextInput.enterText('paging');
    await app.settle();
    final at = FocusManager.instance.primaryFocus!.context!;
    expect(at.findAncestorWidgetOfExactType<EditableText>()?.controller.text, 'paging');
    app.window.closePopup();
    await app.settle();
    expect(app.window.state.popup, isNull);
    expect(app.read<SessionsCubit>().state.count(SessionState.ask), 2);
  });

  for (final theme in const [ThemePick.dark, ThemePick.dimmed, ThemePick.light]) {
    testWindow('what is blue follows the window, ${theme.name}', (t) async {
      final app = await pumpWindow(t, theme: theme);
      app.read<SettingsCubit>()
        ..set(Settings.zoom, 1.1)
        ..set(ToolSettings.meters, true);
      for (final (i, (name, colour)) in Accent.all.indexed) {
        app.read<SettingsCubit>().set(GeneralSettings.colour, i);
        await app.settle();
        final bar = find.byType(StatusBar);
        final ground = t.widget<Container>(find.descendant(of: bar, matching: find.byType(Container)).first);
        expect(hexOf((ground.decoration! as BoxDecoration).color!), hexOf(Accent(i).bar));
        final words = t.widget<RichText>(
          find.descendant(
            of: find.descendant(of: bar, matching: find.text('2 Devices')),
            matching: find.byType(RichText),
          ),
        );
        expect(hexOf(words.text.style!.color!), 'ffffffff');
        expect(contrast(words.text.style!.color!, Accent(i).bar), greaterThan(4.5), reason: name);
        // Words in the colour, and words on it.
        final a = Accent(i);
        expect(contrast(a.main, PdColors.bg), greaterThan(4), reason: '$name on the ground');
        expect(contrast(a.onMain, a.main), greaterThan(4.5), reason: 'on $name');
        final field = t.widget<Container>(
          find.descendant(of: find.byType(Composer).first, matching: find.byType(Container)).first,
        );
        expect(hexOf(((field.decoration! as BoxDecoration).border! as Border).top.color), hexOf(colour));
        await app.shot('colour-${theme.name}-${name.toLowerCase()}');
      }
    });
  }

  testWindow('bypass keeps its red border in any colour', (t) async {
    final app = await pumpWindow(t);
    app.read<SettingsCubit>().set(GeneralSettings.colour, 2);
    await app.settle();
    final c = t.widget<Composer>(find.byType(Composer).first);
    // The sample's sessions are in different modes: the border follows each.
    for (final e in find.byType(Composer).evaluate()) {
      final bypass = (e.widget as Composer).bypass;
      final box = find.descendant(of: find.byWidget(e.widget), matching: find.byType(Container)).first;
      final side = ((t.widget<Container>(box).decoration! as BoxDecoration).border! as Border).top;
      expect(hexOf(side.color), hexOf(bypass ? PdColors.danger : Accent(2).main));
    }
    expect(c.enabled, isTrue);
  });
}

String hexOf(Color c) => c.toARGB32().toRadixString(16);
