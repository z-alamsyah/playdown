// The editor under a hand: letters land after each other, the caret follows
// them, and a drag selects.

import 'package:flutter/gestures.dart' show PointerDeviceKind;
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:playdown_desktop/files/desk.dart';
import 'package:playdown_desktop/files/editor.dart';
import 'package:playdown_desktop/state/files.dart';
import 'package:re_editor/re_editor.dart';

import '../support/harness.dart';

const _path = 'src/api/paging.ts';

/// The text the Mac holds: what the app last told it, and the letters since.
/// The app does not repeat to it what it typed itself.
Object? _told;
late String _text;
late int _from, _to;

/// One letter as macOS sends it: the change to the text the Mac has.
Future<void> _letter(WidgetTester t, String s) async {
  final now = t.testTextInput.editingState!;
  if (!identical(now, _told)) {
    _told = now;
    _text = now['text'] as String;
    _from = now['selectionBase'] as int;
    _to = now['selectionExtent'] as int;
  }
  final before = _text, from = _from, to = _to;
  _text = before.replaceRange(from, to, s);
  _from = _to = from + s.length;
  await t.binding.defaultBinaryMessenger.handlePlatformMessage(
    'flutter/textinput',
    const JSONMethodCodec().encodeMethodCall(
      MethodCall('TextInputClient.updateEditingStateWithDeltas', [
        -1,
        {
          'deltas': [
            {
              'oldText': before,
              'deltaText': s,
              'deltaStart': from,
              'deltaEnd': to,
              'selectionBase': from + s.length,
              'selectionExtent': from + s.length,
              'selectionAffinity': 'TextAffinity.downstream',
              'selectionIsDirectional': false,
              'composingBase': -1,
              'composingExtent': -1,
            },
          ],
        },
      ]),
    ),
    (_) {},
  );
}

void main() {
  for (final frames in [0, 1, 3]) {
    testWindow('letters stay in order, $frames frames between them', (t) async {
      final app = await pumpWindow(t);
      final doc = FilesDesk.from(app.read<FilesCubit>()).doc(webApp, _path);
      final box = t.getRect(find.byType(TextEditor));
      await t.tapAt(box.topLeft + const Offset(300, 60), kind: PointerDeviceKind.mouse);
      await app.settle();
      final line = doc.text.selection.extentIndex, at = doc.text.selection.extentOffset;
      final before = doc.text.codeLines[line].text;
      const word = 'hello world';
      for (final c in word.split('')) {
        await _letter(t, c);
        for (var i = 0; i < frames; i++) {
          await t.pump(const Duration(milliseconds: 16));
        }
      }
      await app.settle();
      expect(doc.text.codeLines[line].text, before.replaceRange(at, at, word));
      expect(doc.text.selection.extentOffset, at + word.length);
      final view = app.window.state.fileView(_path);
      expect((view.line, view.column), (line + 1, at + word.length + 1));
      expect(app.read<FilesCubit>().of(webApp).text(_path), contains(word));
    });
  }

  testWindow('a drag selects, also over lines, and stays selected', (t) async {
    final app = await pumpWindow(t);
    final text = FilesDesk.from(app.read<FilesCubit>()).doc(webApp, _path).text;
    final from = t.getRect(find.byType(TextEditor)).topLeft + const Offset(110, 60);
    final g = await t.startGesture(from, kind: PointerDeviceKind.mouse);
    // The mouse reports more often than the screen draws.
    for (var i = 1; i <= 40; i++) {
      await g.moveBy(const Offset(4, 1.5));
      if (i.isEven) await t.pump(const Duration(milliseconds: 16));
    }
    final picked = text.selection;
    await g.up();
    await app.settle();
    expect(picked.isCollapsed, isFalse);
    expect(picked.extentIndex, greaterThan(picked.baseIndex));
    expect(text.selection, picked);
    expect(text.selection, isA<CodeLineSelection>());
  });
}
