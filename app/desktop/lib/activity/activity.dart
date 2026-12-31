// Area 3: the right column of the Work view. Owner: the sessions agent.

import 'dart:math';

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../data/caps.dart';
import '../data/sample/data.dart' show thisNode;
import '../devices/devices.dart' show showDevice;
import '../dialogs/pointed.dart';
import '../kit/kit.dart';
import '../sessions/actions.dart';
import '../sessions/filter_column.dart' show sessionGroups;
import '../state/accounts.dart';
import '../state/own_use.dart';
import '../state/window.dart';
import '../state/windows.dart' show WindowsCubit;
import '../state/work.dart';
import 'block.dart';

export 'commands.dart';
export 'details.dart';

/// Sessions in other folders, the load of the computer, the limits of the
/// plan. The shell gives it its width and draws the line at its left.
class ActivityColumn extends StatelessWidget {
  const ActivityColumn({super.key});

  @override
  Widget build(BuildContext context) => BlockColumn([
    const _Others(),
    if (context.can(Cap.load, context.win((w) => w.place?.node))) const _Load(),
    if (context.can(Cap.limits)) const _Limits(),
  ]);
}

class _Others extends StatelessWidget {
  const _Others();

  @override
  Widget build(BuildContext context) {
    final place = context.win((w) => w.place), all = knownSessions(context);
    final others = place == null ? all : all.notAt(place), window = context.window;
    return Block(
      id: 'sessions',
      title: place == null ? 'Sessions' : 'Sessions in other folders',
      note: '${others.length}',
      link: 'All ${all.length}',
      onLink: () => window.show(MainView.sessions),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          for (final (i, (state, name)) in [
            for (final g in sessionGroups)
              if (others.count(g.$1) > 0) g,
          ].indexed) ...[
            SectionLabel(name, count: others.count(state), padding: EdgeInsets.fromLTRB(1, i == 0 ? 2 : 11, 0, 5)),
            for (final s in others.inState(state))
              SessionCard(
                s,
                key: ValueKey(s.ref),
                onTap: () => window.openSession(s.ref),
                onMenu: (at) => showMenuAt(context, at, sessionMenu(context, s)),
              ),
          ],
          if (others.isEmpty) Text('None running.', style: Tx.rowMuted),
        ],
      ),
    );
  }
}

/// The computer of this window, or this Mac.
String _nodeOf(BuildContext context) =>
    context.win((w) => w.place?.node) ?? context.watch<DevicesCubit>().state.first.id;

class _Load extends StatelessWidget {
  const _Load();

  @override
  Widget build(BuildContext context) {
    final node = _nodeOf(context), load = context.select((LoadsCubit c) => c.state[node]);
    // It asks for the first value itself.
    if (load == null) return _Meters(node);
    return Block(
      id: 'load',
      title: '${context.watch<DevicesCubit>().nameOf(node)} load',
      note: '${load.cpu}%',
      link: 'Processes',
      onLink: () => showDevice(context.window, context.deps, node),
      child: _Meters(node),
    );
  }
}

/// Over the meters of the status bar: the same, and what is left of the plan.
class LoadPopover extends StatelessWidget {
  const LoadPopover({super.key});

  @override
  Widget build(BuildContext context) {
    final node = _nodeOf(context), window = context.window, deps = context.deps;
    return PointedBox(
      side: PointSide.above,
      width: 312,
      title: '${context.watch<DevicesCubit>().nameOf(node)} load',
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        mainAxisSize: MainAxisSize.min,
        children: [
          _Meters(node, none: Text('Reading the load…', style: Tx.rowMuted)),
          for (final l in context.watch<LimitsCubit>().state) ...[
            const SizedBox(height: 11),
            _LimitRow(l.name, l.note, l.left),
          ],
          const SizedBox(height: 14),
          Btn(
            'Show details',
            wide: true,
            onTap: () {
              window.closePopup();
              showDevice(window, deps, node);
            },
          ),
        ],
      ),
    );
  }
}

/// Now in a ring, the last hour in a line under it.
class _Meters extends StatefulWidget {
  const _Meters(this.node, {this.none = const SizedBox.shrink()});

  final String node;

  /// Until there is a value.
  final Widget none;

  @override
  State<_Meters> createState() => _MetersState();
}

class _MetersState extends State<_Meters> {
  /// Fresh values only while this is on the screen.
  late void Function() _stop;

  void Function() _watch() => context.read<LoadsCubit>().watch(widget.node);

  @override
  void initState() {
    super.initState();
    _stop = _watch();
  }

  @override
  void didUpdateWidget(_Meters old) {
    super.didUpdateWidget(old);
    if (old.node == widget.node) return;
    _stop();
    _stop = _watch();
  }

