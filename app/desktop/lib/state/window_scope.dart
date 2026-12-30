// How a widget finds its window: context.window, context.win(…), and where a
// control is, for the popovers that point at it.

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import 'window.dart';

/// Says in which window a widget is.
class WindowScope extends InheritedWidget {
  const WindowScope({super.key, required this.id, required super.child});

  final String id;

  @override
  bool updateShouldNotify(WindowScope old) => old.id != id;
}

/// Names the control around [child] for [WindowCubit.anchorOf]: 'place',
/// 'search', 'agent:3' (the + Agent of pane 3), …
class Anchor extends StatefulWidget {
  const Anchor(this.name, {super.key, required this.child});

  final String name;
  final Widget child;

  @override
  State<Anchor> createState() => _AnchorState();
}

class _AnchorState extends State<Anchor> {
  late final WindowCubit _window = context.window;

  @override
  void initState() {
    super.initState();
    _window.anchors[widget.name] = context;
  }

  @override
  void didUpdateWidget(Anchor old) {
    super.didUpdateWidget(old);
    if (old.name == widget.name) return;
    if (_window.anchors[old.name] == context) _window.anchors.remove(old.name);
    _window.anchors[widget.name] = context;
  }

  @override
  void dispose() {
    if (_window.anchors[widget.name] == context) _window.anchors.remove(widget.name);
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => widget.child;
}

extension WindowOf on BuildContext {
  String get windowId => getInheritedWidgetOfExactType<WindowScope>()!.id;

  /// This window, for callbacks.
  WindowCubit get window => read<WindowCubit>(windowId);

  /// A part of what this window shows; builds again when it changes.
  R win<R>(R Function(WindowState w) of) => select((WindowCubit c) => of(c.state), windowId);

  /// Where this widget is in its window, for the anchor of a [Popup].
  Rect get anchor {
    final box = findRenderObject()! as RenderBox;
    final overlay = findAncestorStateOfType<WindowCanvasState>()?.context.findRenderObject();
    return MatrixUtils.transformRect(box.getTransformTo(overlay), Offset.zero & box.size);
  }
}

/// The area popups are placed in: the whole window. Put there by the shell.
class WindowCanvas extends StatefulWidget {
  const WindowCanvas({super.key, required this.child});

  final Widget child;

  @override
  State<WindowCanvas> createState() => WindowCanvasState();
}

class WindowCanvasState extends State<WindowCanvas> {
  @override
  Widget build(BuildContext context) => widget.child;
}
