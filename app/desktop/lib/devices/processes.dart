// The busiest processes of a computer; one can be picked and ended.

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../data/models.dart';
import '../kit/kit.dart';
import '../state/work.dart';
import 'device_state.dart';
import 'parts.dart';

class TopProcesses extends StatefulWidget {
  const TopProcesses({super.key, required this.node});

  final String node;

  @override
  State<TopProcesses> createState() => _TopProcessesState();
}

class _TopProcessesState extends State<TopProcesses> {
  /// The rows are new ones every few seconds.
  ProcessRow? _picked;
  late final void Function() _stop;

  @override
  void initState() {
    super.initState();
    _stop = context.read<LoadsCubit>().watchRows();
  }

  @override
  void dispose() {
    _stop();
    super.dispose();
  }

  static bool _same(ProcessRow a, ProcessRow? b) =>
      b != null && a.pid == b.pid && a.started == b.started && a.name == b.name && a.session == b.session;

  @override
  Widget build(BuildContext context) {
    final all = context.watch<LoadsCubit>().rowsOf(widget.node);
    final picked = all.where((p) => _same(p, _picked)).firstOrNull ?? all.firstOrNull;
    Widget line(String a, String b, String c, String d, TextStyle first, TextStyle rest) => Row(
      children: [
        SizedBox(
          width: 130,
          child: Text(a, style: first, maxLines: 1, overflow: TextOverflow.ellipsis),
        ),
        Expanded(
          child: Text(
            b,
            style: ui(12.5, color: Ink.muted),
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
          ),
        ),
        SizedBox(
          width: 44,
          child: Text(c, style: rest, textAlign: TextAlign.right),
        ),
        SizedBox(
          width: 80,
          child: Text(d, style: rest, textAlign: TextAlign.right),
        ),
      ],
    );
    final head = ui(11.5, color: Ink.muted), text = ui(12.5);
    return DeviceBlock(
      'Top processes',
      button: picked == null ? null : 'End ${picked.name}',
      onLink: () => endProcess(context, widget.node, picked!),
      children: [
        Container(
          height: 26,
          padding: const EdgeInsets.symmetric(horizontal: 8),
          child: line('Process', 'Session', 'CPU', 'Memory', head, head),
        ),
        for (final p in all)
          Tap(
            onTap: () => setState(() => _picked = p),
            selected: p == picked,
            radius: 4,
            builder: (_, s) => Container(
              height: 28,
              padding: const EdgeInsets.symmetric(horizontal: 8),
              decoration: BoxDecoration(
                color: p == picked ? PdColors.sc : (s.hovered ? Ink.hover : null),
                borderRadius: BorderRadius.circular(4),
              ),
              child: line(p.name, p.session, '${p.cpu}%', p.memory, text, text),
            ),
          ),
      ],
    );
  }
}
