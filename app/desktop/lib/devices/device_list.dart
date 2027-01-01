// The left column of the Devices page: Playdown itself, this Mac, the other computers, then
// what only shows them. One list, one button to pair.

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../data/caps.dart';
import '../data/models.dart';
import '../kit/kit.dart';
import '../state/own_use.dart';
import '../state/settings.dart';
import '../state/window.dart';
import '../state/work.dart';
import 'device_state.dart';
import 'own_usage.dart' show cpuWords, memoryWords;
import 'parts.dart';
import 'pairing.dart';

class DeviceList extends StatelessWidget {
  const DeviceList({super.key, required this.selected});

  final String selected;

  @override
  Widget build(BuildContext context) {
    final all = context.watch<DevicesCubit>().state;
    final joined = all.any((d) => d.isMaster);
    final others = [
      for (final d in all)
        if (d.isComputer && !d.isThis) d,
    ];
    final viewers = [
      for (final d in all)
        if (!d.isComputer) d,
    ];
    Widget row(Device d) => _DeviceRow(d, selected: d.id == selected);
    return Container(
      decoration: BoxDecoration(
        color: PdColors.low,
        border: Border(right: BorderSide(color: Ink.line)),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Expanded(
            child: ListView(
              children: [
                _OwnRow(selected: selected == DeviceSettings.playdown),
                const _Head('This Mac'),
                for (final d in all)
                  if (d.isThis) row(d),
                if (!context.read<Caps>().group) ...[const _Head('Computers'), const _Soon()],
                if (others.isNotEmpty) _Head('Computers', count: others.length),
                for (final d in others) row(d),
                if (viewers.isNotEmpty) _Head('Phones, tablets and browsers', count: viewers.length),
                for (final d in viewers) row(d),
                if (joined)
                  Padding(
                    padding: const EdgeInsets.all(14),
                    child: Text(
                      'Pair phones on ${context.read<DevicesCubit>().nameOf(others.first.id)}.',
                      style: Tx.rowMuted,
                    ),
                  )
                else
                  Padding(
                    padding: const EdgeInsets.all(12),
                    child: Anchor(
                      'pair',
                      child: SizedBox(
                        height: 30,
                        child: Btn(
                          'Pair a device',
                          icon: Ic.plus,
                          wide: true,
                          onTap: () => openPairing(context.window),
                        ),
                      ),
                    ),
                  ),
              ],
            ),
          ),
        ],
      ),
    );
  }
}

/// In the place of the other computers, until the engine has groups.
class _Soon extends StatelessWidget {
  const _Soon();

  @override
  Widget build(BuildContext context) => Container(
    height: 48,
    padding: const EdgeInsets.symmetric(horizontal: 14),
    decoration: BoxDecoration(
      border: Border(bottom: BorderSide(color: Ink.line)),
    ),
    child: Row(
      spacing: 10,
      children: [
        PdIcon(deviceIcon(DeviceKind.desktop), size: 18, color: Ink.muted),
        Expanded(child: Text('Other computers', style: Tx.rowMuted)),
        const Tag.soon(),
      ],
    ),
  );
}

class _Head extends StatelessWidget {
  const _Head(this.text, {this.count});

  final String text;
  final int? count;

  @override
  Widget build(BuildContext context) => Container(
    height: 32,
    alignment: Alignment.centerLeft,
    padding: const EdgeInsets.symmetric(horizontal: 14),
    decoration: BoxDecoration(
      color: PdColors.bg,
      border: Border(bottom: BorderSide(color: Ink.line)),
    ),
    child: SectionLabel(text, count: count, padding: EdgeInsets.zero),
  );
}

/// The mark and the words for how a device is.
class DeviceStatus extends StatelessWidget {
  const DeviceStatus(this.device, {super.key, this.text, this.strong = false});

  final Device device;
  final String? text;
  final bool strong;

  @override
  Widget build(BuildContext context) => Row(
    mainAxisSize: MainAxisSize.min,
    spacing: 6,
    children: [
      if (device.isUp)
        const StateGlyph.on()
      else
        ExcludeSemantics(child: StateGlyph(device.state != DeviceState.away ? SessionState.off : SessionState.idle)),
      Text(text ?? device.status, style: ui(12, color: strong ? PdColors.text : Ink.muted)),
    ],
  );
}

/// Playdown itself, before all devices: what the app and its engine use.
class _OwnRow extends StatefulWidget {
  const _OwnRow({required this.selected});

  final bool selected;

  @override
  State<_OwnRow> createState() => _OwnRowState();
}

class _OwnRowState extends State<_OwnRow> {
  late final void Function() _stop;

  @override
  void initState() {
    super.initState();
    _stop = context.read<OwnUseCubit>().watch();
  }

