// Terminals. Each one is a real xterm screen; behind it is a small pretend
// shell (ls, pwd, echo, date, clear) until the engine brings real ones.

import 'package:flutter/foundation.dart';
import 'package:playdown_mobile/app/di/di.dart';
import 'package:xterm/xterm.dart';

import '../data/models.dart';
import '../data/sample/data.dart';
import 'files.dart';

@immutable
class Term {
  const Term({
    required this.id,
    required this.name,
    required this.place,
    this.running = false,
    this.agent = false,
    this.usedOn,
    this.exit,
  });

  final String id, name;
  final Place place;

  /// A program runs in it: the turning mark, and a question before it closes.
  final bool running;

  /// Claude Code runs in it. The pretend shell says so in TermExtras.
  final bool agent;

  /// The device that uses it now.
  final String? usedOn;

  /// Its shell has ended with this code; null while it runs.
  final int? exit;

  Term copyWith({String? name, bool? running}) => Term(
    id: id,
    name: name ?? this.name,
    place: place,
    running: running ?? this.running,
    agent: agent,
    usedOn: usedOn,
    exit: exit,
  );
}

class TerminalsCubit extends AppCubit<List<Term>> {
  TerminalsCubit(FilesCubit this._files) : super(const []) {
    _add(const Term(id: 'dev', name: 'pnpm dev', place: webApp, running: true), pnpm: true);
    _add(const Term(id: 'zsh', name: 'zsh', place: webApp));
    _add(const Term(id: 'api', name: 'zsh', place: apiMac));
  }

  /// Of the engine.
  TerminalsCubit.of(super.all) : _files = null;

  final FilesCubit? _files;

  /// The shells are the sample's own.
  bool get pretend => _files != null;
  final Map<String, _Shell> _shells = {};
  int _next = 1;

  Term? find(String id) => state.where((t) => t.id == id).firstOrNull;
  List<Term> at(Place? p) => [
    for (final t in state)
      if (t.place == p) t,
  ];

  /// The screen of [id], to give to a TerminalView; null once it is closed.
  Terminal? screen(String id) => _shells[id]?.screen;

  /// A terminal is on the screen until what this returns is called: only then
  /// its output has to come.
  void Function() show(String id) => () {};

  /// This computer uses it again, not the phone.
  void takeOver(String id) {}

  /// A new shell in [place], or Claude Code with [agent]; its id. Throws
  /// `Refused`.
  Future<String> open(Place place, {String name = 'zsh', bool agent = false}) async {
    final id = 't${_next++}';
    _add(Term(id: id, name: name, place: place));
    return id;
  }

  void rename(String id, String name) => _change(id, (t) => t.copyWith(name: name));

  /// Ctrl-C: the program ends, the shell stays.
  void interrupt(String id) => _shells[id]?.typed('\x03');

  void clear(String id) => _shells[id]?.clear();

  /// Types [command] and Return.
  void run(String id, String command) => _shells[id]?.typed('$command\r');

  /// Ends the shell and what runs in it.
  void end(String id) {
    _shells.remove(id);
    emit([
      for (final t in state)
        if (t.id != id) t,
    ]);
  }

  /// Those of a computer that left the group; they go on there.
  void forget(String node) {
    for (final t in [
      for (final t in state)
        if (t.place.node == node) t,
    ]) {
      end(t.id);
    }
  }

  void _change(String id, Term Function(Term t) how) => emit([for (final t in state) t.id == id ? how(t) : t]);

  void _add(Term t, {bool pnpm = false}) {
    final shell = _Shell(t, () => _files!.of(t.place), (running) => _change(t.id, (t) => t.copyWith(running: running)));
    _shells[t.id] = shell;
    emit([...state, t]);
    pnpm ? shell.startDev() : shell.prompt();
  }
}

class _Shell {
  _Shell(this.term, this._files, this._running) : _busy = term.running {
    screen.onOutput = typed;
  }

  final Term term;
  final FolderFiles Function() _files;
  final void Function(bool running) _running;
  final Terminal screen = Terminal(maxLines: 10000);
  String _line = '';
  bool _busy;

  static const _green = '\x1b[32m', _grey = '\x1b[90m', _link = '\x1b[94m', _end = '\x1b[0m';

  void prompt() => screen.write('$_green${term.place.name}$_end ${_grey}main$_end \$ ');

  void startDev() {
    prompt();
    screen.write(
      'pnpm dev\r\n\r\n  dev server ready in 412 ms\r\n'
      '  ${_grey}Local$_end    ${_link}http://localhost:5173/$_end\r\n'
      '  ${_grey}Network$_end  ${_link}http://192.168.1.24:5173/$_end\r\n\r\n'
      '${_grey}10:42:10$_end GET /orders?limit=50 ${_green}200$_end 38 ms\r\n'
      '${_grey}10:42:10$_end GET /orders?cursor=b3JkXzUw&limit=50 ${_green}200$_end 31 ms\r\n',
    );
  }

  void clear() {
    screen.write('\x1b[2J\x1b[3J\x1b[H');
    if (!_busy) {
      prompt();
      screen.write(_line);
    }
  }

  void typed(String keys) {
    for (final c in keys.replaceAll(RegExp(r'\x1b\[[0-9;]*[A-Za-z~]|\x1bO.'), '').split('')) {
      if (c == '\x03') {
        screen.write('^C\r\n');
        _line = '';
        if (_busy) _set(false);
        prompt();
      } else if (_busy) {
        continue;
      } else if (c == '\r' || c == '\n') {
        screen.write('\r\n');
        final line = _line.trim();
        _line = '';
        _run(line);
      } else if (c == '\x7f') {
        if (_line.isEmpty) continue;
        _line = _line.substring(0, _line.length - 1);
        screen.write('\b \b');
      } else if (c.codeUnitAt(0) >= 32) {
        _line += c;
        screen.write(c);
      }
    }
  }

  void _run(String line) {
    final word = line.split(' ').first;
    switch (word) {
      case '':
        break;
      case 'clear':
        return clear();
      case 'ls':
        _say(
          [
            for (final e in _files().children())
              if (!e.name.startsWith('.')) e.name,
          ].join('  '),
        );
      case 'pwd':
        _say(term.place.path.replaceFirst('~', '/Users/dina'));
      case 'echo':
        _say(line.length > 5 ? line.substring(5) : '');
      case 'date':
        _say('Wed 30 Dec 2026 10:42:10');
      case 'pnpm' when line == 'pnpm dev':
        _say('\r\n  dev server ready in 398 ms');
        return _set(true);
      default:
        _say('zsh: command not found: $word');
    }
    prompt();
  }

  void _say(String s) => screen.write('$s\r\n');

  void _set(bool busy) {
    _busy = busy;
    _running(busy);
  }
}
