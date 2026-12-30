// The page of one computer: its load at the left, what is on it and who may
// open it at the right.

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../data/models.dart';
import '../data/sample/data.dart' show samplePairAddress;
import '../dialogs/folder_dialog.dart';
import '../kit/kit.dart';
import '../sessions/actions.dart';
import '../sessions/filter_column.dart' show sessionGroups;
import '../state/settings.dart';
import '../state/window.dart';
import '../state/windows.dart';
import '../state/work.dart';
import 'copy_file.dart';
import 'device_state.dart';
import 'load_chart.dart';
import 'parts.dart';
import 'processes.dart';

class ComputerLoadView extends StatelessWidget {
  const ComputerLoadView({super.key, required this.device});

  final Device device;

  static const _ticks = [
    ['09:42', '09:57', '10:12', '10:27', 'now'],
    ['Tue 10:42', '16:00', '22:00', '04:00', 'now'],
    ['Wed', 'Fri', 'Sun', 'Tue', 'now'],
  ];

  @override
  Widget build(BuildContext context) {
    final load = loadOf(context, device);
    if (load == null) {
      return const DeviceLine('Trying again', note: 'Its sessions keep running there');
    }
    final settings = context.watch<SettingsCubit>();
    final range = settings.get(DeviceSettings.range), cleared = settings.get(DeviceSettings.historyCleared);
    final (cpuDay, memDay) = dayOf(device.id);
    List<double> points(List<double> hour, List<int> day) => cleared
        ? const []
        : switch (range) {
            0 => hour,
            1 => [for (final v in day) v < 0 ? -1.0 : v / 1000],
            // The sample has one day; the week repeats it, each day a bit off.
            _ => [
              for (var d = 6; d >= 0; d--)
                for (var i = 0; i < day.length; i += 4) day[i] < 0 && d > 0 ? .04 : (day[i] / 1000 - d * .02),
            ].map((v) => v < -.5 ? -1.0 : v.clamp(.02, 1.0)).toList(),
          };
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Row(
          children: [
            Expanded(child: Text('Load', style: Tx.strong)),
            Seg(
              small: true,
              name: 'Time',
              items: const [SegItem('1 h'), SegItem('24 h'), SegItem('7 d')],
              index: range,
              onPick: (i) => settings.set(DeviceSettings.range, i),
            ),
          ],
        ),
        const SizedBox(height: 4),
        LoadChart(
          name: 'CPU',
          value: '${load.cpu}%',
          points: points(load.cpuTrend, cpuDay),
          ticks: _ticks[range],
          color: PdColors.primary,
          words: (v) => '${(v * 100).round()}%',
        ),
        const SizedBox(height: 22),
        LoadChart(
          name: 'Memory',
          value: '${load.memUsed}',
          unit: 'of ${load.memTotal.round()} GB',
          points: points(load.memTrend, memDay),
          ticks: _ticks[range],
          color: PdColors.codeFunction,
          words: (v) => '${(v * load.memTotal).toStringAsFixed(1)} GB',
        ),
      ],
    );
  }
}

/// The right column for a computer that is not this one.
class OtherComputerSide extends StatelessWidget {
  const OtherComputerSide({super.key, required this.device});

  final Device device;

  @override
  Widget build(BuildContext context) {
    final d = device, window = context.window;
    final sessions = [
      for (final s in context.watch<SessionsCubit>().state)
        if (s.ref.node == d.id) s,
    ];
    final places = [
      for (final p in context.watch<PlacesCubit>().state)
        if (p.node == d.id) p,
    ];
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        DeviceBlock(
          'Sessions on ${d.name}',
          count: sessions.length,
          children: [
            if (sessions.isEmpty) Text('No sessions.', style: Tx.rowMuted),
            for (final (state, name) in sessionGroups)
              if (sessions.count(state) > 0) ...[
                SectionLabel(name, count: sessions.count(state)),
                for (final s in sessions.inState(state))
                  SessionCard(
                    s,
                    key: ValueKey(s.ref),
                    onTap: () => window.openSession(s.ref),
                    onMenu: (at) => showMenuAt(context, at, sessionMenu(context, s)),
                  ),
              ],
          ],
        ),
        if (d.isUp)
          DeviceBlock(
            'Folders',
            link: 'Open another',
            onLink: () => openFolderDialog(window, node: d.id),
            children: [
              for (final p in places) _FolderLine(p, sessions.at(p).length),
              if (places.isEmpty) Text('None opened yet.', style: Tx.rowMuted),
            ],
          ),
        DeviceBlock(
          'Access',
          button: d.isUp && places.isNotEmpty ? 'Copy a file there' : null,
          onLink: () => copyFileTo(context, d),
          children: [
            DeviceLine('This Mac on ${d.name}', value: 'Everything'),
            DeviceLine('Joined', value: d.paired.isEmpty ? '12 Nov' : 'Today'),
          ],
        ),
        if (d.isUp) TopProcesses(node: d.id),
      ],
    );
  }
}

