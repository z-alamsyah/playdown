// What the Devices page keeps besides the list itself, and what one can do
// with a device. All of it is sample state.

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../data/caps.dart';
import '../data/models.dart';
import '../data/sample/data.dart';
import '../kit/kit.dart';
import '../state/settings.dart';
import '../state/terminals.dart';
import '../state/window.dart';
import '../state/windows.dart';
import '../state/work.dart';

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

  /// Of the bot that sends it. The engine keeps it and never tells it again.
  static const telegramToken = Setting<String>('devices.telegramToken', '');

  /// 0: 1 h, 1: 24 h, 2: 7 d
  static const range = Setting<int>('devices.range', 1, keep: true);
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

/// The load now; null while the computer cannot be asked.
ComputerLoad? loadOf(BuildContext context, Device d) {
  final all = context.watch<LoadsCubit>().state;
  return d.isUp && d.isOpen ? all[d.id] ?? all['mini'] : null;
}

Future<void> endProcess(BuildContext context, String node, ProcessRow p) async {
  final window = context.window, loads = context.read<LoadsCubit>();
  if (p.own) return window.toast('The engine cannot be ended from here', bad: true);
  final yes = await askFirst(
    window,
    title: 'End ${p.name}?',
    text: p.session.isEmpty ? 'What it has not saved is lost.' : '“${p.session}” may stop.',
    yes: 'End',
    danger: true,
  );
  if (!yes) return;
  await window.did(loads.endProcess(node, p), 'Ended ${p.name}');
}

/// Shows the page of a device.
void showDevice(WindowCubit window, Deps deps, String id) {
  deps.read<SettingsCubit>().set(DeviceSettings.selected, id);
  window.show(MainView.devices);
}

/// The name of this Mac is one of its group; without one it is macOS that has it.
bool canRename(BuildContext context, Device d) => !d.isMaster && (!d.isThis || context.read<Caps>().group);

Future<void> renameDevice(BuildContext context, Device d) async {
  final devices = context.read<DevicesCubit>(), window = context.window;
  final name = await askText(window, title: 'Rename device', text: d.name);
  if (name != null) await window.did(devices.rename(d.id, name));
}

Future<void> allowDevice(BuildContext context, Device d, {required bool viewOnly}) =>
    context.window.did(context.read<DevicesCubit>().allow(d.id, viewOnly: viewOnly));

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
  if (d.isComputer) {
    _drop(deps, d.id);
  } else if (!await window.did(devices.revoke(d.id))) {
    return;
  }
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
