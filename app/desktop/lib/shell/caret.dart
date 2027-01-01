// Carets blink while somebody uses the app, and stand still after that: each
// blink draws the whole window.

import 'package:flutter/scheduler.dart';
import 'package:flutter/widgets.dart';
import 'package:re_editor/re_editor.dart' show CodeCaret;

import '../state/touch.dart';

/// Around all windows.
class CaretBlink extends StatefulWidget {
  const CaretBlink({super.key, required this.child});

  final Widget child;

  @override
  State<CaretBlink> createState() => _CaretBlinkState();
}

class _CaretBlinkState extends State<CaretBlink> {
  bool _on = true;

  @override
  void initState() {
    super.initState();
    awake.addListener(_changed);
    _set();
  }

  void _set() {
    EditableText.debugDeterministicCursor = !awake.value;
    CodeCaret.blinks.value = awake.value;
  }

  /// A field looks at the switch above only when its caret starts, as it does
  /// after the tickers were off for a frame.
  void _changed() {
    _set();
    setState(() => _on = false);
    SchedulerBinding.instance.addPostFrameCallback((_) {
      if (mounted) setState(() => _on = true);
    });
  }

  @override
  void dispose() {
    awake.removeListener(_changed);
    CodeCaret.blinks.value = false;
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => TickerMode(enabled: _on, child: widget.child);
}