class _FolderLine extends StatelessWidget {
  const _FolderLine(this.place, this.sessions);

  final Place place;
  final int sessions;

  @override
  Widget build(BuildContext context) => Tap(
    onTap: () {
      final windows = context.read<WindowsCubit>(), there = windows.windowOf(place);
      there == null ? windows.openWork(place) : windows.focus(there);
    },
    tip: 'Open in new window',
    label: 'Open ${place.name} in new window',
    radius: 5,
    builder: (_, s) => Container(
      height: 34,
      decoration: BoxDecoration(
        color: s.hovered ? Ink.hover : null,
        border: Border(bottom: BorderSide(color: Ink.line)),
      ),
      child: Row(
        spacing: 9,
        children: [
          PdIcon(Ic.folder, size: 15, color: Ink.muted),
          Text(place.name, style: ui(13, w: FontWeight.w500)),
          Expanded(
            child: Text(
              place.path,
              style: mono(11.5, color: Ink.muted),
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
            ),
          ),
          Text(
            sessions == 0 ? 'No sessions' : '$sessions ${sessions == 1 ? 'session' : 'sessions'}',
            style: ui(12, color: Ink.muted),
          ),
        ],
      ),
    ),
  );
}

/// The right column for this Mac.
class ThisComputerSide extends StatelessWidget {
  const ThisComputerSide({super.key, required this.device});

  final Device device;

  @override
  Widget build(BuildContext context) {
    final settings = context.watch<SettingsCubit>(), window = context.window;
    final master = settings.get(DeviceSettings.master), masterName = context.read<DevicesCubit>().nameOf(master);
    final remote = settings.get(DeviceSettings.remote), https = settings.get(DeviceSettings.https);
    final telegram = settings.get(DeviceSettings.telegram);
    void copy(String text) {
      Clipboard.setData(ClipboardData(text: text));
      window.toast('Address copied');
    }

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        if (master.isNotEmpty)
          DeviceBlock(
            'Master',
            children: [
              DeviceLine(masterName, value: 'Connected'),
              DeviceLine(
                'Access to this Mac',
                note: 'For $masterName and every device paired with it',
                children: [
                  Seg(
                    small: true,
                    name: 'Access to this Mac',
                    items: const [SegItem('Everything'), SegItem('View only')],
                    index: device.viewOnly ? 1 : 0,
                    onPick: (i) => context.read<DevicesCubit>().change(device.id, (d) => d.copyWith(viewOnly: i == 1)),
                  ),
                ],
              ),
            ],
          ),
        // One that has joined takes no devices of its own: they come through the master.
        if (master.isEmpty)
          DeviceBlock(
            'Remote access',
            children: [
              DeviceLine(
                'Let other devices connect',
                note: 'Through Tailscale only, while this Mac is awake',
                children: [
                  Switcher(
                    name: 'Let other devices connect',
                    on: remote,
                    onChanged: (on) => settings.set(DeviceSettings.remote, on),
                  ),
                ],
              ),
              if (remote) ...[
                DeviceLine(
                  'Address',
                  note: '$samplePairAddress:7423',
                  children: [Btn('Copy', small: true, onTap: () => copy('$samplePairAddress:7423'))],
                ),
                DeviceLine(
                  'HTTPS through Tailscale',
                  note: https ? 'https://$samplePairAddress' : 'Browsers need it for the microphone',
                  children: [
                    if (https) Btn('Copy', small: true, onTap: () => copy('https://$samplePairAddress')),
                    Switcher(
                      name: 'HTTPS through Tailscale',
                      on: https,
                      onChanged: (on) async {
                        if (on &&
                            !await askFirst(
                              window,
                              title: 'Turn on HTTPS?',
                              text: 'The computer’s Tailscale name goes into the public certificate log.',
                              yes: 'Turn on',
                            )) {
                          return;
                        }
                        settings.set(DeviceSettings.https, on);
                      },
                    ),
                  ],
                ),
              ],
              DeviceLine(
                'Telegram messages',
                note: telegram.isEmpty ? 'When an agent needs you or finishes' : 'To $telegram',
                children: [
                  if (telegram.isEmpty)
                    Btn(
                      'Set up…',
                      small: true,
                      onTap: () async {
                        final chat = await askText(
                          window,
                          title: 'Telegram messages',
                          hint: 'Your Telegram name, @dina',
                          yes: 'Turn on',
                        );
                        if (chat == null) return;
                        settings.set(DeviceSettings.telegram, chat);
                        window.toast('Messages go to $chat');
                      },
                    )
                  else
                    Btn('Turn off', small: true, onTap: () => settings.set(DeviceSettings.telegram, '')),
                ],
              ),
            ],
          ),
        TopProcesses(node: device.id),
      ],
    );
  }
}
