// Voice input without a microphone: a sentence appears word by word.

import 'dart:async';
import 'dart:math';

import 'package:playdown_mobile/features/composer/voice.dart' show VoiceEngine;

class SampleVoice implements VoiceEngine {
  static const _words = ['Also', 'add', 'a', 'loading', 'row', 'at', 'the', 'end', 'of', 'the', 'table'];

  Timer? _timer;
  int _said = 0;
  void Function(String words, bool isFinal)? _tell;

  @override
  Future<bool> start({
    required String language,
    required void Function(String words, bool isFinal) onWords,
    required void Function(double level) onLevel,
    required void Function(String error, bool permanent) onError,
    required void Function() onDone,
  }) async {
    _timer?.cancel();
    _said = 0;
    _tell = onWords;
    _timer = Timer.periodic(const Duration(milliseconds: 260), (t) {
      onLevel(4 + 4 * sin(t.tick * 1.7));
      if (_said < _words.length) onWords(_words.take(++_said).join(' '), _said == _words.length);
    });
    return true;
  }

  @override
  Future<void> setLanguage(String language) async {}

  @override
  Future<void> stop() async {
    _timer?.cancel();
    if (_said > 0) _tell?.call(_words.take(_said).join(' '), true);
    _tell = null;
  }

  @override
  Future<void> cancel() async {
    _timer?.cancel();
    _tell = null;
  }
}
