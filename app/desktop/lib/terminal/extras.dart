// What the terminals need beside TerminalsCubit in this round: how a program
// ended, an agent that runs in one, find and focus. It sits between the screen
// and the pretend shell and adds a few commands to it:
//
//   exit          the shell ends          claude    an agent in the terminal
//   pnpm build    fails with exit code 1

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';
import 'package:xterm/xterm.dart';

import '../data/models.dart';
import '../state/sources.dart';
import '../state/terminals.dart';

enum TermEnd { none, exited, failed, noStart }

class TermInfo {
  TermInfo._(this.id);

  final String id;
  final finding = ValueNotifier(false);
  final focus = FocusNode(debugLabel: 'Terminal');
  TermEnd end = TermEnd.none;

  /// The exit code of [TermEnd.failed].
  int code = 1;
  bool agent = false;

  /// The device that uses it now: 'iPhone'.
  String? usedOn;

  String _line = '';
  void Function(String)? _shell;
  bool get _deaf => end != TermEnd.none || usedOn != null;

  void _tell(Term? t) {
    agent = t?.agent ?? false;
    usedOn = t?.usedOn;
    code = t?.exit ?? 1;
    end = switch (t?.exit) {
      null => TermEnd.none,
      0 => TermEnd.exited,
      _ => TermEnd.failed,
    };
  }

  void _dispose() {
    finding.dispose();
    focus.dispose();
  }
}

class TermExtras extends ChangeNotifier {
  TermExtras._(this._deps, this._terms) {
    // Lives as long as the terminals do.
    _terms.stream.listen((_) => _tidy());
    _engine.addListener(notifyListeners);
  }

  static final _all = Expando<TermExtras>();

  static TermExtras of(BuildContext context) => from(context.deps);
  static TermExtras from(Deps deps) {
    final terms = deps.read<TerminalsCubit>();
    return _all[terms] ??= TermExtras._(deps, terms);
  }

  final Deps _deps;
  final TerminalsCubit _terms;
  final Map<String, TermInfo> _info = {};
  bool get _pretend => withSample && _terms.pretend;
  SessionSource get _engine => _deps.read<SessionSource>();

  static const _red = '\x1b[31m', _green = '\x1b[32m', _grey = '\x1b[90m', _blue = '\x1b[94m', _off = '\x1b[0m';

  /// How it ended, without starting to follow it.
  TermEnd endOf(String id) => _pretend ? _info[id]?.end ?? TermEnd.none : info(id).end;

  TermInfo info(String id) => _info[id] ??= _take(id);

  TermInfo _take(String id) {
    final it = TermInfo._(id);
    if (!_pretend) return it.._tell(_terms.find(id));
    final screen = _terms.screen(id);
    if (screen == null) return it;
    it._shell = screen.onOutput;
    screen.onOutput = (keys) => _typed(it, screen, keys);
    // Opened to run an agent (History, 'New agent in terminal').
    if (_terms.find(id)?.name.startsWith('claude') ?? false) {
      screen.write('claude\r\n');
      _agent(it, screen);
    }
    return it;
  }

  void _typed(TermInfo t, Terminal screen, String keys) {
    if (t._deaf) return;
    // Arrows and the like; the pretend shell has no history.
    keys = keys.replaceAll(RegExp(r'\x1b\[[0-9;]*[A-Za-z~]|\x1bO.'), '');
    if (t.agent) return _toAgent(t, screen, keys);
    final running = _terms.find(t.id)?.running ?? false;
    for (final (i, c) in keys.characters.indexed) {
      if (c == '\r' || c == '\n') {
        final line = t._line.trim();
        t._line = '';
        // The rest is for what runs now.
        if (!running && _own(t, screen, line)) return _typed(t, screen, keys.characters.skip(i + 1).string);
      } else if (c == '\x7f') {
        if (t._line.isNotEmpty) t._line = t._line.substring(0, t._line.length - 1);
      } else if (c.codeUnitAt(0) >= 32) {
        t._line += c;
      } else if (c == '\x03') {
        t._line = '';
      }
      t._shell?.call(c);
    }
  }

