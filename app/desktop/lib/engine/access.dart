// Who may come in, from the engine: remote access, pairing and the devices
// that were let in ("remote" and "settings" in the contract, K6.6).

import 'dart:async';

import 'package:playdown_mobile/data/sync/models.dart' show Json;

import '../data/models.dart';
import '../data/sample/data.dart' show thisNode;
import '../state/access.dart';
import '../state/work.dart';
import 'lists.dart' show agoOf, dayOfTime;
import 'local.dart';

/// Rows of '#' and '.' of a code that is written in half blocks, without its
/// margin.
List<String> qrOf(String text) {
  final rows = <String>[];
  for (final line in text.split('\n')) {
    final top = StringBuffer(), low = StringBuffer();
    for (final c in line.runes) {
      top.write(c == 0x2588 || c == 0x2580 ? '#' : '.');
      low.write(c == 0x2588 || c == 0x2584 ? '#' : '.');
    }
    rows
      ..add('$top')
      ..add('$low');
  }
  final used = [
    for (final r in rows)
      if (r.contains('#')) r,
  ];
  if (used.isEmpty) return const [];
  final from = used.map((r) => r.indexOf('#')).reduce((a, b) => a < b ? a : b);
  final to = used.map((r) => r.lastIndexOf('#')).reduce((a, b) => a > b ? a : b) + 1;
  final first = rows.indexWhere((r) => r.contains('#')), last = rows.lastIndexWhere((r) => r.contains('#'));
  return [for (final r in rows.sublist(first, last + 1)) r.padRight(to, '.').substring(from, to)];
}

class LiveAccess extends AccessCubit {
  LiveAccess(this._engine, DevicesCubit devices) : super.of(devices) {
    onClose(_engine.onRemote(_line));
  }

  final LocalEngine _engine;
  bool _wanted = false;

  static String _bare(Object? url) => '${url ?? ''}'.replaceFirst(RegExp(r'/+$'), '');

  void _line(Json l) {
    if (isClosed) return;
    final now = state, ready = l['state'] == 'ready';
    final trouble = l['state'] == 'error' ? [l['error'], l['hint']].whereType<String>().join(' ') : '';
    switch (l['event']) {
      case 'network':
        emit(
          now.copyWith(address: ready ? _bare(l['url']).replaceFirst(RegExp('^https?://'), '') : '', trouble: trouble),
        );
        if (ready) _again();
      case 'https':
        emit(
          now.copyWith(web: ready ? _bare(l['url']) : '', webStarting: l['state'] == 'starting', webTrouble: trouble),
        );
        // A code for browsers comes only with the next opening.
        if (ready) _again();
      case 'pairing':
        emit(now.copyWith(code: () => _codeOf(l), asking: l['open'] == true ? null : () => null));
      case 'request' when l['end'] != null:
        if (now.asking?.id == l['pid']) emit(now.copyWith(asking: () => null));
      case 'request':
        emit(
          now.copyWith(
            asking: () {
              final n = '${l['confirm']}';
              return Asking(
                l['pid'] as int,
                '${l['name']}',
                '${l['platform'] ?? 'Playdown app'}',
                n.length == 6 ? '${n.substring(0, 3)} ${n.substring(3)}' : n,
              );
            },
          ),
        );
    }
  }

  PairCode? _codeOf(Json l) {
    final app = l['app'];
    if (l['open'] != true || app is! Map) return null;
    final digits = '${l['code'] ?? ''}', ends = l['expires'];
    // Seconds or milliseconds, whichever it is.
    final left = ends is num ? (ends > 1e11 ? ends / 1000 : ends) - DateTime.now().millisecondsSinceEpoch / 1000 : 600;
    return PairCode(
      code: '${app['code']}',
      qr: qrOf('${app['qr']}'),
      computerLink: '${(l['computer'] as Map?)?['link'] ?? app['link']}',
      browserCode: digits.length == 6 ? '${digits.substring(0, 3)} ${digits.substring(3)}' : digits,
      browserLink: '${l['url'] ?? ''}',
      seconds: left.round().clamp(0, 3600),
    );
  }

