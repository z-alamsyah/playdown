import 'dart:async';

import 'package:flutter/foundation.dart' show ChangeNotifier, ValueListenable, VoidCallback;
import 'package:flutter/gestures.dart' show GestureBinding, PointerEvent;
import 'package:flutter/services.dart' show HardwareKeyboard, KeyEvent;

/// Calls [heard] whenever the mouse or a key is used in the app, until what it
/// returns is called. For what may rest while nobody is there.
void Function() onTouch(void Function() heard) {
  void pointer(PointerEvent _) => heard();
  bool key(KeyEvent _) {
    heard();
    return false;
  }

  GestureBinding.instance.pointerRouter.addGlobalRoute(pointer);
  HardwareKeyboard.instance.addHandler(key);
  return () {
    GestureBinding.instance.pointerRouter.removeGlobalRoute(pointer);
    HardwareKeyboard.instance.removeHandler(key);
  };
}

/// True while somebody uses the app, and for [rest] after the last touch. What
/// moves for as long as an agent works moves only then: it draws the window all
/// the time, and nothing should while nobody is there.
class Awake extends ChangeNotifier implements ValueListenable<bool> {
  static const rest = Duration(seconds: 10);

  Timer? _timer;
  void Function()? _untouch;

  @override
  bool value = true;

  @override
  void addListener(VoidCallback listener) {
    super.addListener(listener);
    if (_untouch != null) return;
    _untouch = onTouch(_touched);
    _touched();
  }

  void _touched() {
    _timer?.cancel();
    _timer = Timer(rest, () => _set(false));
    _set(true);
  }

  void _set(bool now) {
    if (value == now) return;
    value = now;
    notifyListeners();
  }

  @override
  void removeListener(VoidCallback listener) {
    super.removeListener(listener);
    if (hasListeners) return;
    _timer?.cancel();
    _untouch?.call();
    _untouch = null;
    value = true;
  }
}

final awake = Awake();
