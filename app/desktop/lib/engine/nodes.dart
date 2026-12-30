// The other computers of the group, on the one socket to the engine of this
// one (contract, K6.5). What is said to or by another computer has its `node`.
// Each gets a connection of its own here, so that whatever talks to a computer
// talks to all of them the same way.

import 'dart:async';
import 'dart:convert';

import 'package:playdown_mobile/data/link/link.dart';
import 'package:playdown_mobile/data/sync/models.dart' show Json;

class Nodes {
  LinkSocket? _raw;
  final _open = <String, _Tunnel>{};

  /// The `hello` of each that can be reached, and what it said before its
  /// connection was there.
  final _hello = <String, String>{};
  final _early = <String, List<String>>{};

  /// The socket to this computer; the lines of the others are taken out.
  SocketOpener over(SocketOpener inner) =>
      (target, addr, {required timeout, required onText, required onClosed}) async {
        final raw = await inner(
          target,
          addr,
          timeout: timeout,
          onText: (text) => _heard(text, onText),
          onClosed: () {
            _raw = null;
            [..._hello.keys].forEach(lost);
            onClosed();
          },
        );
        return _raw = raw;
      };

  /// The connection to [node]; there is none while it cannot be reached.
  SocketOpener to(String node) => (target, addr, {required timeout, required onText, required onClosed}) async {
    if (_raw == null || !_hello.containsKey(node)) throw const LinkError('not reachable');
    final t = _open[node] = _Tunnel(this, node, onText, onClosed);
    // Whoever opened it has it after this turn.
    Timer.run(() {
      if (_open[node] != t) return;
      onText(_hello[node]!);
      t.ready = true;
      _early.remove(node)?.forEach(onText);
    });
    return t;
  };

  /// [node] can be reached, or what may be done there is different now.
  void reached(String node, Json hello) {
    final text = jsonEncode(hello), was = _hello[node];
    _hello[node] = text;
    final t = _open[node];
    if (was != text && t != null && t.ready) t.onText(text);
  }

  void lost(String node) {
    _hello.remove(node);
    _early.remove(node);
    _open.remove(node)?.onClosed();
  }

  void _heard(String text, void Function(String text) mine) {
    final (node, line) = split(text);
    if (node == null) return mine(line);
    final t = _open[node];
    if (t != null && t.ready) return t.onText(line);
    // Its lists come right behind the news that it is there.
    if (_hello.containsKey(node)) (_early[node] ??= []).add(line);
  }

  static const _key = ',"node":"', _id = 16;
  static const _tail = _key.length + _id + 2;

  /// Whose line it is; null: of this computer. A line of another computer is
  /// passed on as it came, with the node at its end, so a chat of 2 MB is not
  /// read for this. Only what this engine says for one that it cannot reach has
  /// it somewhere else, and that is short.
  static (String? node, String line) split(String text) {
    final at = text.length - _tail;
    if (at > 0 && text.startsWith(_key, at) && text.endsWith('"}')) {
      return (text.substring(at + _key.length, text.length - 2), '${text.substring(0, at)}}');
    }
    if (text.startsWith('{"ev":"part"')) {
      final e = jsonDecode(text) as Json, k = '${e['k']}'.split('/');
      return k.length == 2 ? (k.first, jsonEncode({...e, 'k': k.last})) : (null, text);
    }
    if (text.length < 2000 && text.contains('"why":') && text.contains('"node":')) {
      final e = jsonDecode(text) as Json, node = e.remove('node');
      if (node is String) return (node, jsonEncode(e));
    }
    return (null, text);
  }
}

class _Tunnel implements LinkSocket {
  _Tunnel(this._nodes, this.node, this.onText, this.onClosed);

  final Nodes _nodes;
  final String node;
  final void Function(String text) onText;
  final void Function() onClosed;
  bool ready = false;

  @override
  void send(String text) {
    // Whether it is there is asked by this computer.
    if (text.startsWith('{"op":"ping"')) return scheduleMicrotask(() => onText('{"ev":"pong"}'));
    _nodes._raw?.send(named(node, text));
  }

  @override
  void close() {
    if (_nodes._open[node] == this) _nodes._open.remove(node);
  }

  /// [text] for [node]. Of one that goes in parts the first has the beginning.
  static String named(String node, String text) {
    if (!text.startsWith('{"op":"part"')) return '{"node":"$node",${text.substring(1)}';
    final part = jsonDecode(text) as Json;
    return jsonEncode({
      ...part,
      'k': '$node/${part['k']}',
      if (part['i'] == 0) 'd': '{"node":"$node",${'${part['d']}'.substring(1)}',
    });
  }
}

/// For the tests.
String namedFor(String node, String text) => _Tunnel.named(node, text);
