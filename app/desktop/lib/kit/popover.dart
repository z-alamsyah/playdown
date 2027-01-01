// What floats over a window: a popover with an arrow, a dialog, a toast.
//
// Both frames are made to be the content of a Popup (state/window.dart):
//
//   context.window.open(Popup('newAgent', anchor: context.anchor,
//       (_) => const NewAgentPopover()));
//
// and NewAgentPopover builds a [Popover] with its form in it.

import 'dart:async';
import 'dart:math';

import 'package:flutter/widgets.dart';

import '../state/window.dart';
import '../theme/theme.dart';
import 'appear.dart';
import 'controls.dart';
import 'fields.dart';
import 'icon.dart';
import 'menu.dart';

/// A box that points at what opened it.
class Popover extends StatelessWidget {
  const Popover({
    super.key,
    required this.child,
    this.width = 360,
    this.title,
    this.padding = const EdgeInsets.all(14),
    this.anchor,
  });

  final Widget child;
  final double width;
  final String? title;
  final EdgeInsets padding;

  /// Else the one of the open popup.
  final Rect? anchor;

  @override
  Widget build(BuildContext context) {
    final at = anchor ?? context.win((w) => w.popup?.anchor) ?? Rect.zero;
    return Appear(
      around: at.center,
      child: CustomMultiChildLayout(
        delegate: _PopoverPlace(at),
        children: [
          LayoutId(
            id: 0,
            child: Semantics(
              container: true,
              label: title,
              child: Container(
                width: width,
                padding: padding,
                decoration: BoxDecoration(
                  color: PdColors.high,
                  border: Border.all(color: PdColors.outline),
                  borderRadius: BorderRadius.circular(10),
                  boxShadow: popShadows,
                ),
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    if (title != null) ...[Text(title!, style: Tx.title), const SizedBox(height: 10)],
                    Flexible(child: child),
                  ],
                ),
              ),
            ),
          ),
          LayoutId(
            id: 1,
            child: CustomPaint(size: const Size(17, 9), painter: _Arrow(Ink.theme)),
          ),
        ],
      ),
    );
  }
}

class _PopoverPlace extends MultiChildLayoutDelegate {
  _PopoverPlace(this.at);

  final Rect at;

  @override
  void performLayout(Size all) {
    const gap = 9.0;
    final below = all.height - at.bottom - gap - 8, above = at.top - gap - 8;
    final box = layoutChild(0, BoxConstraints.loose(Size(all.width - 16, max(below, above))));
    layoutChild(1, const BoxConstraints());
    final down = box.height <= below || below >= above;
    // The arrow 30 from the left edge of the box, on the middle of the anchor.
    final x = (at.center.dx - 36).clamp(8.0, max(8.0, all.width - box.width - 8)).toDouble();
    final y = down ? at.bottom + gap : at.top - gap - box.height;
    positionChild(0, Offset(x, y));
    final ax = (at.center.dx - 8.5).clamp(x + 10, max(x + 10, x + box.width - 27)).toDouble();
    // Under the window when it opens upwards: no arrow on that side.
    positionChild(1, down ? Offset(ax, y - 8) : const Offset(-100, -100));
  }

  @override
  bool shouldRelayout(_PopoverPlace old) => old.at != at;
}

class _Arrow extends CustomPainter {
  const _Arrow(this.theme);

  final Object theme;

  @override
  void paint(Canvas canvas, Size size) {
    final up = Path()
      ..moveTo(0, 9)
      ..lineTo(8.5, .7)
      ..lineTo(17, 9);
    canvas
      ..drawPath(up, Paint()..color = PdColors.high)
      ..drawPath(
        Path()
          ..moveTo(.5, 8.5)
          ..lineTo(8.5, .7)
          ..lineTo(16.5, 8.5),
        Paint()
          ..color = PdColors.outline
          ..style = PaintingStyle.stroke,
      );
  }

  @override
  bool shouldRepaint(_Arrow old) => old.theme != theme;
}

/// A question or a form in the middle of the window.
class DialogFrame extends StatelessWidget {
  const DialogFrame({super.key, required this.title, this.child, this.actions = const [], this.width = 448});

  final String title;
  final Widget? child;

  /// Small buttons, the one to do last.
  final List<Widget> actions;
  final double width;

  @override
  Widget build(BuildContext context) => Center(
    child: Appear(
      child: Semantics(
        scopesRoute: true,
        explicitChildNodes: true,
        namesRoute: true,
        label: title,
        child: Container(
          width: width,
          margin: const EdgeInsets.all(16),
          padding: const EdgeInsets.all(16),
          decoration: BoxDecoration(
            color: PdColors.high,
            border: Border.all(color: PdColors.border),
            borderRadius: BorderRadius.circular(10),
            boxShadow: popShadows,
          ),
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.stretch,
            spacing: 10,
            children: [
              Text(title, style: Tx.title),
              if (child != null)
                Flexible(
                  child: DefaultTextStyle(
                    style: ui(12.5, color: PdColors.softText),
                    child: child!,
                  ),
                ),
              if (actions.isNotEmpty)
                // From the right, on a second line when they are too wide.
                Wrap(alignment: WrapAlignment.end, spacing: 6, runSpacing: 6, children: actions),
            ],
          ),
        ),
      ),
    ),
  );
}

