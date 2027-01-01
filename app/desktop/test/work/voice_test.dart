// Dictation: right Option, the mic of a chat, and where the words go.

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:playdown_desktop/state/dictation.dart';
import 'package:playdown_desktop/state/terminals.dart';
import 'package:playdown_desktop/terminal/screen.dart' show TermScreen;
import 'package:playdown_desktop/voice/voice.dart' show VoiceSettings;
import 'package:playdown_mobile/app/di/di.dart';
import 'package:playdown_mobile/app/icons.dart' show PdIcons;
import 'package:playdown_mobile/ui/chat/chat.dart' show Composer;

import '../support/harness.dart';

class _Mic extends Microphone {
  String why = '';
  double peak = .5;
  int cancelled = 0;

  @override
  Future<String> start(void Function(double level) onLevel) async {
    Future.microtask(() => onLevel(.2));
    return why;
  }

  @override
  Future<Recording?> stop() async => (wav: Uint8List(44), seconds: 1.5, peak: peak);
  @override
  Future<void> cancel() async => cancelled++;
}

const _words = 'Also add a loading row at the end of the table';

void main() {
  late _Mic mic;
  setUp(() => mic = _Mic());
  Future<TestApp> pump(WidgetTester t) => pumpWindow(t, setups: [make<Microphone>((_) => mic)]);
  String message(WidgetTester t) => t.widget<Composer>(find.byType(Composer).first).controller!.text;
  Finder pill(String words) => find.descendant(of: find.byType(Center), matching: find.text(words));

  testWindow('the mic of a chat: recording, then its words in the message', (t) async {
    final app = await pump(t);
    await t.tap(find.byIcon(PdIcons.mic).first);
    await app.settle();
    expect(pill('Esc cancels'), findsOneWidget);
    await t.pump(const Duration(seconds: 2));
    expect(pill('0:02'), findsOneWidget);
    await app.shot('voice');
    await t.tap(find.text('Stop').last);
    await app.settle();
    expect(message(t), _words);
    expect(app.read<DictationCubit>().state.step, DictationStep.off);
  });

  testWindow('right Option: held to talk, tapped to go on, Escape forgets', (t) async {
    final app = await pump(t), d = app.read<DictationCubit>();
    await t.tap(find.descendant(of: find.byType(Composer).first, matching: find.byType(EditableText)));
    await app.settle();
    const key = LogicalKeyboardKey.altRight;
    // With another key it is that one's.
    await t.sendKeyDownEvent(key);
    await t.sendKeyEvent(LogicalKeyboardKey.keyO);
    await t.sendKeyUpEvent(key);
    await app.settle();
    expect(d.state.step, DictationStep.off);
    // A tap, and Escape.
    await t.sendKeyEvent(key);
    await app.settle();
    expect(d.state.step, DictationStep.recording);
    await t.sendKeyEvent(LogicalKeyboardKey.escape);
    await app.settle();
    expect((d.state.step, mic.cancelled, message(t)), (DictationStep.off, 1, ''));
    // A tap, and another.
    await t.sendKeyEvent(key);
    await app.settle();
    await t.sendKeyEvent(key);
    await app.settle();
    expect(message(t), _words);
    // Off in Settings.
    app.read<SettingsCubit>().set(VoiceSettings.on, false);
    await t.sendKeyEvent(key);
    await app.settle();
    expect(d.state.step, DictationStep.off);
  });

  testWindow('in a terminal without Enter; nothing said; no permission', (t) async {
    final app = await pump(t), d = app.read<DictationCubit>();
    app.window.showTerminal('zsh');
    await app.settle();
    await t.tap(find.byType(TermScreen).last);
    await app.settle();
    final typed = <String>[], screen = app.read<TerminalsCubit>().screen('zsh')!, was = screen.onOutput;
    screen.onOutput = (s) {
      typed.add(s);
      was?.call(s);
    };
    app.run('chat.voice');
    await app.settle();
    app.run('chat.voice');
    await app.settle();
    expect(typed.join(), contains(_words));
    expect(typed.join(), isNot(contains('\r')));
    mic.peak = .001;
    app.run('chat.voice');
    await app.settle();
    app.run('chat.voice');
    await app.settle();
    expect(find.text('No speech heard'), findsOneWidget);
    mic.why = 'denied';
    app.run('chat.voice');
    await app.settle();
    expect(find.textContaining('Microphone blocked'), findsOneWidget);
    expect(d.state.step, DictationStep.off);
  });
}
