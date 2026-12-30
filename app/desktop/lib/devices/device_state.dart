// What the Devices page keeps besides the list itself, and what one can do
// with a device. All of it is sample state.

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../data/models.dart';
import '../data/sample/data.dart';
import '../kit/kit.dart';
import '../state/settings.dart';
import '../state/terminals.dart';
import '../state/window.dart';
import '../state/windows.dart';
import '../state/work.dart';
import 'sample_history.dart';

abstract final class DeviceSettings {
  /// The device whose page is open.
  static const selected = Setting<String>('devices.selected', 'mini');

  /// The computer this Mac has joined; '' while this Mac is the master.
  static const master = Setting<String>('devices.master', '');

  /// What was paired with this Mac before it joined; comes back after it leaves.
  static const waiting = Setting<List<Device>>('devices.waiting', []);

  static const remote = Setting<bool>('devices.remote', true);
  static const https = Setting<bool>('devices.https', false);

  /// The chat that gets a message when an agent needs a person; '' is off.
  static const telegram = Setting<String>('devices.telegram', '');

  /// 0: 1 h, 1: 24 h, 2: 7 d
  static const range = Setting<int>('devices.range', 1, keep: true);

  /// 'mini/psql': processes ended in this run.
  static const ended = Setting<List<String>>('devices.ended', []);

  /// Cleared in Settings, General.
  static const historyCleared = Setting<bool>('devices.historyCleared', false);
}

class Machine {
  const Machine({this.direct = '', this.address = '', required this.cores, required this.memory});

  /// 'direct, 18 ms'
  final String direct, address;
  final int cores, memory;
}

/// Asked before HTTPS goes on, on the page of this Mac and while pairing.
const httpsQuestion = 'Turn on HTTPS?';
const httpsNote = 'The computer’s Tailscale name goes into the public certificate log.';

/// How asking to join ends without the master saying yes.
enum JoinEnd { denied, timeout, code, fingerprint }

/// The sample: these codes end that way, any other is approved.
const sampleJoinEnds = {
  'DENYDENY': JoinEnd.denied,
  'WAITWAIT': JoinEnd.timeout,
  'PASTPAST': JoinEnd.code,
  'FAKEFAKE': JoinEnd.fingerprint,
};

const engineVersion = '0.9.2';

Machine machineOf(String node) => switch (node) {
  thisNode => const Machine(cores: 8, memory: 16),
  'studio' => const Machine(direct: 'direct, 24 ms', address: '100.84.12.9', cores: 10, memory: 16),
  _ => const Machine(direct: 'direct, 18 ms', address: '100.84.12.7', cores: 8, memory: 16),
};

/// The load now; null while the computer cannot be asked.
ComputerLoad? loadOf(BuildContext context, Device d) {
  final all = context.watch<LoadsCubit>().state;
  return d.isUp && d.isOpen ? all[d.id] ?? all['mini'] : null;
}

/// CPU and memory of the last day, thousandths, -1 for no record.
(List<int>, List<int>) dayOf(String node) => node == thisNode ? (macCpu, macMemory) : (miniCpu, miniMemory);

/// A row of 'Top processes': name, session, CPU, memory.
typedef ProcessRow = (String name, String session, int cpu, String memory);

List<ProcessRow> _processes(String node) => switch (node) {
  thisNode => const [
    ('node', 'pnpm dev', 41, '512 MB'),
    ('claude', 'Wave 2 build', 12, '418 MB'),
    ('claude', 'Fix paging', 9, '396 MB'),
    ('playdown-engine', '', 3, '204 MB'),
    ('zsh', '', 0, '8 MB'),
  ],
  'mini' => const [
    ('psql', 'Migrate users', 38, '240 MB'),
    ('claude', 'Migrate users', 14, '402 MB'),
    ('postgres', '', 7, '1.3 GB'),
    ('playdown-engine', '', 2, '188 MB'),
    ('node', 'Nightly evals', 1, '96 MB'),
  ],
  _ => const [('playdown-engine', '', 2, '188 MB'), ('zsh', '', 0, '8 MB')],
};

List<ProcessRow> processesOf(BuildContext context, String node) {
  final ended = context.select((SettingsCubit s) => s.get(DeviceSettings.ended));
  return [
    for (final p in _processes(node))
      if (!ended.contains('$node/${p.$1}/${p.$2}')) p,
  ];
}

