// The plain things the app shows. No widgets and no state here.
//
// Computers are nodes. A node id is short and stable ('mac', 'mini'); what a
// person reads is Device.name.

import 'package:flutter/foundation.dart';
import 'package:playdown_mobile/data/sync/chat_sync.dart' show ChatRef;

/// A folder on a computer: what one window works on.
@immutable
class Place {
  const Place(this.node, this.path);

  final String node;

  /// '~/code/web-app'
  final String path;

  /// 'web-app'
  String get name => path.substring(path.lastIndexOf('/') + 1);

  @override
  bool operator ==(Object other) => other is Place && other.node == node && other.path == path;

  @override
  int get hashCode => Object.hash(node, path);

  @override
  String toString() => '$node:$path';
}

/// A session is known by its computer and its id: two computers may use the
/// same id.
@immutable
class SessionRef {
  const SessionRef(this.node, this.id);

  final String node, id;

  /// The same for the phone's chat widget.
  ChatRef get chat => ChatRef(node, id);

  @override
  bool operator ==(Object other) => other is SessionRef && other.node == node && other.id == id;

  @override
  int get hashCode => Object.hash(node, id);

  @override
  String toString() => '$node/$id';
}

enum SessionState { ask, work, done, idle, err, off }

enum SessionKind { chat, terminal }

/// What an agent waits for: a permission.
@immutable
class Ask {
  const Ask({required this.req, required this.what, required this.detail, this.trail = ''});

  final String req;

  /// 'Run', 'Edit'
  final String what;

  /// 'pnpm test --filter paging', 'docs/intro.md'
  final String detail;

  /// '+12 −3'
  final String trail;
}

@immutable
class Session {
  const Session({
    required this.ref,
    required this.name,
    required this.place,
    required this.state,
    required this.age,
    this.now = '',
    this.kind = SessionKind.chat,
    this.ask,
    this.model = 'Opus 5.5',
    this.effort = 'High',
    this.mode = 'default',
    this.contextLeft = 80,
    this.tokens = 0,
    this.cost = 0,
    this.terminal,
    this.conversation = '',
  });

  final SessionRef ref;
  final String name;
  final Place place;
  final SessionState state;

  /// Claude Code's own id, as in `claude --resume`; '' before it is known.
  final String conversation;

  /// Since the last change, short: '2 m', '1 h', 'now'.
  final String age;

  /// What it does now, or what came out: 'Editing orders.tsx'.
  final String now;
  final SessionKind kind;
  final Ask? ask;
  final String model, effort;

  /// 'default' (ask first), 'acceptEdits' or 'plan'.
  final String mode;

  /// Percent of the context window still free. Null, as the next two: nobody
  /// says it, as for an agent in a terminal without its status line.
  final int? contextLeft;
  final int? tokens;
  final double? cost;

  /// The terminal it runs in, for [SessionKind.terminal].
  final String? terminal;

  /// 'Opus 5.5 · High'
  String get modelLabel => effort.isEmpty ? model : '$model · $effort';

  static const _same = Object();

  Session copyWith({
    String? name,
    SessionState? state,
    String? age,
    String? now,
    Object? ask = _same,
    String? model,
    String? effort,
    String? mode,
    int? tokens,
  }) => Session(
    ref: ref,
    name: name ?? this.name,
    place: place,
    state: state ?? this.state,
    age: age ?? this.age,
    now: now ?? this.now,
    kind: kind,
    ask: identical(ask, _same) ? this.ask : ask as Ask?,
    model: model ?? this.model,
    effort: effort ?? this.effort,
    mode: mode ?? this.mode,
    contextLeft: contextLeft,
    tokens: tokens ?? this.tokens,
    cost: cost,
    terminal: terminal,
  );
}

/// A session that has ended and can go on.
@immutable
class HistoryEntry {
  const HistoryEntry(
    this.id,
    this.name,
    this.day,
    this.place,
    this.messages, {
    this.open,
    this.at = 0,
    this.words = '',
  });

  final String id, name;

  /// 'Yesterday', 'Mon', '26 Dec'
  final String day;
  final Place place;
  final int messages;

  /// When something was last said, in seconds of the epoch: the newest first.
  final int at;

  /// The session it is open in now, by its id.
  final String? open;

  /// What it is found by besides its name: its own title, what was asked first
  /// and last.
  final String words;

  /// All that a search looks in; also the ID of the conversation.
  String get searched => '$name $id $words';
}

enum DeviceKind { laptop, desktop, phone, tablet, browser }

/// [old]: a computer whose Playdown has to be updated first.
enum DeviceState { on, connected, away, unreachable, old }

