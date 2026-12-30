import 'package:flutter/widgets.dart';

/// Fades in and grows a little, once, when it comes on the screen: menus,
/// popups, dialogs and the toast. They go at once, so nothing waits for them.
class Appear extends StatelessWidget {
  const Appear({super.key, this.around, this.from = .96, required this.child});

  /// The place it grows out of, as what was clicked. Else its middle.
  final Offset? around;

  /// The size it begins with; 1 only fades.
  final double from;
  final Widget child;

  @override
  Widget build(BuildContext context) => TweenAnimationBuilder(
    tween: Tween(begin: 0.0, end: 1.0),
    duration: MediaQuery.disableAnimationsOf(context) ? Duration.zero : const Duration(milliseconds: 150),
    curve: Curves.easeOutCubic,
    builder: (_, t, child) => Opacity(
      opacity: t,
      child: Transform.scale(
        scale: from + (1 - from) * t,
        origin: around,
        alignment: around == null ? Alignment.center : Alignment.topLeft,
        child: child,
      ),
    ),
    child: child,
  );
}
