// The notes on a file, and the button that sends them to an agent.

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../data/models.dart';
import '../kit/kit.dart';
import '../state/panes.dart';
import '../state/window.dart';
import '../state/work.dart';
import 'desk.dart';
import 'text_marks.dart';
import 'tree_actions.dart' show copyText;

class NotesPanel extends StatelessWidget {
  const NotesPanel({
    super.key,
    required this.path,
    required this.typing,
    required this.onType,
    required this.onPick,
    required this.hint,
  });

  final String path;

  /// The note whose words are being typed.
  final Note? typing;
  final ValueChanged<Note?> onType;
  final ValueChanged<Note> onPick;

  /// What to do when there are none.
  final String hint;

  @override
  Widget build(BuildContext context) {
    final place = context.win((w) => w.place), desk = FilesDesk.of(context);
    if (place == null) return const SizedBox.shrink();
    return ListenableBuilder(
      listenable: desk,
      builder: (context, _) {
        final all = desk.notes(place, path), ready = all.where((n) => n.text.isNotEmpty).isNotEmpty;
        return Container(
          width: 244,
          decoration: BoxDecoration(
            color: PdColors.low,
            border: Border(left: BorderSide(color: Ink.line)),
          ),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              Padding(
                padding: const EdgeInsets.fromLTRB(12, 10, 12, 6),
                child: Text('NOTES', style: Tx.caps),
              ),
              Expanded(
                child: all.isEmpty
                    ? Padding(
                        padding: const EdgeInsets.fromLTRB(12, 6, 12, 0),
                        child: Text(hint, style: Tx.rowMuted),
                      )
                    : ListView(
                        children: [
                          for (final (i, n) in all.indexed)
                            _NoteRow(
                              key: ObjectKey(n),
                              note: n,
                              number: i + 1,
                              typing: n == typing,
                              onType: () => onType(n),
                              onPick: () => onPick(n),
                              onDone: (text) {
                                desk.changeNote(n, text);
                                onType(null);
                              },
                            ),
                        ],
                      ),
              ),
              if (all.isNotEmpty)
                Padding(
                  padding: const EdgeInsets.all(12),
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.stretch,
                    spacing: 6,
                    children: [
                      _SendButton(place: place, path: path, on: ready),
                      Btn(
                        'Copy as prompt',
                        small: true,
                        wide: true,
                        onTap: ready ? () => copyText(context.window, desk.prompt(place, path)) : null,
                      ),
                      Btn(
                        'Clear notes',
                        small: true,
                        wide: true,
                        kind: BtnKind.flat,
                        onTap: () {
                          onType(null);
                          desk.clearNotes(place, path);
                        },
                      ),
                    ],
                  ),
                ),
            ],
          ),
        );
      },
    );
  }
}

/// Sends to the session that is open; a right click picks another one.
class _SendButton extends StatelessWidget {
  const _SendButton({required this.place, required this.path, required this.on});

  final Place place;
  final String path;
  final bool on;

  Future<void> _send(BuildContext context, SessionRef? to) async {
    final sessions = context.read<SessionsCubit>(), window = context.window, desk = FilesDesk.of(context);
    final text = desk.prompt(place, path);
    if (to == null) {
      final ref = await window.orSay(sessions.start(place: place, prompt: text));
      if (ref == null) return;
      window.openTab(ChatTab(ref));
    } else if (!sessions.send(to, text)) {
      return window.toast('${sessions.find(to)?.name} waits for your answer first.', bad: true);
    }
    window
      ..toast('Notes sent')
      ..changeFile(path, (v) => v.copyWith(annotate: false));
    desk.clearNotes(place, path);
  }

  @override
  Widget build(BuildContext context) {
    final here = [
      for (final s in context.watch<SessionsCubit>().state)
        if (s.place == place && s.kind == SessionKind.chat) s,
    ];
    final open = context.win((w) => w.session);
    final to = here.where((s) => s.ref == open).firstOrNull ?? here.firstOrNull;
    return Builder(
      builder: (context) => Row(
        spacing: 1,
        children: [
          Expanded(
            child: Btn(
              to == null ? 'Send to a new agent' : 'Send to ${to.name}',
              kind: BtnKind.primary,
              icon: Ic.send,
              wide: true,
              onTap: on ? () => _send(context, to?.ref) : null,
            ),
          ),
          if (here.length > 1)
            IconBtn(
              Ic.down,
              'Send to another agent',
              onTap: !on
                  ? null
                  : () => showMenuUnder(context, end: true, [
                      for (final s in here)
                        MenuItem(s.name, leading: StateGlyph(s.state), onTap: () => _send(context, s.ref)),
                      const MenuLine(),
                      MenuItem('New agent', icon: Ic.plus, onTap: () => _send(context, null)),
                    ]),
            ),
        ],
      ),
    );
  }
}

class _NoteRow extends StatefulWidget {
  const _NoteRow({
    super.key,
    required this.note,
    required this.number,
    required this.typing,
    required this.onType,
    required this.onPick,
    required this.onDone,
  });

  final Note note;
  final int number;
  final bool typing;
  final VoidCallback onType, onPick;
  final ValueChanged<String> onDone;

  @override
  State<_NoteRow> createState() => _NoteRowState();
}

class _NoteRowState extends State<_NoteRow> {
  late final _text = TextEditingController(text: widget.note.text);
  final _focus = FocusNode();
  bool _over = false;

  @override
  void initState() {
    super.initState();
    // Leaving the field keeps the words.
    _focus.addListener(() {
      if (!_focus.hasFocus && widget.typing) widget.onDone(_text.text);
    });
  }

  @override
  void dispose() {
    _text.dispose();
    _focus.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => MouseRegion(
    onEnter: (_) => setState(() => _over = true),
    onExit: (_) => setState(() => _over = false),
    child: Container(
      padding: const EdgeInsets.fromLTRB(12, 9, 12, 10),
      decoration: BoxDecoration(
        border: Border(bottom: BorderSide(color: Ink.line)),
      ),
      child: Row(
        crossAxisAlignment: CrossAxisAlignment.start,
        spacing: 8,
        children: [
          NoteBadge(widget.number),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              spacing: 3,
              children: [
                Row(
                  children: [
                    Expanded(
                      child: Tap(
                        onTap: widget.onPick,
                        tip: 'Line ${widget.note.line}',
                        radius: 3,
                        builder: (context, s) =>
                            Text(widget.note.quote, style: Tx.tiny, maxLines: 1, overflow: TextOverflow.ellipsis),
                      ),
                    ),
                    if (_over || widget.typing)
                      IconBtn(Ic.close, 'Delete note', size: 12, width: 18, height: 16, onTap: () => widget.onDone('')),
                  ],
                ),
                if (widget.typing)
                  CallbackShortcuts(
                    bindings: {const SingleActivator(LogicalKeyboardKey.enter): () => widget.onDone(_text.text)},
                    child: Padding(
                      padding: const EdgeInsets.only(top: 2),
                      child: Field(
                        controller: _text,
                        focusNode: _focus,
                        name: 'Note',
                        autofocus: true,
                        onEscape: () => widget.onDone(widget.note.text),
                      ),
                    ),
                  )
                else
                  Tap(
                    onTap: widget.onType,
                    radius: 3,
                    label: 'Edit note: ${widget.note.text}',
                    cursor: SystemMouseCursors.text,
                    builder: (context, s) => ExcludeSemantics(child: Text(widget.note.text, style: Tx.row)),
                  ),
              ],
            ),
          ),
        ],
      ),
    ),
  );
}
