// What else the engines tell: the folders, past sessions and load of each
// computer, and the limits.

import 'dart:async';

import 'package:playdown_mobile/data/sync/models.dart' show Json;

import '../data/models.dart';
import '../data/sample/data.dart' show thisNode;
import '../state/accounts.dart';
import '../state/keep.dart';
import '../state/work.dart';
import 'group.dart';
import 'local.dart';
import 'names.dart';

/// The folders that are open in the engine, and those opened here.
class LivePlaces extends PlacesCubit {
  LivePlaces(this._engines, this._keep) : super.of(const []) {
    final stop = _engines.each(
      (e) => [
        e.link.on('workspaces', (_) => _follow()),
        () {
          if (isClosed) return;
          bool there(Place p) => p.node == e.node;
          _own.removeWhere(there);
          _forgotten.removeWhere(there);
          _follow();
        },
      ],
    );
    onClose(stop);
  }

  final Engines _engines;
  final Keep _keep;
  final _forgotten = <Place>{};
  late final _own = [for (final f in _before) Place(thisNode, f)];

  /// The recent folders of the Playdown before 2.0; the engine knows only its own.
  static const kept = 'folders';
  List<String> get _before => [
    if (_keep[kept] case final List<Object?> all)
      for (final f in all)
        if (f is String) f,
  ];

  void _follow() {
    final there = [
      for (final e in _engines.all)
        for (final w in e.link.status.workspaces) e.placeOf(w.root),
    ];
    final all = {..._own, ...there}.where((p) => !_forgotten.contains(p)).toList();
    if (all.length != state.length || all.indexed.any((x) => state[x.$1] != x.$2)) emit(all);
  }

  @override
  void opened(Place p) {
    _forgotten.remove(p);
    if (!state.contains(p)) _own.insert(0, p);
    _follow();
    final on = _engines.of(p.node);
    if (on.up) unawaited(on.workspace(p).then((_) {}, onError: (_) {}));
  }

  @override
  Future<List<String>> inside(String node, String folder) async {
    final on = _engines.of(node);
    try {
      final got = await on.call<Object?>('list_dir', {'path': on.pathOf(Place(node, folder))});
      return [
        for (final e in got is List ? got : const [])
          if (e is Map && e['is_dir'] == true) on.placeOf('${e['path']}').path,
      ]..sort((a, b) => a.toLowerCase().compareTo(b.toLowerCase()));
    } on Refused {
      return const [];
    }
  }

  @override
  Future<Place> real(Place p) async {
    final on = _engines.of(p.node);
    if (!on.up) return p;
    final ws = await on.workspace(p);
    // The list with it comes before or after the answer.
    for (var i = 0; i < 40; i++) {
      final there = on.link.status.workspaces.where((w) => w.ws == ws).firstOrNull;
      if (there != null) return on.placeOf(there.root);
      await Future<void>.delayed(const Duration(milliseconds: 25));
    }
    return p;
  }

  @override
  void forget(Place p) {
    _own.remove(p);
    _forgotten.add(p);
    if (p.node == thisNode && _before.contains(p.path)) _keep[kept] = [..._before]..remove(p.path);
    _follow();
  }
}

