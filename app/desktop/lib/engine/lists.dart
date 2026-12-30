// What else the engine tells: this computer, its folders, past sessions, the
// load and the limits.

import 'dart:async';

import 'package:playdown_mobile/data/sync/models.dart' show Json;

import '../data/models.dart';
import '../data/sample/data.dart' show thisNode;
import '../state/work.dart';
import 'local.dart';

class LiveDevices extends DevicesCubit {
  LiveDevices(this._engine)
    : super.of(const [
        Device(
          id: thisNode,
          name: 'This Mac',
          kind: DeviceKind.laptop,
          state: DeviceState.on,
          status: 'This Mac',
          isThis: true,
        ),
      ]) {
    onClose(_engine.link.on('hello', (_) => unawaited(_ask())));
  }

  final LocalEngine _engine;

  Future<void> _ask() async {
    try {
      final all = (await _engine.call<Json>('group_state'))['computers'];
      final me = all is List ? all.whereType<Map<String, dynamic>>().where((c) => c['self'] == true).firstOrNull : null;
      if (me != null && !isClosed) change(thisNode, (d) => d.copyWith(name: '${me['name']}'));
    } on Refused {
      // An engine without groups has no name for it.
    }
  }
}

/// The folders that are open in the engine, and those opened here.
class LivePlaces extends PlacesCubit {
  LivePlaces(this._engine) : super.of(const []) {
    onClose(_engine.link.on('workspaces', (_) => _follow()));
  }

  final LocalEngine _engine;
  final _own = <Place>[], _forgotten = <Place>{};

  void _follow() {
    final there = [for (final w in _engine.link.status.workspaces) _engine.placeOf(w.root)];
    final all = {..._own, ...there}.where((p) => !_forgotten.contains(p)).toList();
    if (all.length != state.length || all.indexed.any((x) => state[x.$1] != x.$2)) emit(all);
  }

  @override
  void opened(Place p) {
    _forgotten.remove(p);
    if (!state.contains(p)) _own.insert(0, p);
    _follow();
    if (_engine.up) unawaited(_engine.workspace(p).then((_) {}, onError: (_) {}));
  }

  @override
  Future<List<String>> inside(String node, String folder) async {
    try {
      final got = await _engine.call<Object?>('list_dir', {'path': _engine.pathOf(Place(node, folder))});
      return [
        for (final e in got is List ? got : const [])
          if (e is Map && e['is_dir'] == true) _engine.placeOf('${e['path']}').path,
      ]..sort((a, b) => a.toLowerCase().compareTo(b.toLowerCase()));
    } on Refused {
      return const [];
    }
  }

  @override
  void forget(Place p) {
    _own.remove(p);
    _forgotten.add(p);
    _follow();
  }
}

/// 'Today', 'Yesterday', 'Mon', '26 Dec'
String dayOfTime(DateTime t, [DateTime? now]) {
  final n = now ?? DateTime.now();
  final days = DateTime(n.year, n.month, n.day).difference(DateTime(t.year, t.month, t.day)).inHours / 24;
  const week = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'];
  const months = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];
  return switch (days.round()) {
    <= 0 => 'Today',
    1 => 'Yesterday',
    < 7 => week[t.weekday - 1],
    _ => '${t.day} ${months[t.month - 1]}',
  };
}

class LiveHistory extends HistoryCubit {
  LiveHistory(this._engine) : super.of(const []) {
    onClose(_engine.link.on('ui_history', _got));
  }

  final LocalEngine _engine;
  final _of = <Place, List<HistoryEntry>>{};

  @override
  bool get remembers => true;

  @override
  void look([Place? place]) {
    for (final root in place != null ? [_engine.pathOf(place)] : _engine.link.status.workspaces.map((w) => w.root)) {
      _engine.link.send({'op': 'ui_history', 'cwd': root, 'limit': 200});
    }
  }

  void _got(Json e) {
    if (isClosed || e['sessions'] is! List) return;
    final place = _engine.placeOf('${e['cwd']}');
    _of[place] = [
      for (final s in (e['sessions'] as List).whereType<Map<String, dynamic>>())
        HistoryEntry(
          '${s['id']}',
          '${s['t']}',
          dayOfTime(DateTime.fromMillisecondsSinceEpoch((s['m'] as int? ?? 0) * 1000)),
          place,
          s['c'] as int? ?? 0,
          open: s['rid'] as String?,
        ),
    ];
    emit([for (final all in _of.values) ...all]);
  }

  /// It runs again; it is in the engine's list as open the next time.
  @override
  void remove(String id) {
    for (final all in _of.values) {
      all.removeWhere((h) => h.id == id);
    }
    super.remove(id);
  }
}

