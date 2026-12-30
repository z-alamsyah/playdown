// "Playdown" on the page of this Mac: what the app and its engine use, now and
// over time. The files behind it are for whoever wants to look closer.

import 'dart:async';
import 'dart:math';

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../kit/kit.dart';
import '../state/own_use.dart';
import '../state/window.dart';
import '../state/windows.dart';
import 'load_chart.dart';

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
    final now = context.watch<OwnUseCubit>().state, h = _history, folder = _own.folder;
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
        height: 110,
        top: words(top),
        words: (v) => words(v * top),
      );
    }

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        BlockTitle(
          'Playdown',
          link: folder == null ? null : 'Show the data',
          onLink: () async {
            final window = context.window;
            if (!await context.read<NativeWindows>().reveal(folder!)) window.toast('Nothing is written yet');
          },
        ),
        Text('CPU of one core. Kept on this Mac only, for 30 days.', style: Tx.small),
        const SizedBox(height: 12),
        Row(spacing: 14, children: [half('App', app, _app), half('Engine', engine, _engine)]),
        const SizedBox(height: 18),
        chart('CPU', h.appCpu, h.engineCpu, const [.05, .1, .25, .5, 1, 2, 4], _cpu),
        const SizedBox(height: 18),
        chart('Memory', h.appMemory, h.engineMemory, [
          for (final mb in const [64, 128, 192, 256, 384, 512, 1024]) mb * 1048576.0,
        ], _mb),
      ],
    );
  }
}