/// 'Just now', '12 m ago', '2 h ago', then the day.
String agoOf(DateTime t) {
  final d = DateTime.now().difference(t);
  if (d.inMinutes < 1) return 'Just now';
  if (d.inHours < 1) return '${d.inMinutes} m ago';
  return d.inHours < 12 ? '${d.inHours} h ago' : dayOfTime(t);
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

/// Of a row of `ui_history`: its own title, the last one it got; without one what
/// was last asked.
String titleOf(Map<String, dynamic> s) => switch ('${s['p'] ?? ''}') {
  final asked when asked.isNotEmpty && s['t'] == 'Untitled session' => asked,
  _ => '${s['t']}',
};

class LiveHistory extends HistoryCubit {
  LiveHistory(this._engines, this._names) : super.of(const []) {
    final stop = _engines.each(
      (e) => [
        e.link.on('ui_history', (x) => _got(e, x)),
        () {
          _of.removeWhere((p, _) => p.node == e.node);
          if (!isClosed) _show();
        },
      ],
    );
    onClose(stop);
  }

  final Engines _engines;
  final SessionNames _names;
  final _of = <Place, List<HistoryEntry>>{};

  @override
  bool get remembers => true;

  @override
  void look([Place? place]) {
    for (final e in place != null ? [_engines.of(place.node)] : _engines.all) {
      for (final root in place != null ? [e.pathOf(place)] : e.link.status.workspaces.map((w) => w.root)) {
        e.link.send({'op': 'ui_history', 'cwd': root, 'limit': 200});
      }
    }
  }

  void _got(Engine on, Json e) {
    if (isClosed || e['sessions'] is! List) return;
    final place = on.placeOf('${e['cwd']}');
    _of[place] = [
      for (final s in (e['sessions'] as List).whereType<Map<String, dynamic>>())
        HistoryEntry(
          '${s['id']}',
          _names['${s['id']}'] ?? titleOf(s),
          dayOfTime(DateTime.fromMillisecondsSinceEpoch((s['m'] as int? ?? 0) * 1000)),
          place,
          s['c'] as int? ?? 0,
          open: s['rid'] as String?,
          at: s['m'] as int? ?? 0,
          words: '${s['t']} ${s['f'] ?? ''} ${s['p'] ?? ''}',
        ),
    ];
    _show();
  }

  void _show() => emit([for (final all in _of.values) ...all]..sort((a, b) => b.at.compareTo(a.at)));

  /// It runs again; it is in the engine's list as open the next time.
  @override
  void remove(String id) {
    for (final all in _of.values) {
      all.removeWhere((h) => h.id == id);
    }
    super.remove(id);
  }
}

/// The CPU and memory of a `usage_history` over the last [span] seconds in
/// [wide] steps, from 0 to 1 of the computer; -1 where nothing was measured.
(List<double>, List<double>) lineOf(Json got, int span, int wide) {
  final end = DateTime.now().millisecondsSinceEpoch ~/ 1000;
  final cores = got['cores'] as num, ram = got['ram'] as num, step = got['step'] as int;
  final cpu = List.filled(wide, 0.0), mem = List.filled(wide, 0.0), n = List.filled(wide, 0);
  for (final p in (got['points'] as List).cast<Map<String, dynamic>>()) {
    final i = (((p['t'] as int) - end + span) * wide / span).floor();
    if (i < 0) continue;
    final at = i.clamp(0, wide - 1);
    cpu[at] += (p['cpu'] as num) / cores;
    mem[at] += (p['mem'] as num) / ram;
    n[at]++;
  }
  final gap = (2 * step * wide / span).ceil();
  List<double> line(List<double> sum) => filled(sum, n, gap, most: 1);
  return (line(cpu), line(mem));
}

/// The average of each slot: [sum] of [n] values. A slot that is empty only
/// because the points are further apart than the slots goes on as before; a
/// real gap is longer than [gap], two steps. -1: nothing was measured.
List<double> filled(List<double> sum, List<int> n, int gap, {double most = double.infinity}) {
  final wide = sum.length, out = List.filled(wide, -1.0);
  var last = -1;
  for (var i = 0; i < wide; i++) {
    if (n[i] == 0) continue;
    out[i] = (sum[i] / n[i]).clamp(0, most);
    if (last >= 0 && i - last <= gap) out.fillRange(last + 1, i, out[last]);
    last = i;
  }
  if (last >= 0 && wide - 1 - last <= gap) out.fillRange(last + 1, wide, out[last]);
  return out;
}

/// Under a chart that ends now: [range] 0 an hour, 1 a day, 2 a week.
List<String> ticksOf(int range) {
  String two(int v) => '$v'.padLeft(2, '0');
  final end = DateTime.now(), span = Duration(seconds: spans[range]);
  return [
    for (var i = 0; i < 4; i++)
      if (end.subtract(span - span * i ~/ 4) case final t)
        range == 2 ? dayOfTime(t) : '${two(t.hour)}:${two(t.minute)}',
    'now',
  ];
}

/// Seconds of an hour, a day and a week.
const spans = [3600, 86400, 604800];

class LiveLoads extends LoadsCubit {
  LiveLoads(this._engines) : super.of(const {}) {
    final stop = _engines.each((e) {
      final of = _of[e.node] = _Load(e);
      // The window was there before the engine.
      if (watched(e.node)) begin(e.node);
      return [
        e.link.on('usage', (x) => _point(of, x)),
        e.link.on('hello', (_) => of.on ? begin(e.node) : null),
        () {
          _of.remove(e.node);
          if (!isClosed) emit({...state}..remove(e.node));
        },
      ];
    });
    onClose(stop);
  }

  final Engines _engines;
  final _of = <String, _Load>{};
  int _looking = 0;

  /// The line under a ring has this many points at most.
  static const _shown = 60;

  @override
  void begin(String node) {
    final of = _of[node];
    if (of == null) return;
    of.on = true;
    if (!of.engine.up) return;
    of.engine.tell('usage_watch', {'on': true});
    unawaited(_hour(of));
  }

  @override
  void rest(String node) {
    final of = _of[node];
    if (of == null) return;
    of.on = false;
    of.engine.tell('usage_watch', {'on': false});
  }

  Future<void> _hour(_Load of) async {
    try {
      final got = await of.engine.call<Json>('usage_history', {'range': '1h'});
      of.cores = got['cores'] as num;
      of.ram = got['ram'] as num;
      final points = (got['points'] as List).cast<Map<String, dynamic>>();
      of.cpu.clear();
      of.mem.clear();
      final step = (points.length / _shown).ceil().clamp(1, 1 << 20);
      for (var i = 0; i < points.length; i += step) {
        final part = points.skip(i).take(step);
        of.cpu.add(part.fold<num>(0, (n, p) => n + (p['cpu'] as num)) / part.length / of.cores);
        of.mem.add(part.fold<num>(0, (n, p) => n + (p['mem'] as num)) / part.length / of.ram);
      }
      // At once; their names take longer.
      if (points.isNotEmpty) _show(of, points.last);
      await _processes(of);
      if (points.isNotEmpty) _show(of, of.last ?? points.last);
    } on Refused {
      // No meters in this engine: none are shown.
    }
  }

  Future<void> _processes(_Load of) async {
    try {
      final rows = (await of.engine.call<Json>('top_processes', {'by': 'cpu', 'limit': 8}))['rows'];
      of.rows = [
        for (final p in (rows as List).cast<Map<String, dynamic>>())
          ProcessRow(
            '${p['name']}',
            p['app'] is String && p['app'] != p['name'] ? '${p['app']}' : '',
            ((p['cpu'] as num? ?? 0) * 100 / of.cores).round(),
            _size(p['mem'] as num? ?? 0),
            own: p['own'] == true,
            pid: p['pid'] as int,
            started: p['started'] as int,
          ),
      ];
      of.top = [for (final p in of.rows.take(5)) Process(p.session.isEmpty ? p.name : p.session, p.cpu, p.memory)];
    } on Refused {
      of.rows = const [];
      of.top = const [];
    }
  }

  static String _size(num bytes) =>
      bytes < 1 << 30 ? '${(bytes / (1 << 20)).round()} MB' : '${(bytes / (1 << 30)).toStringAsFixed(1)} GB';

  @override
  List<ProcessRow> rowsOf(String node) => _of[node]?.rows ?? const [];

  @override
  void Function() watchRows() {
    _looking++;
    return () => _looking--;
  }

  @override
  Future<void> endProcess(String node, ProcessRow p) async {
    final of = _of[node];
    if (of == null) return;
    await of.engine.call<Object?>('kill_process', {'pid': p.pid, 'started': p.started});
    of.rows = [
      for (final x in of.rows)
        if (x.pid != p.pid) x,
    ];
    if (!isClosed) emit({...state});
  }

  @override
  Future<void> clearHistory() => _engines.local.call<Object?>('usage_clear');

  /// Points of the line on the page of a computer.
  static const _wide = 240;

  @override
  Future<LoadHistory> history(String node, int range) async {
    final got = await _engines.of(node).call<Json>('usage_history', {
      'range': const ['1h', '24h', '7d'][range],
    });
    final (cpu, mem) = lineOf(got, spans[range], _wide);
    return LoadHistory(cpu, mem, ticksOf(range));
  }

  void _point(_Load of, Json e) {
    final p = e['point'];
    if (e['id'] != null || p is! Map<String, dynamic> || isClosed || !of.on || !due(of.engine.node)) return;
    // A point of the line stands for a minute.
    if (++of.points % 12 == 0) {
      of.cpu.add((p['cpu'] as num) / of.cores);
      of.mem.add((p['mem'] as num) / of.ram);
      if (of.cpu.length > _shown) of.cpu.removeAt(0);
      if (of.mem.length > _shown) of.mem.removeAt(0);
    }
    // Often while somebody looks at them.
    if (_looking > 0 || of.points % 12 == 0) {
      unawaited(_processes(of).then((_) => _show(of, p)));
    }
    _show(of, p);
  }

  void _show(_Load of, Json p) {
    of.last = p;
    if (isClosed || _of[of.engine.node] != of) return;
    emit({...state, of.engine.node: of.now(p)});
  }
}

/// The meters of one computer.
class _Load {
  _Load(this.engine);

  final Engine engine;
  bool on = false;
  num cores = 1, ram = 1;
  double? swap;
  final cpu = <double>[], mem = <double>[];
  List<Process> top = const [];
  List<ProcessRow> rows = const [];
  int points = 0;

  /// Shown now.
  Json? last;

  ComputerLoad now(Json p) => ComputerLoad(
    cpu: ((p['cpu'] as num) / cores * 100).round().clamp(0, 100),
    memUsed: ((p['mem'] as num) / (1 << 30) * 10).round() / 10,
    memTotal: ram / (1 << 30),
    cores: cores.round(),
    // The history has none: as it was.
    swap: swap = switch (p['swap']) {
      final num bytes => bytes / (1 << 30),
      _ => swap,
    },
    cpuTrend: [...cpu],
    memTrend: [...mem],
    processes: top,
  );
}

class LiveLimits extends LimitsCubit {
  LiveLimits(this._engine, this._accounts) : super.of(const []) {
    onClose(_engine.link.on('hello', (_) => unawaited(look())));
    final often = Timer.periodic(const Duration(minutes: 3), (_) => _engine.up ? unawaited(look()) : null);
    onClose(often.cancel);
    // Connected, disconnected or allowed just now.
    (bool, bool?, bool?) how(Accounts a) => (a.statusLine, a.quota?.on, a.quota?.locked);
    var was = how(_accounts.state);
    final sub = _accounts.stream.listen((a) {
      if (was == (was = how(a))) return;
      if (_engine.up) unawaited(look());
    });
    onClose(sub.cancel);
  }

  final LocalEngine _engine;

  final AccountsCubit _accounts;

  @override
  String get plan => _accounts.state.plan;

  @override
  Future<void> look() async {
    try {
      final claude = (await _engine.call<Json>('limits'))['claude'];
      if (isClosed || claude is! Map) return;
      emit([
        for (final (key, short, name) in const [('five_hour', '5H', '5-hour'), ('seven_day', 'W', 'Weekly')])
          if (claude[key] case {'used_percentage': final num used})
            Limit(
              short,
              name,
              claude[key]['resets_at'] is num ? 'resets in ${untilThen(claude[key]['resets_at'] as num)}' : '',
              used.round().clamp(0, 100),
            ),
      ]);
    } on Refused {
      // Shown as they were.
    }
  }
}

/// From now to [at], in seconds: '1 h 40 m'.
String untilThen(num at) {
  final d = DateTime.fromMillisecondsSinceEpoch(at.toInt() * 1000).difference(DateTime.now());
  if (d.isNegative) return 'a moment';
  if (d.inDays > 0) return '${d.inDays} d ${d.inHours % 24} h';
  return d.inHours > 0 ? '${d.inHours} h ${d.inMinutes % 60} m' : '${d.inMinutes} m';
}