Future<void> endProcess(BuildContext context, String node, ProcessRow p) async {
  final window = context.window, settings = context.read<SettingsCubit>();
  if (p.$1 == 'playdown-engine') return window.toast('The engine cannot be ended from here', bad: true);
  final yes = await askFirst(
    window,
    title: 'End ${p.$1}?',
    text: p.$2.isEmpty ? 'What it has not saved is lost.' : '“${p.$2}” may stop.',
    yes: 'End',
    danger: true,
  );
  if (!yes) return;
  settings.set(DeviceSettings.ended, [...settings.get(DeviceSettings.ended), '$node/${p.$1}/${p.$2}']);
  window.toast('Ended ${p.$1}');
}

/// Shows the page of a device.
void showDevice(WindowCubit window, Deps deps, String id) {
  deps.read<SettingsCubit>().set(DeviceSettings.selected, id);
  window.show(MainView.devices);
}

Future<void> renameDevice(BuildContext context, Device d) async {
  final devices = context.read<DevicesCubit>();
  final name = await askText(context.window, title: 'Rename device', text: d.name);
  if (name != null) devices.change(d.id, (d) => d.copyWith(name: name));
}

/// Takes a computer out with its sessions and folders. They keep running
/// there; this Mac no longer sees them.
void _drop(Deps deps, String node) {
  final sessions = deps.read<SessionsCubit>(), terms = deps.read<TerminalsCubit>();
  final places = deps.read<PlacesCubit>();
  for (final w in deps.read<WindowsCubit>().state.work) {
    final window = deps.read<WindowCubit>(w.id);
    if (window.state.place?.node == node) window.closePlace();
  }
  for (final s in [...sessions.state]) {
    if (s.ref.node == node) sessions.end(s.ref);
  }
  for (final t in [...terms.state]) {
    if (t.place.node == node) terms.end(t.id);
  }
  for (final p in [...places.state]) {
    if (p.node == node) places.forget(p);
  }
  deps.read<DevicesCubit>().remove(node);
}

Future<void> removeDevice(BuildContext context, Device d) async {
  final window = context.window, deps = context.deps, devices = context.read<DevicesCubit>();
  final computers = devices.state.where((x) => x.isComputer).length;
  final yes = await askFirst(
    window,
    title: 'Remove “${d.name}”?',
    text: d.isComputer
        ? 'This Mac and its devices can no longer open it. Sessions there keep running.'
        : 'It loses access to ${computers == 1 ? 'this Mac' : 'all $computers computers'} and has to be paired again.',
    yes: 'Remove',
    danger: true,
  );
  if (!yes) return;
  d.isComputer ? _drop(deps, d.id) : devices.remove(d.id);
  deps.read<SettingsCubit>().set(DeviceSettings.selected, thisNode);
  window.toast('Removed ${d.name}');
}

/// This Mac now belongs to Mac mini, which pairs the phones from here on. Mac
/// mini can open this Mac; this Mac only shows that it is there.
void joinMaster(Deps deps, WindowCubit window) {
  final devices = deps.read<DevicesCubit>();
  deps.read<SettingsCubit>().set(DeviceSettings.waiting, [
    for (final d in devices.state)
      if (!d.isComputer) d,
  ]);
  for (final d in [...devices.state]) {
    if (!d.isThis) d.isComputer ? _drop(deps, d.id) : devices.remove(d.id);
  }
  devices.add(sampleDevices.firstWhere((d) => d.id == 'mini').copyWith(isMaster: true));
  deps.read<SettingsCubit>().set(DeviceSettings.master, 'mini');
  window.toast('Joined Mac mini');
}

Future<void> leaveMaster(BuildContext context) async {
  final window = context.window, deps = context.deps, settings = context.read<SettingsCubit>();
  final master = settings.get(DeviceSettings.master), name = context.read<DevicesCubit>().nameOf(master);
  final yes = await askFirst(
    window,
    title: 'Leave “$name”?',
    child: Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.start,
      spacing: 6,
      children: [
        Text('$name and its devices can no longer open this Mac. Sessions here keep running.'),
        Text(
          'Remote access is off after that. Turn it on, and the devices from before can connect again.',
          style: Tx.rowMuted,
        ),
      ],
    ),
    yes: 'Leave',
    danger: true,
  );
  if (!yes) return;
  _drop(deps, master);
  settings.get(DeviceSettings.waiting).forEach(deps.read<DevicesCubit>().add);
  settings
    ..set(DeviceSettings.waiting, const [])
    ..set(DeviceSettings.remote, false)
    ..set(DeviceSettings.master, '')
    ..set(DeviceSettings.selected, thisNode);
  window.toast('Left $name');
}