  @override
  void dispose() {
    _stop();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final now = context.watch<OwnUseCubit>().state, grey = ui(12, color: Ink.muted);
    return Tap(
      onTap: () => context.read<SettingsCubit>().set(DeviceSettings.selected, DeviceSettings.playdown),
      selected: widget.selected,
      radius: 0,
      builder: (context, s) => Container(
        padding: const EdgeInsets.fromLTRB(11, 11, 14, 13),
        decoration: BoxDecoration(
          color: widget.selected ? context.accent.soft : (s.hovered ? Ink.hover : null),
          border: Border(bottom: BorderSide(color: Ink.line)),
        ),
        child: Row(
          spacing: 7,
          children: [
            const PlaydownMark(size: 24),
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                spacing: 2,
                children: [
                  Text('Playdown', style: ui(13.5, w: FontWeight.w600, line: 20)),
                  for (final (name, u) in [('Engine', now.engine), ('App', now.app)])
                    Row(
                      children: [
                        SizedBox(width: 54, child: Text(name, style: grey)),
                        SizedBox(width: 74, child: Text('CPU ${u == null ? '–' : cpuWords(u.cpu)}', style: grey)),
                        Expanded(
                          child: Text(
                            'RAM ${u == null ? '–' : memoryWords(u.memory.toDouble())}',
                            style: grey,
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                          ),
                        ),
                      ],
                    ),
                ],
              ),
            ),
          ],
        ),
      ),
    );
  }
}

class _DeviceRow extends StatelessWidget {
  const _DeviceRow(this.device, {required this.selected});

  final Device device;
  final bool selected;

  @override
  Widget build(BuildContext context) {
    final d = device, load = loadOf(context, d);
    final master = context.select((DevicesCubit c) => c.master);
    final others = context.select((DevicesCubit c) => c.state.where((x) => x.isComputer).length) > 1;
    final sessions = context.watch<SessionsCubit>().state.where((s) => s.ref.node == d.id);
    final int asks = sessions.where((s) => s.state == SessionState.ask).length;
    final int works = sessions.where((s) => s.state == SessionState.work).length;
    final n = sessions.length;
    final line = switch (d) {
      Device(isComputer: false) => '${d.via} · ${d.viewOnly ? 'View only' : 'Everything'}',
      Device(state: DeviceState.old) => 'Its Playdown is too old',
      Device(isUp: false) => d.seen.isEmpty ? 'Trying again' : 'Last seen ${d.seen.toLowerCase()} · trying again',
      _ when master == d.id => 'Phones and browsers connect to it',
      _ when n == 0 => 'No sessions',
      _ =>
        '$n ${n == 1 ? 'session' : 'sessions'}'
            '${asks > 0 ? ' · $asks need you' : (works > 0 ? ' · $works working' : '')}',
    };
    return Tap(
      onTap: () => context.read<SettingsCubit>().set(DeviceSettings.selected, d.id),
      onSecondary: (at) => showMenuAt(context, at, [
        if (canRename(context, d)) MenuItem('Rename…', onTap: () => renameDevice(context, d)),
        if (!d.isThis && master.isEmpty) MenuItem('Remove…', danger: true, onTap: () => removeDevice(context, d)),
      ]),
      selected: selected,
      radius: 0,
      builder: (context, s) => Container(
        padding: const EdgeInsets.fromLTRB(14, 11, 14, 13),
        decoration: BoxDecoration(
          color: selected ? context.accent.soft : (s.hovered ? Ink.hover : null),
          border: Border(bottom: BorderSide(color: Ink.line)),
        ),
        child: Row(
          crossAxisAlignment: CrossAxisAlignment.start,
          spacing: 10,
          children: [
            Padding(
              padding: const EdgeInsets.only(top: 1),
              child: PdIcon(deviceIcon(d.kind), size: 18, color: selected ? context.accent.onSoft : Ink.muted),
            ),
            Expanded(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  Row(
                    spacing: 8,
                    children: [
                      Expanded(
                        child: Row(
                          spacing: 8,
                          children: [
                            Flexible(
                              child: Text(
                                d.name,
                                style: ui(13.5, w: FontWeight.w600, line: 20),
                                maxLines: 1,
                                overflow: TextOverflow.ellipsis,
                              ),
                            ),
                            if (master == d.id || master.isEmpty && d.isThis && others) const Tag('Master'),
                          ],
                        ),
                      ),
                      DeviceStatus(d),
                    ],
                  ),
                  const SizedBox(height: 2),
                  Text(
                    line,
                    style: ui(12, color: Ink.muted),
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                  ),
                  if (load != null) ...[
                    const SizedBox(height: 7),
                    Row(spacing: 14, children: [_Meter('CPU', load.cpu), _Meter('RAM', load.memPercent)]),
                  ],
                ],
              ),
            ),
          ],
        ),
      ),
    );
  }
}

class _Meter extends StatelessWidget {
  const _Meter(this.name, this.percent);

  final String name;
  final int percent;

  @override
  Widget build(BuildContext context) => Expanded(
    child: Row(
      spacing: 7,
      children: [
        Text(name, style: ui(11, color: Ink.muted)),
        Expanded(child: Bar(percent / 100)),
        Text('$percent%', style: ui(11.5)),
      ],
    ),
  );
}
