// The right side of the Devices page: one device.

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../data/caps.dart';
import '../data/models.dart';
import '../kit/kit.dart';
import '../state/windows.dart';
import '../state/work.dart';
import 'computer_page.dart';
import 'device_list.dart';
import 'device_state.dart';
import 'parts.dart';

class DevicePage extends StatelessWidget {
  const DevicePage({super.key, required this.device});

  final Device device;

  @override
  Widget build(BuildContext context) {
    final d = device;
    return ColoredBox(
      color: PdColors.bg,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          _Header(d),
          Expanded(
            child: LayoutBuilder(
              builder: (context, box) {
                if (!d.isOpen) {
                  return SingleChildScrollView(
                    padding: const EdgeInsets.fromLTRB(24, 4, 24, 24),
                    child: Align(
                      alignment: Alignment.topLeft,
                      child: SizedBox(width: 640, child: d.isMaster ? _Master(d) : _Viewer(d)),
                    ),
                  );
                }
                // Without meters there is only what is on it and who may open it.
                if (!context.can(Cap.load, d.id)) {
                  return SingleChildScrollView(
                    padding: const EdgeInsets.fromLTRB(24, 4, 24, 24),
                    child: Align(
                      alignment: Alignment.topLeft,
                      child: SizedBox(
                        width: 640,
                        child: d.isThis ? ThisComputerSide(device: d) : OtherComputerSide(device: d),
                      ),
                    ),
                  );
                }
                final load = ComputerLoadView(key: ValueKey(d.id), device: d);
                final side = d.isThis ? ThisComputerSide(device: d) : OtherComputerSide(device: d);
                return SingleChildScrollView(
                  padding: const EdgeInsets.fromLTRB(24, 4, 24, 24),
                  child: box.maxWidth < 780
                      ? Column(
                          crossAxisAlignment: CrossAxisAlignment.stretch,
                          children: [load, const SizedBox(height: 28), side],
                        )
                      : Row(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: [
                            Expanded(child: load),
                            const SizedBox(width: 36),
                            SizedBox(width: box.maxWidth < 940 ? 340 : 404, child: side),
                          ],
                        ),
                );
              },
            ),
          ),
        ],
      ),
    );
  }
}

class _Header extends StatelessWidget {
  const _Header(this.d);

  final Device d;

  @override
  Widget build(BuildContext context) {
    final devices = context.watch<DevicesCubit>(), master = devices.master, m = devices.machineOf(d.id);
    final computers = devices.state.where((x) => x.isComputer).length, others = computers - 1;
    final about = switch (d) {
      Device(isComputer: false) => [
        d.viewOnly ? 'Can only look' : (computers == 1 ? 'Opens this Mac' : 'Opens all $computers computers'),
      ],
      Device(isThis: true) => [
        if (master.isNotEmpty)
          'Joined ${devices.nameOf(master)}'
        else if (others > 0)
          'Master of $others ${others == 1 ? 'computer' : 'computers'}',
        'On',
        if (m != null) ...['Engine ${m.engine}', '${m.cores} cores · ${m.memory} GB'],
      ],
      Device(isMaster: true) => ['Master of this Mac'],
      Device(isUp: true) when m != null => [
        if (m.direct.isNotEmpty) m.direct,
        if (m.address.isNotEmpty) m.address,
        'Engine ${m.engine}',
        '${m.cores} cores · ${m.memory} GB',
      ],
      Device(state: DeviceState.old) => ['Its Playdown is too old'],
      _ => [if (d.seen.isNotEmpty) 'Last seen ${d.seen.toLowerCase()}'],
    };
    // In a narrow window the buttons say less and the name stays readable.
    final narrow = MediaQuery.sizeOf(context).width < 1000;
    return Container(
      height: 72,
      padding: const EdgeInsets.symmetric(horizontal: 24),
      child: Row(
        spacing: 12,
        children: [
          PdIcon(deviceIcon(d.kind), size: 26, color: Ink.muted),
          Expanded(
            child: Column(
              mainAxisAlignment: MainAxisAlignment.center,
              crossAxisAlignment: CrossAxisAlignment.start,
              spacing: 2,
              children: [
                Semantics(
                  header: true,
                  child: Text(d.name, style: Tx.page, maxLines: 1, overflow: TextOverflow.ellipsis),
                ),
                Row(
                  spacing: 16,
                  children: [
                    if (!narrow) DeviceStatus(d, text: d.isThis ? 'This Mac' : null, strong: true),
                    Expanded(
                      child: Text.rich(
                        TextSpan(
                          children: [
                            for (final (i, part) in about.indexed) ...[
                              if (i > 0) const WidgetSpan(child: SizedBox(width: 16)),
                              TextSpan(
                                text: part,
                                style: part == m?.address ? mono(12, color: Ink.muted) : null,
                              ),
                            ],
                          ],
                        ),
                        style: ui(12, color: Ink.muted),
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                      ),
                    ),
                  ],
                ),
              ],
            ),
          ),
          Row(
            mainAxisSize: MainAxisSize.min,
            spacing: 8,
            children: [
              if (d.isUp && d.isOpen && !d.isThis)
                Btn(
                  narrow ? 'Open' : 'Open in new window',
                  icon: Ic.windows,
                  kind: BtnKind.primary,
                  onTap: () {
                    final place = context.read<PlacesCubit>().state.where((p) => p.node == d.id).firstOrNull;
                    context.read<WindowsCubit>().openWork(place);
                  },
                ),
              if (canRename(context, d)) Btn('Rename', onTap: () => renameDevice(context, d)),
              if (master.isNotEmpty && d.isThis)
                Btn('Leave', onTap: () => leaveMaster(context))
              else if (!d.isThis && master != d.id)
                Btn('Remove', kind: BtnKind.danger, onTap: () => removeDevice(context, d)),
            ],
          ),
        ],
      ),
    );
  }
}

/// The computer this Mac has joined: only that it is there.
class _Master extends StatelessWidget {
  const _Master(this.d);

  final Device d;

  @override
  Widget build(BuildContext context) => Column(
    children: [
      DeviceLine('This Mac', note: 'Phones and browsers open it through ${d.name}', value: 'Joined'),
      DeviceLine('Sessions and files', value: 'Only on ${d.name}'),
    ],
  );
}

/// A phone, tablet or browser.
class _Viewer extends StatelessWidget {
  const _Viewer(this.d);

  final Device d;

  @override
  Widget build(BuildContext context) => Column(
    children: [
      DeviceLine(
        'Access',
        note: d.viewOnly ? 'Can only look' : 'Can type, answer and change files',
        children: [
          Seg(
            small: true,
            name: 'Access',
            items: const [SegItem('Everything'), SegItem('View only')],
            index: d.viewOnly ? 1 : 0,
            onPick: (i) => allowDevice(context, d, viewOnly: i == 1),
          ),
        ],
      ),
      DeviceLine('Kind', value: d.about),
      DeviceLine('Paired on', value: d.paired),
      DeviceLine('Last seen', value: d.seen),
    ],
  );
}
