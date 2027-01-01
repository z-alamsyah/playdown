// The page of one computer: its load at the left, what is on it and who may
// open it at the right.

import 'dart:async';

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../data/caps.dart';
import '../data/models.dart';
import '../dialogs/folder_dialog.dart';
import '../kit/kit.dart';
import '../sessions/actions.dart';
import '../sessions/filter_column.dart' show sessionGroups;
import '../state/access.dart';
import '../state/settings.dart';
import '../state/window.dart';
import '../state/windows.dart';
import '../state/work.dart';
import 'copy_file.dart';
import 'device_state.dart';
import 'load_chart.dart';
import 'parts.dart';
import 'processes.dart';
import 'telegram.dart';

class ComputerLoadView extends StatefulWidget {
  const ComputerLoadView({super.key, required this.device});

  final Device device;

  @override
  State<ComputerLoadView> createState() => _ComputerLoadViewState();
}

class _ComputerLoadViewState extends State<ComputerLoadView> {
  /// The history is asked for again when a new load comes and it is this old.
  static const _fresh = Duration(seconds: 30);

  late final LoadsCubit _loads = context.read<LoadsCubit>();
  late final void Function() _stop;
  LoadHistory? _history;
  int _range = -1;
  DateTime _asked = DateTime(0);

  @override
  void initState() {
    super.initState();
    _stop = _loads.watch(widget.device.id);
  }

  @override
  void dispose() {
    _stop();
    super.dispose();
  }

  void _ask(int range) {
    final now = DateTime.now();
    if (range == _range && _history != null && now.difference(_asked) < _fresh) return;
    _range = range;
    _asked = now;
    _loads.history(widget.device.id, range).then((h) {
      // Not from build: the sample answers at once.
      scheduleMicrotask(() => mounted && range == _range ? setState(() => _history = h) : null);
    }, onError: (_) {});
  }

  @override
  Widget build(BuildContext context) {
    final load = loadOf(context, widget.device);
    if (load == null) {
      final d = widget.device;
      return d.state == DeviceState.old
          ? const DeviceLine('Update Playdown there', note: 'It cannot be opened until then')
          : DeviceLine(
              d.isUp ? 'Reading the load…' : 'Trying again',
              note: d.isUp ? null : 'Its sessions keep running there',
            );
    }
    final settings = context.watch<SettingsCubit>(), range = settings.get(DeviceSettings.range);
    _ask(range);
    final h = _history ?? const LoadHistory([], [], []);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Row(
          children: [
            Expanded(child: Text('Load', style: Tx.strong)),
            const RangePick(),
          ],
        ),
        const SizedBox(height: 10),
        LoadChart(
          name: 'CPU',
          now: load.cpu / 100,
          unit: '${load.coresUsed} of ${load.cores} cores',
          points: h.cpu,
          ticks: h.ticks,
          range: range,
          color: PdColors.primary,
          words: (v) => '${(v * 100).round()}%',
        ),
        const SizedBox(height: 22),
        LoadChart(
          name: 'Memory',
          now: load.memUsed / load.memTotal,
          unit:
              '${load.memUsed} of ${load.memTotal.round()} GB${load.swapWords == null ? '' : ' · swap ${load.swapWords}'}',
          points: h.memory,
          ticks: h.ticks,
          range: range,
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
            onLink: () => openFolderDialog(window, context.deps, node: d.id),
            children: [
              for (final p in places) _FolderLine(p, sessions.at(p).length),
              if (places.isEmpty) Text('None opened yet.', style: Tx.rowMuted),
            ],
          ),
        DeviceBlock(
          'Access',
          button: d.isUp && !d.viewOnly && context.can(Cap.files) && context.can(Cap.files, d.id) && places.isNotEmpty
              ? 'Copy a file there'
              : null,
          onLink: () => copyFileTo(context, d),
          children: [
            DeviceLine('This Mac on ${d.name}', value: d.viewOnly ? 'View only' : 'Everything'),
            DeviceLine('Joined', value: d.paired),
          ],
        ),
        if (d.isUp && context.can(Cap.load, d.id)) TopProcesses(node: d.id),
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
    final devices = context.watch<DevicesCubit>(), master = devices.find(devices.master);
    final remote = settings.get(DeviceSettings.remote), https = settings.get(DeviceSettings.https);
    final chat = settings.get(DeviceSettings.telegram), hasBot = settings.get(DeviceSettings.telegramToken).isNotEmpty;
    final telegram = hasBot || chat.isNotEmpty, access = context.watch<AccessCubit>().state;
    void copy(String text) {
      Clipboard.setData(ClipboardData(text: text));
      window.toast('Address copied');
    }

    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        if (master != null)
          DeviceBlock(
            'Master',
            children: [
              DeviceLine(master.name, value: master.status),
              DeviceLine(
                'Access to this Mac',
                note: 'For ${master.name} and every device paired with it',
                children: [
                  Seg(
                    small: true,
                    name: 'Access to this Mac',
                    items: const [SegItem('Everything'), SegItem('View only')],
                    index: device.viewOnly ? 1 : 0,
                    onPick: (i) => allowDevice(context, device, viewOnly: i == 1),
                  ),
                ],
              ),
            ],
          ),
        // One that has joined takes no devices of its own: they come through the master.
        if (master == null)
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
              if (remote && access.trouble.isNotEmpty) DeviceLine('Address', note: access.trouble),
              if (remote && access.trouble.isEmpty) ...[
                DeviceLine(
                  'Address',
                  note: access.address.isEmpty ? 'Waiting for Tailscale…' : access.address,
                  children: [
                    if (access.address.isNotEmpty) Btn('Copy', small: true, onTap: () => copy(access.address)),
                  ],
                ),
                DeviceLine(
                  'HTTPS through Tailscale',
                  note: !https
                      ? 'Browsers need it to pair'
                      : access.webTrouble.isNotEmpty
                      ? access.webTrouble
                      : access.webStarting || access.web.isEmpty
                      ? 'Getting a certificate…'
                      : access.web,
                  children: [
                    if (https && access.web.isNotEmpty) Btn('Copy', small: true, onTap: () => copy(access.web)),
                    Switcher(
                      name: 'HTTPS through Tailscale',
                      on: https,
                      onChanged: (on) async {
                        if (on && !await askFirst(window, title: httpsQuestion, text: httpsNote, yes: 'Turn on')) {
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
                note: !telegram
                    ? 'When an agent needs you or finishes'
                    : access.botTrouble.isNotEmpty
                    ? access.botTrouble
                    : access.botStarting
                    ? 'Asking Telegram…'
                    : access.bot.isNotEmpty
                    ? 'From @${access.bot} to chat $chat'
                    : 'To chat $chat',
                children: [
                  if (!telegram || access.botTrouble.isNotEmpty)
                    Btn(telegram ? 'Change…' : 'Set up…', small: true, onTap: () => setUpTelegram(window)),
                  if (telegram)
                    Btn(
                      'Turn off',
                      small: true,
                      onTap: () => settings
                        ..set(DeviceSettings.telegramToken, '')
                        ..set(DeviceSettings.telegram, ''),
                    ),
                ],
              ),
            ],
          ),
        if (context.can(Cap.load)) TopProcesses(node: device.id),
      ],
    );
  }
}
