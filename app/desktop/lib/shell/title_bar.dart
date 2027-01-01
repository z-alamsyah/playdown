// Our own title bar, 40 high: the native traffic lights lie over its left end.

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../commands/commands.dart';
import '../data/models.dart';
import '../dialogs/dialogs.dart';
import '../kit/kit.dart';
import '../settings/general.dart' show GeneralSettings, windowColours;
import '../state/settings.dart';
import '../state/window.dart';
import '../state/windows.dart';
import '../state/work.dart';

class TitleBar extends StatelessWidget {
  const TitleBar({super.key});

  /// Where the lights end, and the space after them.
  static const lights = 81.0;

  @override
  Widget build(BuildContext context) {
    final view = context.win((w) => w.view);
    final asks = context.select((SessionsCubit c) => c.state.count(SessionState.ask));
    final colour = context.select((SettingsCubit s) => s.get(GeneralSettings.colourOf(context.windowId)));
    return WindowDragArea(
      child: Container(
        height: Sz.titleBar,
        decoration: BoxDecoration(
          color: PdColors.elev,
          border: Border(bottom: BorderSide(color: Ink.barLine)),
        ),
        child: LayoutBuilder(
          builder: (context, box) {
            final search = (box.maxWidth * .2).clamp(150.0, 290.0);
            return Stack(
              alignment: Alignment.center,
              children: [
                // The window's own colour, once one is picked.
                if (colour != 0)
                  Positioned(left: 0, right: 0, top: 0, height: 2, child: ColoredBox(color: windowColours[colour].$2)),
                Positioned(
                  left: lights - 6,
                  top: 6,
                  width: (box.maxWidth / 2 - 122 - lights).clamp(60.0, 480.0),
                  height: 27,
                  child: const Align(
                    alignment: Alignment.centerLeft,
                    child: Anchor('place', child: _PlaceButton()),
                  ),
                ),
                Positioned(
                  top: 6,
                  child: Seg(
                    name: 'View',
                    index: view.index,
                    onPick: (i) => context.window.show(MainView.values[i]),
                    items: [
                      const SegItem('Work'),
                      SegItem('Sessions', after: asks == 0 ? null : _Count(asks)),
                      const SegItem('Devices'),
                    ],
                  ),
                ),
                Positioned(
                  right: 10,
                  top: 6,
                  width: search,
                  child: Anchor('search', child: _SearchButton(wide: search > 230)),
                ),
              ],
            );
          },
        ),
      ),
    );
  }
}

class _Count extends StatelessWidget {
  const _Count(this.n);

  final int n;

  @override
  Widget build(BuildContext context) => Semantics(
    label: '$n need you',
    excludeSemantics: true,
    child: Row(
      mainAxisSize: MainAxisSize.min,
      spacing: 3,
      children: [
        const StateGlyph(SessionState.ask, size: 10),
        Text(
          '$n',
          style: ui(12.5, w: FontWeight.w600, line: 16, color: Ink.warn),
        ),
      ],
    ),
  );
}

class _PlaceButton extends StatelessWidget {
  const _PlaceButton();

  @override
  Widget build(BuildContext context) {
    final place = context.win((w) => w.place);
    final node = context.select((DevicesCubit d) => d.nameOf(place?.node ?? d.state.first.id));
    final kind =
        context.select((DevicesCubit d) => d.find(place?.node ?? d.state.first.id)?.kind) ?? DeviceKind.desktop;
    final bold = ui(13, w: FontWeight.w600);
    return Tap(
      onTap: () => openPlaceSwitcher(context.window),
      label: 'Folder: ${place?.name ?? 'none'} on $node',
      tip: 'Open folder',
      keys: '⌘O',
      builder: (context, s) => ExcludeSemantics(
        child: Container(
          height: 26,
          padding: const EdgeInsets.symmetric(horizontal: 6),
          decoration: s.hovered ? BoxDecoration(color: Ink.hover, borderRadius: BorderRadius.circular(6)) : null,
          child: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              PdIcon(deviceIcon(kind), size: 15, color: Ink.muted),
              const SizedBox(width: 6),
              Flexible(
                child: Text(node, style: bold, maxLines: 1, overflow: TextOverflow.ellipsis),
              ),
              Padding(
                padding: const EdgeInsets.symmetric(horizontal: 7),
                child: Text('/', style: ui(13, color: Ink.muted)),
              ),
              PdIcon(Ic.folder, size: 15, color: Ink.muted),
              const SizedBox(width: 6),
              Flexible(
                child: Text(
                  place?.name ?? 'No folder',
                  style: place == null ? bold.copyWith(color: Ink.muted) : bold,
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                ),
              ),
              const SizedBox(width: 5),
              PdIcon(Ic.unfold, size: 14, color: Ink.muted),
            ],
          ),
        ),
      ),
    );
  }
}

class _SearchButton extends StatelessWidget {
  const _SearchButton({required this.wide});

  final bool wide;

  @override
  Widget build(BuildContext context) => Tap(
    onTap: () => openPalette(context.window),
    label: searchHint(context),
    builder: (context, s) => ExcludeSemantics(
      child: Container(
        height: 27,
        padding: const EdgeInsets.only(left: 8, right: 6),
        decoration: BoxDecoration(
          color: Ink.pit,
          border: Border.all(color: s.hovered ? PdColors.border : Ink.line),
          borderRadius: BorderRadius.circular(6),
        ),
        child: Row(
          children: [
            PdIcon(Ic.search, size: 14, color: Ink.muted),
            const SizedBox(width: 7),
            Expanded(
              child: Text(
                wide ? searchHint(context) : 'Search',
                style: Tx.rowMuted,
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
              ),
            ),
            const Kbd('⌘K'),
          ],
        ),
      ),
    ),
  );
}

/// Drags the window by its empty places; a double click zooms it, as on any
/// Mac window.
class WindowDragArea extends StatefulWidget {
  const WindowDragArea({super.key, required this.child});

  final Widget child;

  @override
  State<WindowDragArea> createState() => _WindowDragAreaState();
}

class _WindowDragAreaState extends State<WindowDragArea> {
  DateTime? _last;

  // Not onDoubleTap: it holds back each click on the buttons in here for 0.3 s,
  // to see whether a second one comes.
  void _tap() {
    final now = DateTime.now(), last = _last;
    _last = now;
    if (last == null || now.difference(last).inMilliseconds >= 300) return;
    _last = null;
    context.read<NativeWindows>().zoom(context.windowId);
  }

  @override
  Widget build(BuildContext context) => GestureDetector(
    behavior: HitTestBehavior.translucent,
    onPanStart: (_) => context.read<NativeWindows>().drag(context.windowId),
    onTap: _tap,
    child: widget.child,
  );
}
