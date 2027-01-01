// A window: title bar, columns, panes, dock, status bar, and what floats over
// them. The areas fill their own parts; sizes and lines are drawn here.

import 'dart:async';
import 'dart:math';

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../activity/activity.dart';
import '../commands/commands.dart';
import '../data/caps.dart';
import '../devices/devices.dart';
import '../dialogs/dialogs.dart';
import '../files/files.dart';
import '../kit/kit.dart';
import '../sessions/sessions.dart';
import '../settings/general.dart' show GeneralSettings;
import '../state/settings.dart';
import '../state/window.dart';
import '../state/work.dart';
import '../terminal/terminal.dart';
import '../voice/voice.dart';
import 'panes_view.dart';
import 'status_bar.dart';
import 'title_bar.dart';

class WorkWindow extends StatelessWidget {
  const WorkWindow({super.key});

  @override
  Widget build(BuildContext context) {
    final health = context.watch<EngineCubit>(), engine = health.state;
    return CommandKeys(
      child: Focus(
        autofocus: true,
        child: WindowCanvas(
          child: Stack(
            children: [
              ColoredBox(
                color: PdColors.bg,
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    const TitleBar(),
                    const EngineBand(),
                    const LostSessions(),
                    Expanded(
                      child: health.coversAt(context.win((w) => w.place)) ? EngineCover(state: engine) : const _Views(),
                    ),
                    const StatusBar(),
                  ],
                ),
              ),
              const Positioned.fill(child: PopupLayer()),
              const Positioned(left: 40, right: 40, bottom: 44, child: DictationPill()),
              const Positioned(left: 40, right: 40, bottom: 44, child: _ToastLayer()),
            ],
          ),
        ),
      ),
    );
  }
}

/// The view of the title bar. Work stays as it is behind the others: its chats
/// and terminals would take many frames to be made again.
class _Views extends StatefulWidget {
  const _Views();

  @override
  State<_Views> createState() => _ViewsState();
}

class _ViewsState extends State<_Views> with Listens {
  /// Work was shown.
  bool _made = false;

  /// What has the keyboard when it is behind.
  final _work = FocusNode(debugLabel: 'Work', canRequestFocus: false, skipTraversal: true),
      _page = FocusNode(debugLabel: 'View', skipTraversal: true);
  FocusNode? _before;

  @override
  void initState() {
    super.initState();
    listen((WindowCubit c) => c.state.view, key: context.windowId, (was, now) {
      if (was == MainView.work) {
        final focus = FocusManager.instance.primaryFocus;
        _before = focus?.ancestors.contains(_work) ?? false ? focus : null;
        // The shortcuts of the window need it to be somewhere in here.
        if (_before != null) _page.requestFocus();
      } else if (now == MainView.work) {
        final back = _before;
        _before = null;
        // Not from a popup, and once it may have it again.
        WidgetsBinding.instance.addPostFrameCallback((_) {
          if (!mounted || back?.context == null || context.window.state.popup != null) return;
          // What came back with a session of its own in front has it already.
          final now = _work.enclosingScope?.focusedChild;
          if (!(now?.ancestors.contains(_work) ?? false)) back!.requestFocus();
        });
      }
    });
  }

  @override
  void dispose() {
    _work.dispose();
    _page.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final view = context.win((w) => w.view), work = view == MainView.work;
    _made |= work;
    return Focus(
      focusNode: _page,
      child: Stack(
        fit: StackFit.expand,
        children: [
          if (_made)
            Offstage(
              offstage: !work,
              child: TickerMode(
                enabled: work,
                child: ExcludeFocus(
                  excluding: !work,
                  child: Focus(focusNode: _work, child: const _Work()),
                ),
              ),
            ),
          switch (view) {
            MainView.work => const SizedBox.shrink(),
            MainView.sessions => const SessionsPage(),
            MainView.devices => const DevicesPage(),
          },
        ],
      ),
    );
  }
}

class _Work extends StatelessWidget {
  const _Work();

