// The microphone of the Mac: macos/Runner/Recorder.swift.

import 'package:flutter/services.dart';

import '../state/dictation.dart';

class MacMicrophone extends Microphone {
  static const _channel = MethodChannel('playdown/microphone');

  @override
  Future<String> start(void Function(double level) onLevel) async {
    _channel.setMethodCallHandler((call) async => call.method == 'level' ? onLevel(call.arguments as double) : null);
    return await _channel.invokeMethod<String>('start') ?? 'failed';
  }

  @override
  Future<Recording?> stop() async {
    final got = await _channel.invokeMapMethod<String, Object?>('stop');
    if (got == null) return null;
    return (wav: got['wav']! as Uint8List, seconds: got['seconds']! as double, peak: got['peak']! as double);
  }

  @override
  Future<void> cancel() => _channel.invokeMethod<void>('cancel');
}