class LiveLoads extends LoadsCubit {
  LiveLoads(this._engine) : super.of(const {}) {
    onClose(_engine.link.on('usage', _point));
    onClose(_engine.link.on('hello', (_) => _on ? begin() : null));
  }

  final LocalEngine _engine;
  bool _on = false;
  num _cores = 1, _ram = 1;
  final _cpu = <double>[], _mem = <double>[];
  List<Process> _top = const [];
  int _points = 0;

  /// The line under a ring has this many points at most.
  static const _shown = 60;

  @override
  void begin() {
    _on = true;
    if (!_engine.up) return;
    _engine.tell('usage_watch', {'on': true});
    unawaited(_hour());
  }

  @override
  void rest() {
    _on = false;
    _engine.tell('usage_watch', {'on': false});
  }

  Future<void> _hour() async {
    try {
      final got = await _engine.call<Json>('usage_history', {'range': '1h'});
      _cores = got['cores'] as num;
      _ram = got['ram'] as num;
      final points = (got['points'] as List).cast<Map<String, dynamic>>();
      _cpu.clear();
      _mem.clear();
      final step = (points.length / _shown).ceil().clamp(1, 1 << 20);
      for (var i = 0; i < points.length; i += step) {
        final part = points.skip(i).take(step);
        _cpu.add(part.fold<num>(0, (n, p) => n + (p['cpu'] as num)) / part.length / _cores);
        _mem.add(part.fold<num>(0, (n, p) => n + (p['mem'] as num)) / part.length / _ram);
      }
      await _processes();
      if (points.isNotEmpty && !isClosed) _show(points.last);
    } on Refused {
      // No meters in this engine: none are shown.
    }
  }

  Future<void> _processes() async {
    try {
      final rows = (await _engine.call<Json>('top_processes'))['rows'];
      _top = [
        for (final p in (rows as List).take(5).cast<Map<String, dynamic>>())
          Process(
            '${p['app'] ?? p['name']}',
            ((p['cpu'] as num? ?? 0) * 100 / _cores).round(),
            '${((p['mem'] as num) / (1 << 30)).toStringAsFixed(1)} GB',
          ),
      ];
    } on Refused {
      _top = const [];
    }
  }

  void _point(Json e) {
    final p = e['point'];
    if (e['id'] != null || p is! Map<String, dynamic> || isClosed || !due) return;
    // A point of the line stands for a minute.
    if (++_points % 12 == 0) {
      _cpu.add((p['cpu'] as num) / _cores);
      _mem.add((p['mem'] as num) / _ram);
      if (_cpu.length > _shown) _cpu.removeAt(0);
      if (_mem.length > _shown) _mem.removeAt(0);
      unawaited(_processes());
    }
    _show(p);
  }

  void _show(Json p) => emit({
    thisNode: ComputerLoad(
      cpu: ((p['cpu'] as num) / _cores * 100).round().clamp(0, 100),
      memUsed: ((p['mem'] as num) / (1 << 30) * 10).round() / 10,
      memTotal: _ram / (1 << 30),
      cpuTrend: [..._cpu],
      memTrend: [..._mem],
      processes: _top,
    ),
  });
}

class LiveLimits extends LimitsCubit {
  LiveLimits(this._engine) : super.of(const []) {
    onClose(_engine.link.on('hello', (_) => unawaited(_ask())));
    final often = Timer.periodic(const Duration(minutes: 3), (_) => _engine.up ? unawaited(_ask()) : null);
    onClose(often.cancel);
  }

  final LocalEngine _engine;

  /// The engine does not say which plan it is.
  @override
  String get plan => '';

  Future<void> _ask() async {
    try {
      final claude = (await _engine.call<Json>('limits'))['claude'];
      if (isClosed || claude is! Map) return;
      emit([
        for (final (key, name) in const [('five_hour', '5-hour'), ('seven_day', 'Weekly')])
          if (claude[key] case {'used_percentage': final num used, 'resets_at': final num at})
            Limit(name, 'resets in ${_in(at)}', (100 - used).round().clamp(0, 100)),
      ]);
    } on Refused {
      // Shown as they were.
    }
  }

  static String _in(num at) {
    final d = DateTime.fromMillisecondsSinceEpoch(at.toInt() * 1000).difference(DateTime.now());
    if (d.isNegative) return 'a moment';
    if (d.inDays > 0) return '${d.inDays} d ${d.inHours % 24} h';
    return d.inHours > 0 ? '${d.inHours} h ${d.inMinutes % 60} m' : '${d.inMinutes} m';
  }
}
