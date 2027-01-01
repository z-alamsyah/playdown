// Talking instead of typing: the microphone of this Mac, and the words that
// the speech engine makes of it (VoiceCubit). The text goes where the keyboard
// was, and Enter is never pressed.

import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:playdown_mobile/app/di/di.dart';

import 'sources.dart' show Refused;
import 'tools.dart';

/// What was said. [peak]: how loud its loudest moment was, 0 to 1.
typedef Recording = ({Uint8List wav, double seconds, double peak});

/// This one hears nothing: the sample's, and for tests.
class Microphone {
  /// '' when it records, else why not: 'asked' (macOS has just asked, and it
  /// may from now on), 'denied', 'missing', 'failed'.
  Future<String> start(void Function(double level) onLevel) async => '';
  Future<Recording?> stop() async => (wav: Uint8List(44), seconds: 2.0, peak: .5);
  Future<void> cancel() async {}
}

/// Puts words somewhere; false when that is gone.
typedef PutWords = bool Function(String words);

enum DictationStep { off, starting, recording, writing }

@immutable
class Dictation {
  const Dictation({this.step = DictationStep.off, this.window = '', this.seconds = 0, this.level = 0});

  final DictationStep step;

  /// The one it was started in.
  final String window;
  final int seconds;

  /// 0 to 1, as drawn.
  final double level;

  bool get isOn => step == DictationStep.starting || step == DictationStep.recording;

  Dictation at(DictationStep step, {int? seconds, double? level}) =>
      Dictation(step: step, window: window, seconds: seconds ?? this.seconds, level: level ?? this.level);
}

class DictationCubit extends AppCubit<Dictation> {
  DictationCubit(this._voice, this._mic) : super(const Dictation()) {
    onClose(() {
      _clock?.cancel();
      if (state.isOn) unawaited(_mic.cancel());
    });
  }

  static const longest = Duration(seconds: 120);

  /// Shorter is a slip of the finger; quieter is nobody: the engine would make
  /// words up.
  static const _least = .4, _quiet = .015;

  final VoiceCubit _voice;
  final Microphone _mic;
  Timer? _clock;
  PutWords? _put;

  /// Counts the recordings: an older one no longer matters.
  int _run = 0;
  bool _stopSoon = false;

  /// Records for [window]. Throws [Refused] in words for a person; whether it
  /// records is in [state].
  Future<void> start(String window, PutWords put) async {
    if (state.step != DictationStep.off) return;
    final run = ++_run;
    _put = put;
    _stopSoon = false;
    emit(Dictation(step: DictationStep.starting, window: window));
    final String why;
    try {
      why = await _mic.start((l) {
        // Loud speech is about .3.
        if (!isClosed && run == _run && state.step == DictationStep.recording) {
          emit(state.at(DictationStep.recording, level: (l * 3.5).clamp(0, 1)));
        }
      });
    } catch (_) {
      if (run == _run) _off();
      throw const Refused('The microphone did not start');
    }
    if (isClosed || run != _run) {
      if (why.isEmpty) await _mic.cancel();
      return;
    }
    if (why.isNotEmpty) {
      _off();
      throw Refused(switch (why) {
        'asked' => 'The microphone is allowed now. Try again',
        'denied' => 'Microphone blocked: allow Playdown under Privacy & Security',
        'missing' => 'No microphone found',
        _ => 'The microphone did not start',
      });
    }
    emit(state.at(DictationStep.recording));
    _clock = Timer.periodic(const Duration(seconds: 1), (t) {
      emit(state.at(state.step, seconds: t.tick));
      if (t.tick >= longest.inSeconds) unawaited(finish().then((_) {}, onError: (_) {}));
    });
    if (_stopSoon) await finish();
  }

  /// Ends it and writes the words down. Throws [Refused].
  Future<void> finish() async {
    if (state.step == DictationStep.starting) {
      _stopSoon = true;
      return;
    }
    if (state.step != DictationStep.recording) return;
    final run = _run;
    _clock?.cancel();
    emit(state.at(DictationStep.writing, level: 0));
    try {
      final got = await _mic.stop();
      if (got == null || got.seconds < _least) return;
      if (got.peak < _quiet) throw const Refused('No speech heard');
      final words = (await _voice.write(got.wav)).trim();
      if (isClosed || run != _run) return;
      if (words.isEmpty) throw const Refused('No speech heard');
      _put!(words);
    } finally {
      if (run == _run) _off();
    }
  }

  /// Ends it and forgets what was said.
  void cancel() {
    if (state.step == DictationStep.off) return;
    _run++;
    if (state.isOn) unawaited(_mic.cancel());
    _off();
  }

  void _off() {
    _clock?.cancel();
    _put = null;
    if (!isClosed) emit(const Dictation());
  }
}
