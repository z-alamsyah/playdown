// A chat shown as the agent's own terminal. It writes the same turns as text;
// what is typed goes to the same session.

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';
import 'package:playdown_mobile/data/cubits.dart' show ChatViewCubit;
import 'package:playdown_mobile/data/sync/models.dart' as phone show ChatView;
import 'package:xterm/xterm.dart';

import '../data/models.dart';
import '../state/window.dart';
import '../state/work.dart';
import '../terminal/screen.dart';
import 'find.dart' show plainText;
import 'typing.dart';

class AgentTerminal extends StatefulWidget {
  const AgentTerminal(this.session, {super.key});

  final SessionRef session;

  @override
  State<AgentTerminal> createState() => _AgentTerminalState();
}

class _AgentTerminalState extends State<AgentTerminal> {
  final _screen = Terminal(maxLines: 10000), _focus = FocusNode(debugLabel: 'Agent terminal');
  final _finding = ValueNotifier(false);
  String _line = '';
  String? _drawn;

  static const _green = '\x1b[32m', _grey = '\x1b[90m', _blue = '\x1b[94m', _yellow = '\x1b[33m', _off = '\x1b[0m';

  @override
  void initState() {
    super.initState();
    _screen
      ..onOutput = _typed
      ..onResize = (_, _, _, _) =>
          WidgetsBinding.instance.addPostFrameCallback((_) => mounted ? setState(() {}) : null);
    _finding.addListener(_findChanged);
    chatShown(this, () => widget.session, () => _focus);
  }

  @override
  void dispose() {
    chatHidden(this);
    _finding.dispose();
    _focus.dispose();
    super.dispose();
  }

  /// The button and ⌘F of the window mean the same find.
  void _findChanged() => context.window.changeChat(widget.session, (v) => v.copyWith(find: _finding.value));

  void _typed(String keys) {
    final sessions = context.read<SessionsCubit>(), s = sessions.find(widget.session);
    if (s == null) return;
    // Esc alone stops the agent.
    if (keys == '\x1b' || keys == '\x03') return sessions.stop(s.ref);
    for (final c in keys.replaceAll(RegExp(r'\x1b\[[0-9;]*[A-Za-z~]|\x1bO.'), '').characters) {
      if (s.state == SessionState.ask) {
        if (c == 'y' || c == 'n') sessions.answer(s.ref, allow: c == 'y');
      } else if (c == '\r' || c == '\n') {
        final said = _line.trim();
        if (said.isEmpty) continue;
        _line = '';
        sessions.send(s.ref, said);
      } else if (c == '\x7f') {
        if (_line.isEmpty) continue;
        _line = _line.substring(0, _line.length - 1);
        _screen.write('\b \b');
      } else if (c.codeUnitAt(0) >= 32) {
        _line += c;
        _screen.write(c);
      }
    }
  }

  /// Broken between words, two spaces in.
  String _wrap(String text) {
    final most = _screen.viewWidth - 4, out = <String>[];
    for (final line in text.split('\n')) {
      var row = '';
      for (final w in line.split(' ')) {
        if (row.isNotEmpty && row.length + 1 + w.length > most) {
          out.add(row);
          row = w;
        } else {
          row = row.isEmpty ? w : '$row $w';
        }
      }
      out.add(row);
    }
    return out.join('\n  ');
  }

  void _write(Session s, phone.ChatView chat) {
    final out = StringBuffer('$_green${s.place.name}$_off ${_grey}main$_off \$ claude --resume\n');
    for (final t in chat.turns) {
      if (t.userText case final u? when u.isNotEmpty) out.write('\n$_blue>$_off ${_wrap(u)}\n\n');
      for (final r in t.json['rows'] as List? ?? const []) {
        if (r is! Map) continue;
        switch (r['t']) {
          case 'text' || 'note':
            out.write('  ${_wrap(plainText('${r['x'] ?? ''}'))}\n');
          case 'tool':
            final trail = '${r['bg'] ?? ''}';
            out.write('$_green●$_off ${r['v'] ?? r['n']} ${r['d']}${trail.isEmpty ? '' : '  $_grey$trail$_off'}\n');
        }
      }
    }
    out.write(switch (s.state) {
      SessionState.ask => '\n$_yellow◆$_off ${s.ask?.what ?? ''} ${s.ask?.detail ?? ''}  $_grey(y / n)$_off ',
      SessionState.work => '\n$_blue✳$_off Working… $_grey(esc to stop)$_off\n\n$_blue>$_off $_line',
      _ => '\n$_blue>$_off $_line',
    });
    final text = out.toString();
    if (text == _drawn) return;
    _drawn = text;
    _screen.write('\x1b[2J\x1b[3J\x1b[H${text.replaceAll('\n', '\r\n')}');
  }

  @override
  Widget build(BuildContext context) {
    final s = context.select((SessionsCubit c) => c.find(widget.session));
    final chat = context.watch<ChatViewCubit>(widget.session.chat).state;
    final find = context.win((w) => w.chatView(widget.session).find);
    // After this frame: the screen tells its listeners at once.
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted) return;
      if (s != null) _write(s, chat);
      _finding.value = find;
    });
    return TermScreen(terminal: _screen, focusNode: _focus, finding: _finding);
  }
}
