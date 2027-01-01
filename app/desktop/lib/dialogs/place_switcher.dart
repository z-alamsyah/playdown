// Computers and their folders, under the folder in the title bar.

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../data/caps.dart';
import '../data/models.dart';
import '../kit/kit.dart';
import '../state/window.dart';
import '../state/windows.dart';
import '../state/work.dart';
import 'folder_dialog.dart';
import 'open_place.dart';

/// Opens [PlaceSwitcher] under the folder in the title bar.
void openPlaceSwitcher(WindowCubit window) =>
    window.open(Popup('place', anchor: window.anchorOf('place'), (_) => const PlaceSwitcher()));

/// Computers and their folders. Picking one: [openPlace].
class PlaceSwitcher extends StatelessWidget {
  const PlaceSwitcher({super.key});

  @override
  Widget build(BuildContext context) {
    final window = context.window;
    final places = context.watch<PlacesCubit>().state;
    final computers = [
      for (final d in context.watch<DevicesCubit>().state)
        if (d.isComputer && places.any((p) => p.node == d.id)) d,
    ];
    return Popover(
      width: 440,
      padding: const EdgeInsets.all(10),
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Flexible(
            child: SingleChildScrollView(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  for (final (i, d) in computers.indexed) ...[
                    Padding(
                      padding: EdgeInsets.fromLTRB(4, i == 0 ? 2 : 10, 4, 6),
                      child: Row(
                        spacing: 7,
                        children: [
                          PdIcon(deviceIcon(d.kind), size: 15, color: Ink.muted),
                          Expanded(
                            child: Text(d.name, style: ui(12.5, w: FontWeight.w600)),
                          ),
                          Text(d.isThis ? 'This computer' : d.status, style: ui(11.5, color: Ink.muted)),
                        ],
                      ),
                    ),
                    for (final p in places)
                      if (p.node == d.id) PlaceCard(p),
                  ],
                  if (!context.read<Caps>().group)
                    Padding(
                      padding: const EdgeInsets.fromLTRB(4, 10, 4, 6),
                      child: Row(
                        spacing: 7,
                        children: [
                          PdIcon(deviceIcon(DeviceKind.desktop), size: 15, color: Ink.muted),
                          Expanded(
                            child: Text('Other computers', style: ui(12.5, color: Ink.muted)),
                          ),
                          const Tag.soon(),
                        ],
                      ),
                    ),
                ],
              ),
            ),
          ),
          const SizedBox(height: 6),
          Container(height: 1, color: Ink.line),
          const SizedBox(height: 10),
          Row(
            spacing: 6,
            children: [
              Expanded(
                child: Btn(
                  'Open folder',
                  icon: Ic.folderopen,
                  keys: '⌘O',
                  wide: true,
                  onTap: () => openFolderDialog(window, context.deps),
                ),
              ),
              Expanded(
                child: Btn(
                  'New window',
                  icon: Ic.windows,
                  keys: '⇧⌘N',
                  wide: true,
                  onTap: () {
                    window.closePopup();
                    context.read<WindowsCubit>().openWork();
                  },
                ),
              ),
            ],
          ),
        ],
      ),
    );
  }
}

/// A folder: name, path, what its sessions do, in which window it is.
class PlaceCard extends StatefulWidget {
  const PlaceCard(this.place, {super.key, this.computer});

  final Place place;

  /// At the end, where the cards of several computers are one list.
  final String? computer;

  @override
  State<PlaceCard> createState() => _PlaceCardState();
}

class _PlaceCardState extends State<PlaceCard> {
  bool _over = false;

  @override
  Widget build(BuildContext context) {
    final p = widget.place, window = context.window, deps = context.deps;
    final here = context.win((w) => w.place) == p;
    final sessions = context.watch<SessionsCubit>().state.at(p);
    final asks = sessions.count(SessionState.ask), works = sessions.count(SessionState.work);
    final windows = context.watch<WindowsCubit>().state;
    final other = windows.work
        .where((w) => w.id != window.id && context.select((WindowCubit c) => c.state.place, w.id) == p)
        .firstOrNull;
    final where = here ? 'This window' : (other == null ? '' : 'Window ${windows.numberOf(other.id)}');
    return MouseRegion(
      onEnter: (_) => setState(() => _over = true),
      onExit: (_) => setState(() => _over = false),
      child: Padding(
        padding: const EdgeInsets.only(bottom: 4),
        child: Stack(
          alignment: Alignment.centerRight,
          children: [
            Tap(
              onTap: () {
                window.closePopup();
                openPlace(window, p, deps);
              },
              selected: here,
              radius: 7,
              builder: (_, s) => Container(
                constraints: const BoxConstraints(minHeight: 40),
                padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 4),
                decoration: BoxDecoration(
                  color: here ? context.accent.soft : PdColors.elev,
                  border: Border.all(color: here ? context.accent.main : (s.hovered ? PdColors.outline : Ink.line)),
                  borderRadius: BorderRadius.circular(7),
                ),
                child: Row(
                  spacing: 9,
                  children: [
                    PdIcon(Ic.folder, size: 17, color: Ink.muted),
                    Expanded(
                      child: Column(
                        crossAxisAlignment: CrossAxisAlignment.start,
                        children: [
                          Text(p.name, style: ui(13, w: FontWeight.w600, line: 17)),
                          Text(
                            p.path,
                            style: mono(11.5, line: 16, color: Ink.muted),
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                          ),
                        ],
                      ),
                    ),
                    if (asks > 0) _Count(SessionState.ask, asks),
                    if (works > 0) _Count(SessionState.work, works),
                    if (widget.computer ?? (where.isEmpty ? null : where) case final text?)
                      Text(text, style: ui(11.5, color: Ink.muted)),
                    if (_over && where.isEmpty) const SizedBox(width: 126),
                  ],
                ),
              ),
            ),
            if (_over && where.isEmpty)
              Positioned(
                right: 9,
                child: Btn(
                  'Open in new window',
                  small: true,
                  onTap: () {
                    window.closePopup();
                    deps.read<WindowsCubit>().openWork(p);
                  },
                ),
              ),
          ],
        ),
      ),
    );
  }
}

class _Count extends StatelessWidget {
  const _Count(this.state, this.n);

  final SessionState state;
  final int n;

  @override
  Widget build(BuildContext context) => Semantics(
    label: '$n ${state == SessionState.ask ? 'need you' : 'working'}',
    child: ExcludeSemantics(
      child: Row(
        mainAxisSize: MainAxisSize.min,
        spacing: 4,
        children: [
          StateGlyph(state, size: 13),
          Text('$n', style: ui(12)),
        ],
      ),
    ),
  );
}