  void _again() {
    if (_wanted) unawaited(open().then((_) {}, onError: (_) {}));
  }

  @override
  Future<void> open() async {
    _wanted = true;
    // Nobody can come in before Tailscale is there; it goes on then.
    if (state.address.isEmpty) return;
    await _engine.call<Object?>('remote_pair', {'open': true});
  }

  @override
  void shut() {
    if (!_wanted) return;
    _wanted = false;
    if (_engine.up) _engine.tell('remote_pair', {'open': false});
    super.shut();
  }

  @override
  void joining() {}
  @override
  void linkCopied() {}

  @override
  Future<void> answer(Asking a, {required bool yes, bool viewOnly = false}) =>
      _engine.call<Object?>('remote_decide', {'pid': a.id, 'approve': yes, 'access': viewOnly ? 'view' : 'full'});
}

/// This computer and the devices that were let in.
class LiveDevices extends DevicesCubit {
  LiveDevices(this._engine)
    : super.of(const [
        Device(
          id: thisNode,
          name: 'This Mac',
          kind: DeviceKind.laptop,
          state: DeviceState.on,
          status: 'On',
          isThis: true,
        ),
      ]) {
    onClose(_engine.link.on('hello', (_) => unawaited(_ask())));
    onClose(_engine.onRemote(_line));
  }

  final LocalEngine _engine;
  Machine? _machine;

  @override
  Machine? machineOf(String node) => node == thisNode ? _machine : null;

  Future<void> _ask() async {
    try {
      final all = (await _engine.call<Json>('group_state'))['computers'];
      final me = all is List ? all.whereType<Map<String, dynamic>>().where((c) => c['self'] == true).firstOrNull : null;
      if (me == null || isClosed) return;
      _machine = Machine(
        engine: '${me['version']}',
        cores: me['cores'] as int? ?? 0,
        memory: ((me['ram'] as num? ?? 0) / (1 << 30)).round(),
      );
      change(thisNode, (d) => d.copyWith(name: '${me['name']}'));
    } on Refused {
      // An engine without groups has no name for it.
    }
  }

  void _line(Json l) {
    if (isClosed || l['event'] != 'devices' || l['devices'] is! List) return;
    emit([
      for (final d in state)
        if (d.isThis) d,
      for (final d in (l['devices'] as List).whereType<Map<String, dynamic>>()) _deviceOf(d),
    ]);
  }

  static Device _deviceOf(Json d) {
    final platform = '${d['platform'] ?? ''}',
        name = '${d['name']}',
        web = d['kind'] != 'app',
        on = d['online'] == true;
    final all = '$platform $name'.toLowerCase();
    DateTime? at(Object? t) => t is num ? DateTime.fromMillisecondsSinceEpoch((t > 1e11 ? t : t * 1000).toInt()) : null;
    final seen = at(d['seen']), made = at(d['created']);
    return Device(
      id: '${d['id']}',
      name: name,
      kind: all.contains('ipad') || all.contains('tab')
          ? DeviceKind.tablet
          : web
          ? DeviceKind.browser
          : DeviceKind.phone,
      state: on ? DeviceState.connected : DeviceState.away,
      status: on ? 'Connected' : (seen == null ? 'Away' : agoOf(seen)),
      about: [if (platform.isNotEmpty) platform, web ? 'Browser' : 'Playdown app'].join(' · '),
      via: platform.isEmpty ? (web ? 'Browser' : 'Playdown app') : platform,
      viewOnly: d['access'] != 'full',
      paired: made == null ? '' : dayOfTime(made),
      seen: on ? 'Now' : (seen == null ? '' : agoOf(seen)),
    );
  }

  // The list comes again with what changed.

  @override
  Future<void> rename(String id, String name) => _engine.call<Object?>('remote_rename', {'id': id, 'name': name});
  @override
  Future<void> allow(String id, {required bool viewOnly}) =>
      _engine.call<Object?>('remote_access', {'id': id, 'access': viewOnly ? 'view' : 'full'});
  @override
  Future<void> revoke(String id) => _engine.call<Object?>('remote_revoke', {'id': id});
}
