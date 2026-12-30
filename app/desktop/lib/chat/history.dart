// History over a chat: past sessions of this folder, to go on with.

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../data/models.dart';
import '../kit/kit.dart';
import '../state/terminals.dart';
import '../state/window.dart';
import '../state/work.dart';

/// Under the History button of [session]; again: closes it.
void openHistory(WindowCubit window, SessionRef session, Place place) =>
    window.open(Popup('history', anchor: window.anchorOf(historyAnchor(session)), (_) => HistoryPopover(place: place)));

String historyAnchor(SessionRef s) => 'history:${s.node}:${s.id}';

class HistoryPopover extends StatefulWidget {
  const HistoryPopover({super.key, required this.place});

  final Place place;

  @override
  State<HistoryPopover> createState() => _HistoryPopoverState();
}

enum _How { resume, fork, terminal }

class _HistoryPopoverState extends State<HistoryPopover> {
  final _focus = FocusNode();
  String _query = '';
  int _at = 0;

  @override
  void initState() {
    super.initState();
    // The layer of the popups takes the keyboard first, so autofocus is too late.
    WidgetsBinding.instance.addPostFrameCallback((_) => mounted ? _focus.requestFocus() : null);
  }

  @override
  void dispose() {
    _focus.dispose();
    super.dispose();
  }

  List<HistoryEntry> _shown(List<HistoryEntry> all) => [
    for (final h in all)
      if (h.place == widget.place && h.name.toLowerCase().contains(_query.trim().toLowerCase())) h,
  ];

  void _open(HistoryEntry e, _How how) {
    final sessions = context.read<SessionsCubit>(), history = context.read<HistoryCubit>(), window = context.window;
    final SessionRef ref;
    switch (how) {
      case _How.resume:
        ref = sessions.resume(e);
      case _How.fork:
        ref = sessions.resume(HistoryEntry(e.id, '${e.name} (fork)', e.day, e.place, e.messages));
      case _How.terminal:
        final term = context.read<TerminalsCubit>().open(e.place, name: 'claude');
        ref = sessions.start(place: e.place, name: e.name, kind: SessionKind.terminal, terminal: term);
    }
    // It runs again, so it is no longer past; a fork leaves it there.
    if (how != _How.fork) history.remove(e.id);
    window
      ..closePopup('history')
      ..openSession(ref);
  }

  @override
  Widget build(BuildContext context) {
    final all = context.watch<HistoryCubit>().state, shown = _shown(all);
    final device = context.select((DevicesCubit d) => d.nameOf(widget.place.node));
    final at = shown.isEmpty ? -1 : _at.clamp(0, shown.length - 1);
    void go(_How how) => at < 0 ? null : _open(shown[at], how);
    void move(int by) => shown.isEmpty ? null : setState(() => _at = (at + by) % shown.length);
    return CallbackShortcuts(
      bindings: {
        const SingleActivator(LogicalKeyboardKey.arrowDown): () => move(1),
        const SingleActivator(LogicalKeyboardKey.arrowUp): () => move(-1),
        const SingleActivator(LogicalKeyboardKey.enter): () => go(_How.resume),
        const SingleActivator(LogicalKeyboardKey.enter, meta: true): () => go(_How.terminal),
      },
      child: Popover(
        width: 380,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            Field(
              icon: Ic.search,
              hint: 'Search past sessions in ${widget.place.name}',
              name: 'Search past sessions',
              focusNode: _focus,
              onChanged: (v) => setState(() {
                _query = v;
                _at = 0;
              }),
              onEscape: () => context.window.closePopup('history'),
            ),
            const SizedBox(height: 10),
            if (shown.isEmpty)
              Padding(
                padding: const EdgeInsets.symmetric(vertical: 12),
                child: Text(
                  all.any((h) => h.place == widget.place) ? 'No sessions match' : 'No past sessions in this folder',
                  style: Tx.rowMuted,
                ),
              )
            else
              Flexible(
                child: ConstrainedBox(
                  constraints: const BoxConstraints(maxHeight: 340),
                  child: SingleChildScrollView(
                    child: Column(
                      spacing: 4,
                      children: [
                        for (final (i, h) in shown.indexed)
                          KeepInView(
                            when: i == at,
                            child: _Card(
                              h,
                              where: '${h.place.name} · $device',
                              selected: i == at,
                              onTap: () => setState(() => _at = i),
                              onOpen: (how) => _open(h, how),
                            ),
                          ),
                      ],
                    ),
                  ),
                ),
              ),
            const SizedBox(height: 10),
            Row(
              mainAxisAlignment: MainAxisAlignment.spaceBetween,
              children: [
                Text('↩ open in chat', style: Tx.small),
                Text('⌘↩ open in terminal', style: Tx.small),
              ],
            ),
          ],
        ),
      ),
    );
  }
}

class _Card extends StatelessWidget {
  const _Card(this.entry, {required this.where, required this.selected, required this.onTap, required this.onOpen});

  final HistoryEntry entry;
  final String where;
  final bool selected;
  final VoidCallback onTap;
  final void Function(_How how) onOpen;

  @override
  Widget build(BuildContext context) => Container(
    decoration: BoxDecoration(color: selected ? PdColors.sc : PdColors.highest, borderRadius: BorderRadius.circular(6)),
    child: Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Tap(
          onTap: onTap,
          onDouble: () => onOpen(_How.resume),
          selected: selected,
          builder: (context, s) => Container(
            padding: const EdgeInsets.fromLTRB(10, 7, 10, 8),
            foregroundDecoration: s.hovered && !selected
                ? BoxDecoration(color: Ink.hover, borderRadius: BorderRadius.circular(6))
                : null,
            child: Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                const Padding(padding: EdgeInsets.only(top: 3), child: StateGlyph(SessionState.idle)),
                const SizedBox(width: 9),
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Text(entry.name, style: Tx.strong, maxLines: 1, overflow: TextOverflow.ellipsis),
                      PlaceLine('$where · ${entry.messages} messages'),
                    ],
                  ),
                ),
                const SizedBox(width: 8),
                Text(entry.day, style: ui(12, color: Ink.muted)),
              ],
            ),
          ),
        ),
        if (selected)
          Padding(
            padding: const EdgeInsets.fromLTRB(31, 0, 10, 10),
            child: Wrap(
              spacing: 6,
              runSpacing: 6,
              children: [
                Btn('Resume', small: true, kind: BtnKind.primary, onTap: () => onOpen(_How.resume)),
                Btn('Fork', small: true, onTap: () => onOpen(_How.fork)),
                Btn('Open as terminal', small: true, onTap: () => onOpen(_How.terminal)),
              ],
            ),
          ),
      ],
    ),
  );
}
