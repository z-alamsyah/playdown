// What every control of the kit is built on: click, hover, keyboard focus with
// Enter and Space, a tooltip, and a name for screen readers.

import 'dart:async';

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../theme/theme.dart';

typedef TapBuilder = Widget Function(BuildContext context, TapState state);

class TapState {
  const TapState({this.hovered = false, this.focused = false, this.enabled = true});

  /// [focused] is true only when the keyboard brought the focus here.
  final bool hovered, focused, enabled;
}

class Tap extends StatefulWidget {
  const Tap({
    super.key,
    required this.builder,
    required this.onTap,
    this.label,
    this.tip,
    this.keys,
    this.selected,
    this.onSecondary,
    this.onDouble,
    this.onMiddle,
    this.autofocus = false,
    this.focusable = true,
    this.radius = 6,
    this.cursor = SystemMouseCursors.basic,
  });

  final TapBuilder builder;

  /// Null: off.
  final VoidCallback? onTap;

  /// For screen readers; needed when there are no words in it.
  final String? label;

  /// The words that appear on hover, and the shortcut after them.
  final String? tip, keys;
  final bool? selected;

  /// A right click, with its place on the screen.
  final void Function(Offset at)? onSecondary;
  final VoidCallback? onDouble, onMiddle;
  final bool autofocus, focusable;

  /// Of the focus ring.
  final double radius;
  final MouseCursor cursor;

  @override
  State<Tap> createState() => _TapState();
}

class _TapState extends State<Tap> {
  bool _hover = false, _focus = false;
  DateTime? _last;

  void _tap() {
    // A double click still does the single one first, without the wait a
    // GestureDetector with both would add.
    final now = DateTime.now(), last = _last;
    _last = now;
    if (widget.onDouble != null && last != null && now.difference(last).inMilliseconds < 300) {
      _last = null;
      return widget.onDouble!();
    }
    widget.onTap?.call();
  }

  @override
  Widget build(BuildContext context) {
    final on = widget.onTap != null;
    Widget it = widget.builder(context, TapState(hovered: _hover && on, focused: _focus, enabled: on));
    if (_focus) {
      it = DecoratedBox(
        position: DecorationPosition.foreground,
        decoration: BoxDecoration(
          borderRadius: BorderRadius.circular(widget.radius),
          border: Border.all(color: context.accent.main, width: 1.5),
        ),
        child: it,
      );
    }
    it = FocusableActionDetector(
      enabled: on && widget.focusable,
      autofocus: widget.autofocus,
      mouseCursor: widget.cursor,
      onShowFocusHighlight: (v) => setState(() => _focus = v),
      shortcuts: const {
        SingleActivator(LogicalKeyboardKey.enter): ActivateIntent(),
        SingleActivator(LogicalKeyboardKey.space): ActivateIntent(),
      },
      actions: {ActivateIntent: CallbackAction<ActivateIntent>(onInvoke: (_) => widget.onTap?.call())},
      child: MouseRegion(
        onEnter: (_) => setState(() => _hover = true),
        onExit: (_) => setState(() => _hover = false),
        child: Listener(
          onPointerDown: widget.onMiddle == null
              ? null
              : (e) {
                  if (e.buttons & 4 != 0) widget.onMiddle!();
                },
          child: GestureDetector(
            behavior: HitTestBehavior.opaque,
            onTap: on ? _tap : null,
            onSecondaryTapDown: widget.onSecondary == null ? null : (d) => widget.onSecondary!(d.globalPosition),
            child: it,
          ),
        ),
      ),
    );
    it = MergeSemantics(
      child: Semantics(button: true, enabled: on, selected: widget.selected, label: widget.label, child: it),
    );
    return widget.tip == null ? it : Tip(widget.tip!, keys: widget.keys, child: it);
  }
}

/// The small dark words under a control after resting on it a moment.
class Tip extends StatefulWidget {
  const Tip(this.text, {super.key, this.keys, required this.child});

  final String text;

  /// '⌘B'
  final String? keys;
  final Widget child;

  @override
  State<Tip> createState() => _TipState();
}

class _TipState extends State<Tip> {
  final _over = OverlayPortalController();
  final _link = LayerLink();
  Timer? _wait;
  bool _up = false, _toLeft = false;

  void _enter() {
    _wait?.cancel();
    _wait = Timer(const Duration(milliseconds: 600), () {
      if (!mounted) return;
      final box = context.findRenderObject()! as RenderBox, all = MediaQuery.sizeOf(context);
      final at = box.localToGlobal(Offset.zero);
      setState(() {
        _up = at.dy + box.size.height > all.height - 60;
        _toLeft = at.dx > all.width - 180;
      });
      _over.show();
    });
  }

  void _leave() {
    _wait?.cancel();
    if (_over.isShowing) _over.hide();
  }

  @override
  void dispose() {
    _wait?.cancel();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => MouseRegion(
    opaque: false,
    onEnter: (_) => _enter(),
    onExit: (_) => _leave(),
    child: Listener(
      onPointerDown: (_) => _leave(),
      child: CompositedTransformTarget(
        link: _link,
        child: OverlayPortal(
          controller: _over,
          overlayChildBuilder: (_) => IgnorePointer(
            child: UnconstrainedBox(
              alignment: Alignment.topLeft,
              child: CompositedTransformFollower(
                link: _link,
                targetAnchor: Alignment(_toLeft ? 1 : -1, _up ? -1 : 1),
                followerAnchor: Alignment(_toLeft ? 1 : -1, _up ? 1 : -1),
                offset: Offset(0, _up ? -6 : 6),
                child: TipBox(widget.text, keys: widget.keys),
              ),
            ),
          ),
          child: widget.child,
        ),
      ),
    ),
  );
}

class TipBox extends StatelessWidget {
  const TipBox(this.text, {super.key, this.keys});

  final String text;
  final String? keys;

  @override
  Widget build(BuildContext context) => Container(
    padding: const EdgeInsets.symmetric(horizontal: 9, vertical: 5),
    decoration: BoxDecoration(
      color: PdColors.highest,
      border: Border.all(color: PdColors.outline),
      borderRadius: BorderRadius.circular(6),
    ),
    child: Text.rich(
      TextSpan(
        text: text,
        children: [
          if (keys != null && keys!.isNotEmpty)
            TextSpan(
              text: '  $keys',
              style: TextStyle(color: Ink.muted),
            ),
        ],
      ),
      style: ui(12, line: 16),
    ),
  );
}