  @override
  Widget build(BuildContext context) => LayoutBuilder(
    builder: (context, box) {
      final window = context.window;
      final details = context.win((w) => w.details);
      final all = box.maxWidth;
      // In a narrow window the columns give way, the panes never vanish.
      final showLeft = context.win((w) => w.left), showRight = context.win((w) => w.right);
      var activity = showRight ? context.win((w) => w.rightWidth) : 0.0;
      var files = showLeft && context.can(Cap.files, context.win((w) => w.place?.node))
          ? context.win((w) => w.leftWidth)
          : 0.0;
      activity = min(activity, max(0, all - files - Sz.paneMin));
      files = min(files, max(0, all - activity - Sz.paneMin));
      // Settings, "Files column": at the left as a rule.
      final swap = context.select((SettingsCubit s) => s.get(GeneralSettings.filesRight));
      final (left, right) = swap ? (activity, files) : (files, activity);
      const filesColumn = FilesColumn();
      final activityColumn = details == null
          ? const ActivityColumn()
          : SessionDetails(key: ValueKey(details), session: details);
      void sizeFiles(double d) => window.resizeLeft(swap ? -d : d);
      void sizeActivity(double d) => window.resizeRight(swap ? -d : d);
      void filesBack() => window.resizeLeft(Sz.left - window.state.leftWidth);
      void activityBack() => window.resizeRight(window.state.rightWidth - Sz.right);
      return Stack(
        children: [
          if (left > 0)
            Positioned(left: 0, top: 0, bottom: 0, width: left - 1, child: swap ? activityColumn : filesColumn),
          Positioned(
            left: left,
            right: right,
            top: 0,
            bottom: 0,
            child: context.win((w) => w.place == null) ? const StartScreen() : const _Centre(),
          ),
          if (right > 0)
            Positioned(right: 0, top: 0, bottom: 0, width: right - 1, child: swap ? filesColumn : activityColumn),
          if (left > 0)
            Positioned(
              left: left - 5,
              top: 0,
              bottom: 0,
              child: DragLine(
                axis: Axis.horizontal,
                name: 'Resize left column',
                onDrag: swap ? sizeActivity : sizeFiles,
                onReset: swap ? activityBack : filesBack,
              ),
            ),
          if (right > 0)
            Positioned(
              right: right - 5,
              top: 0,
              bottom: 0,
              child: DragLine(
                axis: Axis.horizontal,
                name: 'Resize right column',
                onDrag: swap ? sizeFiles : sizeActivity,
                onReset: swap ? filesBack : activityBack,
              ),
            ),
        ],
      );
    },
  );
}

/// The panes and the dock, under them or at their right.
class _Centre extends StatelessWidget {
  const _Centre();

  @override
  Widget build(BuildContext context) => LayoutBuilder(
    builder: (context, box) {
      final window = context.window;
      if (!context.win((w) => w.dock && w.bench.dock.isNotEmpty)) return const PanesView();
      final below = context.win((w) => w.dockSide == DockSide.bottom);
      final most = below ? box.maxHeight - 120 : box.maxWidth - Sz.paneMin;
      final size = min(context.win((w) => below ? w.dockHeight : w.dockWidth), max(Sz.dockMin, most));
      return Stack(
        children: [
          Positioned(left: 0, top: 0, right: below ? 0 : size, bottom: below ? size : 0, child: const PanesView()),
          Positioned(
            right: 0,
            bottom: 0,
            left: below ? 0 : null,
            top: below ? null : 0,
            width: below ? null : size - 1,
            height: below ? size - 1 : null,
            child: const Dock(),
          ),
          Positioned(
            left: below ? 0 : null,
            right: below ? 0 : size - 5,
            top: below ? null : 0,
            bottom: below ? size - 5 : 0,
            child: DragLine(
              axis: below ? Axis.vertical : Axis.horizontal,
              name: 'Resize dock',
              onDrag: (d) => window.resizeDock(d, most),
            ),
          ),
        ],
      );
    },
  );
}

/// Shows WindowState.popup over a layer that closes it.
class PopupLayer extends StatefulWidget {
  const PopupLayer({super.key});

  @override
  State<PopupLayer> createState() => _PopupLayerState();
}

class _PopupLayerState extends State<PopupLayer> with Listens {
  FocusNode? _before;
  final _scope = FocusScopeNode(debugLabel: 'Popup');
  final _body = FocusNode(debugLabel: 'Popup body', skipTraversal: true);

  @override
  void dispose() {
    _scope.dispose();
    _body.dispose();
    super.dispose();
  }

  /// The keyboard goes to the field that asks for it, else to the popup
  /// itself. Asked after the frame and its focus changes, or it would be first.
  void _take() => WidgetsBinding.instance.addPostFrameCallback(
    (_) => scheduleMicrotask(() {
      if (mounted && context.window.state.popup != null && _scope.focusedChild == null) _body.requestFocus();
    }),
  );

  @override
  void initState() {
    super.initState();
    listen((WindowCubit c) => c.state.popup, key: context.windowId, (was, now) {
      // The keyboard goes back to where it was.
      if (was == null && now != null) _before = FocusManager.instance.primaryFocus;
      if (now != null && now.id != was?.id) _take();
      if (now == null) {
        if (_before?.context != null) _before!.requestFocus();
        _before = null;
      }
    });
  }

  @override
  Widget build(BuildContext context) {
    final p = context.win((w) => w.popup), window = context.window;
    if (p == null) return const SizedBox.shrink();
    return CallbackShortcuts(
      bindings: {const SingleActivator(LogicalKeyboardKey.escape): window.closePopup},
      child: FocusScope(
        node: _scope,
        autofocus: true,
        child: Stack(
          key: ValueKey(p.id),
          fit: StackFit.expand,
          children: [
            Semantics(
              label: 'Close',
              child: GestureDetector(
                behavior: HitTestBehavior.opaque,
                onTap: p.stays ? null : window.closePopup,
                child: p.dim ? Appear(from: 1, child: ColoredBox(color: Ink.scrim)) : null,
              ),
            ),
            Focus(
              focusNode: _body,
              child: Builder(builder: p.builder),
            ),
          ],
        ),
      ),
    );
  }
}

class _ToastLayer extends StatelessWidget {
  const _ToastLayer();

  @override
  Widget build(BuildContext context) {
    final t = context.win((w) => w.toast);
    return t == null
        ? const SizedBox.shrink()
        : Center(
            child: Appear(key: ObjectKey(t), child: ToastView(t)),
          );
  }
}
