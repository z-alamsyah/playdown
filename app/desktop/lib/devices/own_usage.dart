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

String cpuWords(double cores) => '${(cores * 100).toStringAsFixed(cores < .095 ? 1 : 0)}%';
String memoryWords(double bytes) => '${(bytes / (1 << 20)).round()} MB';

/// How long it was so: 'none in these 24 hours', '3 h 12 min'.
String closedWords(List<(double, double)> parts, int range) {
  final minutes = (parts.fold(0.0, (n, p) => n + p.$2 - p.$1) * const [60, 1440, 10080][range]).round();
  if (minutes == 0) return const ['none in this hour', 'none in these 24 hours', 'none in these 7 days'][range];
  final h = minutes ~/ 60, m = minutes % 60;
  return [if (h > 0) '$h h', if (m > 0) '$m min'].join(' ');
}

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

  /// A round number that all of [line] fits under, with room for its own words.
  static double _top(List<double> line, List<double> steps) {
    final most = line.fold(0.0, max);
    return steps.firstWhere((s) => s >= most * 1.2, orElse: () => most * 1.2);
  }

  static const _cpuSteps = [.05, .1, .25, .5, 1.0, 2.0, 4.0];
  static final _memorySteps = [
    for (final mb in const [32, 64, 128, 192, 256, 384, 512, 1024]) mb * 1048576.0,
  ];

  @override
  Widget build(BuildContext context) {
    final now = context.watch<OwnUseCubit>().state, h = _history;
    Widget chart(
      String name,
      String unit,
      double? now,
      List<double> line,
      Color color,
      List<double> steps,
      String Function(double) words, {
      double? full,
    }) {
      final top = _top([...line, now ?? 0], steps);
      return LoadChart(
        name: name,
        now: ((now ?? 0) / (full ?? top)).clamp(0.0, 1.0),
        full: full == null ? 0 : null,
        nowWords: now == null ? '–' : words(now),
        unit: unit,
        points: [for (final x in line) x < 0 ? x : x / top],
        color: color,
        ticks: h.ticks,
        range: widget.range,
        height: 130,
        top: words(top),
        words: (v) => words(v * top),
        bands: h.background,
      );
    }

    Widget part(String name, Used? u, List<double> cpu, List<double> memory, bool wide) {
      final charts = [
        chart('CPU', 'of one core', u?.cpu, cpu, PdColors.primary, _cpuSteps, cpuWords, full: 1),
        chart('Memory', 'now', u?.memory.toDouble(), memory, PdColors.codeFunction, _memorySteps, memoryWords),
      ];
      return Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Semantics(header: true, child: Text(name, style: Tx.title)),
          const SizedBox(height: 12),
          if (wide)
            Row(
              crossAxisAlignment: CrossAxisAlignment.start,
              spacing: 36,
              children: [for (final c in charts) Expanded(child: c)],
            )
          else ...[
            charts.first,
            const SizedBox(height: 22),
            charts.last,
          ],
          const SizedBox(height: 28),
        ],
      );
    }

    return LayoutBuilder(
      builder: (context, box) => Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          part('Engine', now.engine, h.engineCpu, h.engineMemory, box.maxWidth >= 700),
          part('App', now.app, h.appCpu, h.appMemory, box.maxWidth >= 700),
          // There too when it never was: else nobody knows that it can be.
          Row(
            spacing: 8,
            children: [
              Container(
                width: 14,
                height: 14,
                decoration: BoxDecoration(
                  color: backgroundTint,
                  border: Border(top: BorderSide(color: backgroundEdge, width: 2)),
                ),
              ),
              Expanded(
                child: Text(
                  '$menuBarOnly: ${closedWords(h.background, widget.range)}. '
                  'Playdown was quit, and only the engine and the menu bar icon were running.',
                  style: Tx.small,
                ),
              ),
            ],
          ),
          const SizedBox(height: 6),
          Text('Kept on this Mac only, for 30 days.', style: Tx.small),
        ],
      ),
    );
  }
}
