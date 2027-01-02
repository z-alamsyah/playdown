// Where the sessions come from: the sample (lib/data/sample) or the engine
// (lib/engine). The cubits and the phone's chat do not know which.

import 'package:flutter/foundation.dart';
import 'package:playdown_mobile/data/sync/chat_sync.dart' show ChatLink;
import 'package:playdown_mobile/data/sync/models.dart' show Json, PendingSend;

import '../data/models.dart';

/// The engine said no, in words for a person.
class Refused implements Exception {
  const Refused(this.words);

  final String words;

  @override
  String toString() => words;
}

/// What a session uses now.
@immutable
class SessionUse {
  const SessionUse({this.parts = const [], this.top = const [], this.trend = const []});

  /// ('claude', '6% · 310 MB')
  final List<(String, String)> parts;

  /// Name and percent of a core, the busiest first.
  final List<(String, int)> top;

  /// CPU of the last hour in cores; -1 where nothing was measured.
  final List<double> trend;
}

/// Whether the made-up people and computers of lib/data/sample are in this
/// build: in development and tests. The compiler leaves out of a release what
/// is behind it.
const withSample = !kReleaseMode;

/// [next]: where the rest begins. [partial]: the tool still runs, so more may come.
typedef TextPiece = ({String text, int? next, int total, bool partial});

abstract class SessionSource implements Listenable {
  /// The newest first; replaced, never changed in place.
  List<Session> get sessions;

  /// False until the first list of that computer is here: nothing on it can be
  /// called gone before.
  bool knows(String node);

  /// That computer left the group; its sessions go on there.
  void forget(String node);

  Session? find(SessionRef ref);

  /// The connection to a computer, for the phone's chat.
  ChatLink linkOf(String node);
  SessionUse useOf(SessionRef ref);

  /// Keeps [useOf] fresh until what it returns is called.
  void Function() watchUse(SessionRef ref);

  void answer(SessionRef ref, {required bool allow});

  /// False while the agent waits for an answer.
  bool send(SessionRef ref, String text);

  /// What the chat of [ref] has not sent yet, each time it changes; null when it
  /// is not shown anymore.
  void waits(SessionRef ref, List<PendingSend>? sends);
  void stop(SessionRef ref);
  void rename(SessionRef ref, String name);
  void end(SessionRef ref);

  // These make a session. They throw [Refused] when there is none.

  Future<SessionRef> start({
    required Place place,
    String? name,
    String prompt = '',
    SessionKind kind = SessionKind.chat,
    String? terminal,
  });

  /// A past session goes on, or a copy of it does.
  Future<SessionRef> resume(HistoryEntry entry, {bool fork = false});

  /// A copy with what came before turn [ix], whose key is [key]; [before] are
  /// those turns.
  Future<SessionRef> fork(SessionRef ref, {required int ix, required String key, required List<Json> before});

  /// The text [part] of the row at [path] in turn [ix], that came cut: a piece of
  /// it, from byte [from] on. [part]: cmd, out, res, diff, plan, x, or u for the
  /// message of the turn itself.
  Future<TextPiece> whole(SessionRef ref, int ix, List<int> path, String part, {int from = 0});

  /// How many rows the subagent at [path] has; the chat has only the last ones.
  Future<int> rowsIn(SessionRef ref, int ix, List<int> path);

  /// The agent of a terminal goes on as a chat; the terminal ends.
  Future<SessionRef> asChat(String terminal, Place place);

  /// A chat goes on in a terminal: its id. Null: the chat stays, and only its
  /// view changes.
  Future<String?> asTerminal(SessionRef ref);
}