@immutable
class Device {
  const Device({
    required this.id,
    required this.name,
    required this.kind,
    required this.state,
    required this.status,
    this.isThis = false,
    this.isMaster = false,
    this.about = '',
    this.via = '',
    this.viewOnly = false,
    this.paired = '',
    this.seen = '',
  });

  final String id, name;
  final DeviceKind kind;
  final DeviceState state;

  /// The words for [state]: 'Connected', 'Not reachable', '2 h ago'.
  final String status;

  /// The computer this app runs on.
  final bool isThis;

  /// This Mac has joined it: it is shown in Devices, and nothing on it opens.
  final bool isMaster;

  /// 'iPhone · Playdown app'
  final String about;

  /// 'iOS app', 'Chrome on Windows'
  final String via;
  final bool viewOnly;

  /// '12 Nov 2026'
  final String paired, seen;

  /// Runs agents; the others only show them.
  bool get isComputer => kind == DeviceKind.laptop || kind == DeviceKind.desktop;

  /// Its sessions and folders are there for this Mac.
  bool get isOpen => isComputer && !isMaster;
  bool get isUp => state == DeviceState.on || state == DeviceState.connected;

  Device copyWith({String? name, bool? viewOnly, bool? isMaster, DeviceState? state, String? status}) => Device(
    id: id,
    name: name ?? this.name,
    kind: kind,
    state: state ?? this.state,
    status: status ?? this.status,
    isThis: isThis,
    isMaster: isMaster ?? this.isMaster,
    about: about,
    via: via,
    viewOnly: viewOnly ?? this.viewOnly,
    paired: paired,
    seen: seen,
  );
}

/// How busy a computer is.
@immutable
class ComputerLoad {
  const ComputerLoad({
    required this.cpu,
    required this.memUsed,
    required this.memTotal,
    required this.cores,
    this.swap,
    this.cpuTrend = const [],
    this.memTrend = const [],
    this.processes = const [],
  });

  /// Percent.
  final int cpu;

  /// GB.
  final double memUsed, memTotal;
  final int cores;

  /// GB of its memory that is on the disk; null when nobody tells.
  final double? swap;

  /// 0 to 1, oldest first, equally far apart.
  final List<double> cpuTrend, memTrend;

  /// The busiest first.
  final List<Process> processes;

  int get memPercent => (memUsed / memTotal * 100).round();

  /// '3.4', of [cores].
  String get coresUsed => (cpu / 100 * cores).toStringAsFixed(1);

  /// '1.2 GB', '310 MB'
  String? get swapWords => switch (swap) {
    null => null,
    final s when s < 1 => '${(s * 1024).round()} MB',
    final s => '${s.toStringAsFixed(1)} GB',
  };

  ComputerLoad now({required int cpu, required double memUsed}) => ComputerLoad(
    cpu: cpu,
    memUsed: (memUsed * 10).round() / 10,
    memTotal: memTotal,
    cores: cores,
    swap: swap,
    cpuTrend: cpuTrend,
    memTrend: memTrend,
    processes: processes,
  );
}

@immutable
class Process {
  const Process(this.name, this.cpu, this.memory);

  final String name;

  /// Percent of the computer.
  final int cpu;

  /// '1.2 GB'
  final String memory;
}

/// A row of 'Top processes' on a computer's page.
@immutable
class ProcessRow {
  const ProcessRow(this.name, this.session, this.cpu, this.memory, {this.own = false, this.pid = 0, this.started = 0});

  /// [session] is what it belongs to, or ''.
  final String name, session;

  /// Percent of the computer.
  final int cpu;
  final String memory;

  /// Playdown itself: it cannot be ended from here.
  final bool own;

  /// Both together are one process; a number alone is used again.
  final int pid, started;
}

/// The computer itself.
@immutable
class Machine {
  const Machine({
    this.direct = '',
    this.address = '',
    this.engine = '0.9.2',
    required this.cores,
    required this.memory,
  });

  /// 'direct, 18 ms'
  final String direct, address;

  /// The version of its engine.
  final String engine;

  /// GB.
  final int cores, memory;
}

/// CPU and memory over time.
@immutable
class LoadHistory {
  const LoadHistory(this.cpu, this.memory, this.ticks);

  /// 0 to 1, oldest first, equally far apart; -1 where nothing was written down.
  final List<double> cpu, memory;

  /// Words under it, equally far apart.
  final List<String> ticks;
}

/// How much of a limit of the Claude plan is used.
@immutable
class Limit {
  const Limit(this.short, this.name, this.note, this.used);

  /// '5H' and '5-hour'
  final String short, name;

  /// 'resets in 1 h 40 m'
  final String note;

  /// Percent used.
  final int used;
}
