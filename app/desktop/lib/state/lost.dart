// The sessions that were open when the engine ended the last time. They are
// offered; nothing opens by itself. The engine's is in lib/engine/lost.dart.

import 'package:flutter/foundation.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../data/models.dart';

@immutable
class LostSession {
  const LostSession(this.id, this.name, this.place, this.kind);

  final String id, name;
  final Place place;

  /// A plain terminal is a [SessionKind.terminal] too.
  final SessionKind kind;
}

@immutable
class Lost {
  const Lost({this.crashed = false, this.sessions = const []});

  /// It ended by itself; else it was stopped.
  final bool crashed;
  final List<LostSession> sessions;
}

class LostCubit extends AppCubit<Lost> {
  LostCubit() : super(const Lost());

  /// Opens [ids] again and forgets the others. Throws `Refused`.
  Future<void> reopen(List<String> ids) async => emit(const Lost());

  /// For tests and pictures.
  void pretend(Lost l) => emit(l);
}
