// The page of Playdown itself: what the app and its engine use, now and over
// time. The files behind it are for whoever wants to look closer.

import 'dart:async';
import 'dart:math';

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../kit/kit.dart';
import '../state/own_use.dart';
import '../state/settings.dart';
import '../state/window.dart';
import '../state/windows.dart';
import 'device_state.dart';
import 'load_chart.dart';
import 'parts.dart';

class OwnPage extends StatelessWidget {
  const OwnPage({super.key});

  @override
  Widget build(BuildContext context) {
    final folder = context.read<OwnUseCubit>().folder;
    return ColoredBox(
      color: PdColors.bg,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Container(
            height: 72,
            padding: const EdgeInsets.fromLTRB(20, 0, 24, 0),
            child: Row(
              spacing: 10,
              children: [
                const PlaydownMark(size: 36),
                Expanded(
                  child: Column(
                    mainAxisAlignment: MainAxisAlignment.center,
                    crossAxisAlignment: CrossAxisAlignment.start,
                    spacing: 2,
                    children: [
                      Semantics(header: true, child: Text('Playdown', style: Tx.page)),
                      Text(
                        'App and engine on this Mac',
                        style: ui(12, color: Ink.muted),
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                      ),
                    ],
                  ),
                ),
                const RangePick(),
                if (folder != null)
                  Btn(
                    'Show the data',
                    onTap: () async {
                      final window = context.window;
                      if (!await context.read<NativeWindows>().reveal(folder)) window.toast('Nothing is written yet');
                    },
                  ),
              ],
            ),
          ),
          Expanded(
            child: SingleChildScrollView(
              padding: const EdgeInsets.fromLTRB(24, 12, 24, 24),
              child: OwnUsage(range: context.select((SettingsCubit s) => s.get(DeviceSettings.range))),
            ),
          ),
        ],
      ),
    );
  }
}

class OwnUsage extends StatefulWidget {
  const OwnUsage({super.key, required this.range});

  /// 0: 1 h, 1: 24 h, 2: 7 d
  final int range;

  @override
  State<OwnUsage> createState() => _OwnUsageState();
}

class _OwnUsageState extends State<OwnUsage> {
  late final OwnUseCubit _own = context.read<OwnUseCubit>();
  late final void Function() _stop;
  late final Timer _again;
  OwnHistory _history = const OwnHistory();

  static const _app = PdColors.primary, _engine = PdColors.ok;

  @override
  void initState() {
    super.initState();
    _stop = _own.watch();
    _again = Timer.periodic(const Duration(minutes: 1), (_) => _ask());
    _ask();
  }

  @override
  void didUpdateWidget(OwnUsage old) {
    super.didUpdateWidget(old);
    if (old.range != widget.range) _ask();
  }

  @override
  void dispose() {
    _stop();
    _again.cancel();
    super.dispose();
  }

  void _ask() {
    final range = widget.range;
    _own.history(range).then((h) {
      // Not from build: the sample answers at once.
      scheduleMicrotask(() => mounted && range == widget.range ? setState(() => _history = h) : null);
    });
  }

  static String _cpu(double cores) => '${(cores * 100).toStringAsFixed(cores < .095 ? 1 : 0)}%';
  static String _mb(double bytes) => '${(bytes / (1 << 20)).round()} MB';

  /// A round number that [a] and [b] fit under, with room for its own words.
  static double _top(List<double> a, List<double> b, List<double> steps) {
    final most = [...a, ...b].fold(0.0, max);
    return steps.firstWhere((s) => s >= most * 1.2, orElse: () => most * 1.2);
  }

  @override
  Widget build(BuildContext context) {
    final now = context.watch<OwnUseCubit>().state, h = _history;
    final app = now.app, engine = now.engine;
    Widget half(String name, Used? u, Color color) => Expanded(
      child: Row(
        spacing: 11,
        children: [
          Ring(u?.cpu ?? 0, words: u == null ? '–' : _cpu(u.cpu), color: color, name: '$name now'),
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Text(name, style: Tx.strong),
                Text(u == null ? 'Not measured yet' : '${_mb(u.memory.toDouble())} memory', style: Tx.small),
              ],
            ),
          ),
        ],
      ),
    );
    Widget chart(String name, List<double> a, List<double> b, List<double> steps, String Function(double) words) {
      final top = _top(a, b, steps);
      List<double> part(List<double> v) => [for (final x in v) x < 0 ? x : x / top];
      return LoadChart(
        name: name,
        points: part(a),
        color: _app,
        second: part(b),
        secondColor: _engine,
        ticks: h.ticks,
        height: 190,
        top: words(top),
        words: (v) => words(v * top),
      );
    }

    final cpu = chart('CPU', h.appCpu, h.engineCpu, const [.05, .1, .25, .5, 1, 2, 4], _cpu);
    final memory = chart('Memory', h.appMemory, h.engineMemory, [
      for (final mb in const [64, 128, 192, 256, 384, 512, 1024]) mb * 1048576.0,
    ], _mb);
    return LayoutBuilder(
      builder: (context, box) => Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Row(spacing: 14, children: [half('App', app, _app), half('Engine', engine, _engine)]),
          const SizedBox(height: 28),
          if (box.maxWidth < 780) ...[
            cpu,
            const SizedBox(height: 28),
            memory,
          ] else
            Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              spacing: 36,
              children: [
                Expanded(child: cpu),
                Expanded(child: memory),
              ],
            ),
          const SizedBox(height: 22),
          Text('CPU is of one core. Kept on this Mac only, for 30 days.', style: Tx.small),
        ],
      ),
    );
  }
}
