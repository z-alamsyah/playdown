// The keyboard goes to a chat: to its message field, or to its terminal when it
// is shown as one.

import 'package:flutter/widgets.dart';

import '../data/models.dart';
import '../state/window.dart';

final _shown = <State, (SessionRef Function() session, FocusNode? Function() field)>{};

/// [at] shows a chat from now on, until [chatHidden].
void chatShown(State at, SessionRef Function() session, FocusNode? Function() field) => _shown[at] = (session, field);

void chatHidden(State at) => _shown.remove(at);

/// Once the chat is drawn the keyboard goes to where one types for [session] in
/// window [windowId], and in any case away from where it was.
void typeInChat(String windowId, SessionRef session, {int frames = 3}) => WidgetsBinding.instance
  ..addPostFrameCallback((_) => _type(windowId, session, frames - 1))
  ..scheduleFrame();

void _type(String windowId, SessionRef session, int frames) {
  FocusNode? field;
  for (final MapEntry(key: at, value: (of, fieldOf)) in _shown.entries) {
    if (of() == session && at.context.windowId == windowId) field ??= fieldOf();
  }
  // Coming from another view it is only there a frame later.
  if (field == null && frames > 0) return typeInChat(windowId, session, frames: frames);
  FocusManager.instance.primaryFocus?.unfocus();
  field?.requestFocus();
}
