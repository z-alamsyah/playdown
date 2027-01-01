// Who may come in, from the engine: remote access, pairing and the devices
// that were let in ("remote" and "settings" in the contract, K6.6); the
// computers of the group ("group").

import 'dart:async';

import 'package:playdown_mobile/data/sync/models.dart' show Json;

import '../data/models.dart';
import '../data/sample/data.dart' show thisNode;
import '../state/access.dart';
import '../state/keep.dart';
import '../state/work.dart';
import 'lists.dart' show agoOf, dayOfTime;
import 'group.dart';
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
  LiveAccess(this._engines, DevicesCubit devices, this._say) : _engine = _engines.local, super.of(devices) {
    onClose(_engine.onRemote(_line));
    onClose(_engines.onGroup(_group));
  }

  final Engines _engines;
  final LocalEngine _engine;

  /// Tells the person what happened from elsewhere.
  final void Function(String words) _say;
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
      case 'telegram':
        emit(now.copyWith(bot: ready ? '${l['bot']}' : '', botStarting: l['state'] == 'starting', botTrouble: trouble));
      case 'pairing':
        emit(now.copyWith(code: () => _codeOf(l), asking: l['open'] == true ? null : () => null));
      case 'request' when l['end'] != null:
        if (now.asking?.id == l['pid'] && !now.asking!.isComputer) emit(now.copyWith(asking: () => null));
      case 'request':
        emit(
          now.copyWith(
            asking: () {
              return Asking(
                l['pid'] as int,
                '${l['name']}',
                '${l['platform'] ?? 'Playdown app'}',
                _spaced(l['confirm']),
              );
            },
          ),
        );
    }
  }

  static String _spaced(Object? digits) {
    final n = '${digits ?? ''}';
    return n.length == 6 ? '${n.substring(0, 3)} ${n.substring(3)}' : n;
  }

  void _group(Json e) {
    if (isClosed) return;
    if (e['request'] case {'req': final int req, 'name': final Object name}) {
      final r = e['request'] as Json;
      emit(
        state.copyWith(
          asking: () => Asking(
            req,
            '$name',
            'Computer · ${platformName('${r['platform']}')}',
            _spaced(r['confirm']),
            isComputer: true,
          ),
        ),
      );
    }
    if (e['request_end'] case {'req': final int req}) {
      final now = state.asking;
      if (now != null && now.isComputer && now.id == req) emit(state.copyWith(asking: () => null));
    }
    if (e['join'] case {'state': final String how}) {
      final j = e['join'] as Json;
      if (how == 'removed') return _say('This Mac was removed from its group');
      if (state.joining == null) return;
      emit(
        state.copyWith(
          joining: () => switch (how) {
            'cancelled' => null,
            'connecting' ||
            'waiting' => Joining(name: '${j['name'] ?? state.joining!.name}', confirm: _spaced(j['confirm'])),
            'approved' => Joining(name: state.joining!.name, done: true),
            _ => Joining(name: state.joining!.name, end: JoinEnd.values.asNameMap()[how] ?? JoinEnd.unreachable),
          },
        ),
      );
    }
  }

  PairCode? _codeOf(Json l) {
    final app = l['app'];
    if (l['open'] != true || app is! Map) return null;
    final ends = l['expires'];
    // Seconds or milliseconds, whichever it is.
    final left = ends is num ? (ends > 1e11 ? ends / 1000 : ends) - DateTime.now().millisecondsSinceEpoch / 1000 : 600;
    return PairCode(
      code: '${app['code']}',
      qr: qrOf('${app['qr']}'),
      computerLink: '${(l['computer'] as Map?)?['link'] ?? app['link']}',
      browserCode: _spaced(l['code']),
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
  void linkCopied() {}

  @override
  String whoAt(String link) => Uri.tryParse(link.trim())?.queryParameters['n'] ?? '';

  @override
  Future<void> join(String link, String code) async {
    final uri = Uri.tryParse(link.trim()), isLink = uri?.scheme == 'playdown';
    emit(state.copyWith(joining: () => Joining(name: whoAt(link))));
    final at = link.trim();
    try {
      await _engine.call<Object?>(
        'group_join',
        isLink && code == uri!.queryParameters['c']
            ? {'link': at}
            : {'addr': isLink ? uri!.queryParameters['a'] : at, 'code': code},
      );
    } on Refused {
      if (!isClosed) emit(state.copyWith(joining: () => null));
      rethrow;
    }
  }

  @override
  void unjoin() {
    final j = state.joining;
    if (j != null && !j.done && j.end == null) _engine.tell('group_join_cancel');
    super.unjoin();
  }

  @override
  Future<void> answer(Asking a, {required bool yes, bool viewOnly = false}) => a.isComputer
      ? _engine.call<Object?>('group_decide', {'req': a.id, 'approve': yes})
      : _engine.call<Object?>('remote_decide', {'pid': a.id, 'approve': yes, 'access': viewOnly ? 'view' : 'full'});
}

/// 'macOS', 'Linux'
String platformName(String p) => switch (p) {
  'macos' => 'macOS',
  'linux' => 'Linux',
  _ => p,
};

/// This computer, those of its group, and the devices that were let in.
class LiveDevices extends DevicesCubit {
  LiveDevices(this._engines, this._keep) : _engine = _engines.local, super.of(const [_me]) {
    onClose(_engines.onGroup((e) => e['state'] is Map<String, dynamic> ? _group(e['state'] as Json) : null));
    onClose(_engine.onRemote(_line));
    onClose(
      _engines.each((e) {
        var up = e.up;
        final sub = e.link.statusChanges.listen((_) {
          if (up == e.up || isClosed) return;
          up = e.up;
          if (e != _engine) _show();
        });
        return [() => unawaited(sub.cancel())];
      }),
    );
  }

  static const _me = Device(
    id: thisNode,
    name: 'This Mac',
    kind: DeviceKind.laptop,
    state: DeviceState.on,
    status: 'On',
    isThis: true,
  );

  final Engines _engines;
  final Keep _keep;
  final LocalEngine _engine;
  final _machines = <String, Machine>{};
  var _computers = const <Device>[_me], _others = const <Device>[];

  /// What this computer is called in the group.
  String _id = '';
  bool _known = false;

  @override
  bool get known => _known;

  @override
  Machine? machineOf(String node) => _machines[node];

  /// One that has joined takes no devices of its own; they are kept for when
  /// it leaves.
  void _show() {
    final joined = _computers.any((d) => d.isMaster);
    emit([for (final d in _computers) joined ? d : _opened(d), if (!joined) ..._others]);
  }

  /// The engine here can have reached it before this app has its connection to
  /// it. "Connected" means that what is clicked works.
  Device _opened(Device d) => d.isThis || !d.isUp || _engines.of(d.id).up
      ? d
      : d.copyWith(state: DeviceState.unreachable, status: 'Connecting');

  void _group(Json state) {
    if (isClosed) return;
    _known = true;
    final all = state['computers'];
    final rows = all is List ? all.whereType<Map<String, dynamic>>().toList() : const <Json>[];
    // An engine without groups has no name for this one.
    if (rows.isEmpty) return _show();
    _machines.clear();
    _computers = [for (final c in rows) _computerOf(c)];
    _show();
  }

  Device _computerOf(Json c) {
    final me = c['self'] == true, node = me ? thisNode : '${c['node']}', latency = c['latency_ms'];
    if (me) {
      _id = '${c['node']}';
      _tell('${c['name']}');
    }
    if (c['cores'] is int) {
      _machines[node] = Machine(
        direct: latency is num ? '$latency ms' : '',
        engine: '${c['version']}',
        cores: c['cores'] as int,
        memory: ((c['ram'] as num? ?? 0) / (1 << 30)).round(),
      );
    }
    DateTime? at(Object? t) => t is num ? DateTime.fromMillisecondsSinceEpoch(t.toInt() * 1000) : null;
    final seen = at(c['last_seen']), joined = at(c['joined']);
    return Device(
      id: node,
      name: '${c['name']}',
      kind: me ? DeviceKind.laptop : DeviceKind.desktop,
      state: switch (c['status']) {
        _ when me => DeviceState.on,
        'online' => DeviceState.connected,
        'update' => DeviceState.old,
        _ => DeviceState.unreachable,
      },
      status: switch (c['status']) {
        _ when me => 'On',
        'online' => 'Connected',
        'update' => 'Update needed',
        _ => 'Not reachable',
      },
      isThis: me,
      isMaster: !me && c['master'] == true,
      about: c['platform'] is String ? 'Computer · ${platformName('${c['platform']}')}' : 'Computer',
      viewOnly: c['access'] == 'view',
      paired: joined == null ? '' : dayOfTime(joined),
      seen: seen == null ? '' : agoOf(seen),
    );
  }

  void _line(Json l) {
    if (isClosed || l['event'] != 'devices' || l['devices'] is! List) return;
    _others = [for (final d in (l['devices'] as List).whereType<Map<String, dynamic>>()) _deviceOf(d)];
    _show();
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

  bool _isComputer(String id) => _computers.any((d) => d.id == id);

  @override
  Future<void> rename(String id, String name) async {
    if (id != thisNode) {
      await (_isComputer(id)
          ? _engine.call<Object?>('group_rename', {'node': id, 'name': name})
          : _engine.call<Object?>('remote_rename', {'id': id, 'name': name}));
      return;
    }
    await _engine.call<Object?>('group_rename', {'node': _id, 'name': name});
    // The engine has it now, and tells every other device.
    _keep[_kept] = null;
    _computers = [for (final d in _computers) d.isThis ? d.copyWith(name: name) : d];
    _show();
  }

  /// A name that was chosen here before engines kept one: given to the engine
  /// once, and forgotten.
  static const _kept = 'computerName';

  void _tell(String now) {
    final name = _keep[_kept];
    if (name is! String) return;
    _keep[_kept] = null;
    if (name != now) unawaited(rename(thisNode, name).then((_) {}, onError: (_) {}));
  }

  /// Of this computer: what its master may do here.
  @override
  Future<void> allow(String id, {required bool viewOnly}) => id == thisNode
      ? _engine.call<Object?>('group_access', {'view': viewOnly})
      : _engine.call<Object?>('remote_access', {'id': id, 'access': viewOnly ? 'view' : 'full'});
  @override
  Future<void> revoke(String id) => _isComputer(id)
      ? _engine.call<Object?>('group_remove', {'node': id})
      : _engine.call<Object?>('remote_revoke', {'id': id});
  @override
  void joined() {}
  @override
  Future<void> leave() => _engine.call<Object?>('group_leave');
}
