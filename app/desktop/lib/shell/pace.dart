import 'dart:async';

import 'package:flutter/widgets.dart';

/// Draws at 60 to 100 pictures a second on every screen: all of them at 60 Hz,
/// each second one at 120 (60) or 180 (90). Each picture draws the whole
/// window, so at the full pace of a fast screen one small mark would take most
/// of a processor core. The first picture after a pause never waits.
class PacedBinding extends WidgetsFlutterBinding {
  static const most = 100;

  final _since = Stopwatch()..start();
  Timer? _wait;

  /// From the start of one picture to asking for the next, on a screen of
  /// [hertz]. Asked just after the last refresh to leave out.
  static Duration pause(double hertz) {
    final each = hertz <= most ? 1 : (hertz / most).ceil();
    return each == 1 ? Duration.zero : Duration(microseconds: ((each - 1) * 1e6 / hertz).round() + 1000);
  }

  /// The longest pause of the screens the windows are on.
  Duration get _pause {
    var longest = Duration.zero;
    for (final view in platformDispatcher.views) {
      try {
        final its = pause(view.display.refreshRate);
        if (its > longest) longest = its;
      } on Error {
        // On no screen: Flutter's first view, which has no window, and any
        // window for a moment when its screen is unplugged.
      }
    }
    return longest;
  }

  @override
  void handleBeginFrame(Duration? rawTimeStamp) {
    _since.reset();
    _wait?.cancel();
    _wait = null;
    super.handleBeginFrame(rawTimeStamp);
  }

  @override
  void scheduleFrame() {
    if (hasScheduledFrame || !framesEnabled || _wait != null) return;
    final left = _pause - _since.elapsed;
    if (left <= Duration.zero) return super.scheduleFrame();
    _wait = Timer(left, () {
      _wait = null;
      super.scheduleFrame();
    });
  }
}
