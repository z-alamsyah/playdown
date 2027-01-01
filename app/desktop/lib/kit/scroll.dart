// How everything in the app scrolls.

import 'package:flutter/widgets.dart';
import 'package:material_ui/material_ui.dart' show MaterialScrollBehavior;

import 'scroll_select.dart';

/// Flutter lets a list that was flung run on under a mouse click: what one
/// wants to hold and select has gone by then. On a Mac a click stops it.
class DeskScroll extends MaterialScrollBehavior {
  const DeskScroll();

  @override
  Widget buildOverscrollIndicator(BuildContext context, Widget child, ScrollableDetails details) =>
      super.buildOverscrollIndicator(
        context,
        Listener(
          onPointerDown: (_) {
            for (final p in details.controller?.positions ?? const <ScrollPosition>[]) {
              if (p.isScrollingNotifier.value) p.pointerScroll(0);
            }
          },
          child: selectsZoomed(context, child, details),
        ),
        details,
      );
}
