// Messages that wait for Claude to be done. The phone's chat keeps them in the
// app and sends them itself; the engine holds the first one too, so that it is
// sent when the app is closed by then (contract, K6.6: "chat"). Both send it
// with the same `cid`, and the engine takes each `cid` once.

import 'dart:async';

import 'package:playdown_mobile/data/sync/models.dart' show Json, PendingSend, SendState;

import '../state/sources.dart' show Refused;
import 'local.dart';

/// Of the chats of one computer.
class Waiting {
  Waiting(this._engine);

  final Engine _engine;

  /// What the app has not sent yet, of the chats that are shown.
  final _sends = <String, List<PendingSend>>{};

  /// What waits in the engine, by chat: `session_info.queued`.
  final _there = <String, Json>{};

  /// What it was given, also when it has not said so yet.
  final _given = <String, String>{};

  /// Taken back now.
  final _back = <String>{};

  /// Null: the chat is not shown anymore, and what waits goes on waiting.
  void sends(String id, List<PendingSend>? all) {
    if (all == null) {
      _sends.remove(id);
      _given.remove(id);
      return;
    }
    _sends[id] = all;
    _look(id);
  }

  void info(String id, Json said) {
    final q = said['queued'];
    q is Json ? _there[id] = q : _there.remove(id);
    _look(id);
  }

  /// The connection is gone; all of it is told again after it.
  void forget() {
    _there.clear();
    _given.clear();
  }

  void _look(String id) {
    final mine = _sends[id];
    if (mine == null || !_engine.up || !_engine.has('chat')) return;
    final q = _there[id], cid = q?['cid'], waits = mine.where((s) => s.cid == cid).firstOrNull;
    if (q == null) {
      final next = mine.where((s) => s.state == SendState.queued).firstOrNull;
      if (next == null || _given[id] == next.cid) return;
      _given[id] = next.cid;
      _send(id, next, queue: true);
    } else if (waits == null) {
      // Cancelled here. One of another client is not ours to touch.
      if (cid == _given[id]) unawaited(_takeBack(id, null));
    } else if (q['held'] == true) {
      // The turn was stopped. The phone's chat goes on with it then.
      unawaited(_takeBack(id, waits));
    }
  }

  Future<void> _takeBack(String id, PendingSend? andSend) async {
    if (!_back.add(id)) return;
    try {
      await _engine.call<Json>('chat_unqueue', {'id': id});
      if (andSend != null) _send(id, andSend);
    } on Refused {
      // It was sent just now.
    } finally {
      _back.remove(id);
    }
  }

  void _send(String id, PendingSend s, {bool queue = false}) => _engine.link.send({
    'op': 'ui_send',
    'id': id,
    'text': s.text,
    if (s.files.isNotEmpty) 'files': [for (final f in s.files) f.toWire()],
    'cid': s.cid,
    if (queue) 'queue': true,
  });
}