/// Asks before something is done; true for [yes].
///
/// In the middle of the window, or beside what is [at].
///
///   if (await askFirst(context.window, title: 'End “Fix paging”?', …)) …
Future<bool> askFirst(
  WindowCubit window, {
  required String title,
  String? text,
  Widget? child,
  required String yes,
  bool danger = false,
  String no = 'Cancel',
  Rect? at,
}) async {
  final picked = await askChoice(
    window,
    title: title,
    text: text,
    child: child,
    choices: [no, yes],
    danger: danger ? yes : null,
    at: at,
  );
  return picked == yes;
}

/// The same with more answers, in the order of the buttons; the last one is
/// the blue one unless it is [danger]. Null when it was closed.
Future<String?> askChoice(
  WindowCubit window, {
  required String title,
  String? text,
  Widget? child,
  required List<String> choices,
  String? danger,
  Rect? at,
}) {
  final done = Completer<String?>();
  late final Popup popup;
  popup = Popup('ask ${title.hashCode}', dim: at == null, anchor: at, (_) {
    final what = child ?? (text == null ? null : Text(text));
    final actions = [
      for (final c in choices)
        Btn(
          c,
          small: true,
          autofocus: c == choices.last,
          kind: c == danger ? BtnKind.danger : (c == choices.last ? BtnKind.primary : BtnKind.plain),
          onTap: () {
            if (!done.isCompleted) done.complete(c);
            window.closePopup(popup.id);
          },
        ),
    ];
    return _Closed(
      onClosed: () => done.isCompleted ? null : done.complete(null),
      child: at == null
          ? DialogFrame(title: title, actions: actions, child: what)
          : Popover(
              title: title,
              width: 340,
              child: Column(
                mainAxisSize: MainAxisSize.min,
                crossAxisAlignment: CrossAxisAlignment.stretch,
                spacing: 12,
                children: [
                  if (what != null)
                    DefaultTextStyle(
                      style: ui(12.5, color: PdColors.softText),
                      child: what,
                    ),
                  Wrap(alignment: WrapAlignment.end, spacing: 6, runSpacing: 6, children: actions),
                ],
              ),
            ),
    );
  });
  window.open(popup);
  return done.future;
}

/// Asks for a name; null when it was closed.
Future<String?> askText(
  WindowCubit window, {
  required String title,
  String text = '',
  String hint = '',
  String yes = 'Rename',
}) {
  final done = Completer<String?>();
  final field = TextEditingController(text: text);
  final id = 'ask ${title.hashCode}';
  void finish([String? v]) {
    if (!done.isCompleted) done.complete(v == null || v.trim().isEmpty ? null : v.trim());
    window.closePopup(id);
  }

  window.open(
    Popup(
      id,
      dim: true,
      (_) => _Closed(
        onClosed: () {
          if (!done.isCompleted) done.complete(null);
          field.dispose();
        },
        child: DialogFrame(
          title: title,
          actions: [
            Btn('Cancel', small: true, onTap: finish),
            Btn(yes, small: true, kind: BtnKind.primary, onTap: () => finish(field.text)),
          ],
          child: Field(
            controller: field,
            hint: hint,
            name: title,
            autofocus: true,
            selectAll: true,
            onSubmitted: finish,
          ),
        ),
      ),
    ),
  );
  return done.future;
}

/// Tells when the dialog around it is gone, however that came.
class _Closed extends StatefulWidget {
  const _Closed({required this.onClosed, required this.child});

  final VoidCallback onClosed;
  final Widget child;

  @override
  State<_Closed> createState() => _ClosedState();
}

class _ClosedState extends State<_Closed> {
  @override
  void dispose() {
    widget.onClosed();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => widget.child;
}

/// The few words at the bottom of the window.
class ToastView extends StatelessWidget {
  const ToastView(this.toast, {super.key});

  final Toast toast;

  @override
  Widget build(BuildContext context) => Semantics(
    liveRegion: true,
    child: Container(
      padding: const EdgeInsets.symmetric(horizontal: 14, vertical: 8),
      decoration: BoxDecoration(
        color: PdColors.highest,
        border: Border.all(color: PdColors.outline),
        borderRadius: BorderRadius.circular(8),
        boxShadow: popShadows,
      ),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        spacing: 9,
        children: [
          PdIcon(toast.bad ? Ic.warn : Ic.check, size: 14, color: toast.bad ? Ink.bad : PdColors.text),
          Flexible(child: Text(toast.text, style: Tx.row)),
        ],
      ),
    ),
  );
}