  bool _own(TermInfo t, Terminal screen, String line) {
    switch (line) {
      case 'exit':
        screen.write('\r\n$_grey[process exited]$_off');
        t.end = TermEnd.exited;
      case 'pnpm build':
        screen.write(
          '\r\n${_red}src/api/paging.ts(17,5): error TS2322$_off\r\n'
          'ELIFECYCLE Command failed.\r\n',
        );
        t.end = TermEnd.failed;
      case 'claude':
        screen.write('\r\n');
        _agent(t, screen);
      default:
        return false;
    }
    notifyListeners();
    return true;
  }

  // ---- an agent in a terminal ----

  void _agent(TermInfo t, Terminal screen) {
    t.agent = true;
    screen.write('\r\n$_grey  Claude Code, a sample. Type a message. ⌃C ends it.$_off\r\n\r\n$_blue>$_off ');
  }

  void _toAgent(TermInfo t, Terminal screen, String keys) {
    for (final c in keys.characters) {
      if (c == '\x03') {
        t
          ..agent = false
          .._line = '';
        // The shell still has the typed 'claude': this gives a clean line.
        t._shell?.call(c);
        notifyListeners();
      } else if (c == '\r' || c == '\n') {
        final said = t._line.trim();
        t._line = '';
        screen.write(
          said.isEmpty
              ? '\r\n$_blue>$_off '
              : '\r\n\r\n$_green●$_off This is a sample answer. No agent runs in this version.\r\n\r\n$_blue>$_off ',
        );
      } else if (c == '\x7f') {
        if (t._line.isEmpty) continue;
        t._line = t._line.substring(0, t._line.length - 1);
        screen.write('\b \b');
      } else if (c.codeUnitAt(0) >= 32) {
        t._line += c;
        screen.write(c);
      }
    }
  }

  // ---- what the band under a terminal offers ----

  /// A real shell that ended is gone, with what ran in it.
  bool get canRunAgain => _pretend;

  /// The same command again on an empty screen.
  void runAgain(String id) {
    final t = info(id), screen = _terms.screen(id);
    final failed = t.end == TermEnd.failed;
    t.end = TermEnd.none;
    _terms
      ..interrupt(id)
      ..clear(id);
    if (failed) screen?.textInput('pnpm build\r');
    notifyListeners();
  }

  /// The shell could not be started, or a phone has it: for the states of the
  /// design, until the engine tells of them.
  void show(String id, {TermEnd end = TermEnd.none, String? usedOn}) {
    info(id)
      ..end = end
      ..usedOn = usedOn;
    if (end == TermEnd.noStart) {
      _terms.screen(id)?.write('\x1b[2J\x1b[3J\x1b[H$_red[spawn /bin/zsh: No such file or directory]$_off');
    }
    notifyListeners();
  }

  void takeOver(String id) => _pretend ? show(id) : _terms.takeOver(id);

  bool online(String id) {
    final node = _terms.find(id)?.place.node;
    return node == null || _engine.linkOf(node).online;
  }

  /// The mark of a terminal; null: the red ✕ of one that failed.
  SessionState? glyph(Term t) {
    final i = info(t.id);
    return switch (i.end) {
      TermEnd.failed || TermEnd.noStart => null,
      TermEnd.exited => SessionState.idle,
      TermEnd.none => t.running || i.agent ? SessionState.work : SessionState.idle,
    };
  }

  /// Something would be lost when it closes.
  bool busy(Term t) => info(t.id).end == TermEnd.none && (t.running || info(t.id).agent);

  void _tidy() {
    for (final id in _info.keys.toList()) {
      final t = _terms.find(id);
      if (t == null) {
        _info.remove(id)!._dispose();
      } else if (!_pretend) {
        _info[id]!._tell(t);
      }
    }
  }
}
