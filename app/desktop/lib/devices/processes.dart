// The busiest processes of a computer; each can be ended.

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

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

  @override
  Widget build(BuildContext context) {
    final all = context.watch<LoadsCubit>().rowsOf(widget.node);
    Widget line(String a, String b, String c, String d, TextStyle first, TextStyle rest, [Widget? end]) => Row(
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
          width: 72,
          child: Text(d, style: rest, textAlign: TextAlign.right),
        ),
        SizedBox(
          width: 32,
          child: end == null ? null : Align(alignment: Alignment.centerRight, child: end),
        ),
      ],
    );
    final head = ui(11.5, color: Ink.muted), text = ui(12.5);
    return DeviceBlock(
      'Top processes',
      children: [
        Container(
          height: 26,
          padding: const EdgeInsets.symmetric(horizontal: 8),
          child: line('Process', 'Session', 'CPU', 'Memory', head, head),
        ),
        for (final p in all)
          Container(
            height: 28,
            padding: const EdgeInsets.symmetric(horizontal: 8),
            child: line(
              p.name,
              p.session,
              '${p.cpu}%',
              p.memory,
              text,
              text, //
              // The rows change places: it asks with the name of the one that was hit.
              p.own
                  ? null
                  : IconBtn(Ic.close, 'End ${p.name}', size: 14, onTap: () => endProcess(context, widget.node, p)),
            ),
          ),
      ],
    );
  }
}