  @override
  void dispose() {
    _stop();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final node = widget.node, load = context.select((LoadsCubit c) => c.state[node]);
    if (load == null) return widget.none;
    final busiest = load.processes.firstOrNull, grey = ui(12, color: Ink.muted), text = ui(12);
    Widget half(String name, int percent, String more, List<double> trend, Color color) => Expanded(
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(
            spacing: 9,
            children: [
              Ring(percent / 100, words: '$percent%', color: color, name: '$name now'),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text(name, style: Tx.strong),
                    if (more.isNotEmpty) Text(more, style: Tx.small, maxLines: 2),
                  ],
                ),
              ),
            ],
          ),
          const SizedBox(height: 8),
          Sparkline(trend, name: '$name in the last hour', color: color),
        ],
      ),
    );
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Row(
          crossAxisAlignment: CrossAxisAlignment.start,
          spacing: 14,
          children: [
            half('CPU', load.cpu, '${load.coresUsed} of\n${load.cores} cores', load.cpuTrend, PdColors.primary),
            half(
              'RAM',
              load.memPercent,
              '${load.memUsed} of\n${load.memTotal.round()} GB',
              load.memTrend,
              PdColors.codeFunction,
            ),
          ],
        ),
        if (load.swapWords case final swap?) ...[
          const SizedBox(height: 10),
          Row(
            spacing: 12,
            children: [
              Text('Swap', style: grey),
              Expanded(child: node == thisNode ? const _SwapLine() : const SizedBox.shrink()),
              Text(swap, style: text),
            ],
          ),
        ],
        if (busiest != null) ...[
          SizedBox(height: load.swap == null ? 10 : 5),
          Row(
            spacing: 7,
            children: [
              Text('Busiest', style: grey),
              Expanded(
                child: Text(busiest.name, style: text, maxLines: 1, overflow: TextOverflow.ellipsis),
              ),
              Text('${busiest.cpu}%', style: text),
            ],
          ),
        ],
      ],
    );
  }
}

/// The last hour. macOS makes swap larger when it needs to, so there is no
/// whole: the line is as high as the most of that hour, but 1 GB at least.
class _SwapLine extends StatelessWidget {
  const _SwapLine();

  @override
  Widget build(BuildContext context) {
    final line = context.select((OwnUseCubit c) => c.state.swap);
    final top = line.fold(1073741824.0, max) * 1.1;
    return Sparkline(
      [for (final v in line) v < 0 ? v : v / top],
      name: 'Swap in the last hour',
      color: PdColors.codeFunction,
      height: 18,
    );
  }
}

class _Limits extends StatelessWidget {
  const _Limits();

  @override
  Widget build(BuildContext context) {
    final limits = context.watch<LimitsCubit>();
    final front = context.win((w) => w.session);
    final chat = front == null ? null : context.select((SessionsCubit c) => c.find(front));
    final left = chat?.contextLeft, none = limits.state.isEmpty;
    final why = context.select(
      (AccountsCubit c) => switch (c.state) {
        Accounts(quota: Provider(on: true, locked: true)) => 'Login is in the Keychain.',
        Accounts(quota: Provider(on: true, :final note)) => note.isEmpty ? 'Reading…' : note,
        Accounts(statusLine: true) => 'Shown after the next answer in a terminal.',
        _ => 'Not connected.',
      },
    );
    return Block(
      id: 'limits',
      title: 'Limits',
      link: none ? (why == 'Not connected.' ? 'Connect' : 'Details') : null,
      onLink: () => context.read<WindowsCubit>().openSettings('Accounts and limits'),
      note: limits.state.isEmpty ? '' : '${limits.state.first.left}% left',
      aside: none ? null : limits.plan,
      child: Column(
        spacing: 11,
        children: [
          if (left != null) _LimitRow('Context', chat!.name, left),
          if (none && left == null)
            SizedBox(
              width: double.infinity,
              child: Text(why, style: Tx.rowMuted),
            ),
          for (final l in limits.state) _LimitRow(l.name, l.note, l.left),
        ],
      ),
    );
  }
}

class _LimitRow extends StatelessWidget {
  const _LimitRow(this.name, this.note, this.left);

  final String name, note;
  final int left;

  @override
  Widget build(BuildContext context) => MergeSemantics(
    child: Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Row(
          crossAxisAlignment: CrossAxisAlignment.baseline,
          textBaseline: TextBaseline.alphabetic,
          children: [
            Text(name, style: Tx.row),
            const SizedBox(width: 6),
            Expanded(
              child: Text(
                note,
                style: ui(11.5, color: Ink.muted),
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
              ),
            ),
            Text('$left% left', style: ui(12)),
          ],
        ),
        const SizedBox(height: 5),
        Bar(left / 100, low: left < 20),
      ],
    ),
  );
}
