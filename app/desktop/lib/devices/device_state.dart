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
import '../state/work.dart';

abstract final class DeviceSettings {
  /// The device whose page is open.
  static const selected = Setting<String>('devices.selected', 'mini');

  /// [selected] while the page of Playdown itself is open.
  static const playdown = '#playdown';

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
    text: [
      if (p.pid > 0) 'Process ${p.pid}.',
      p.session.isEmpty ? 'What it has not saved is lost.' : '“${p.session}” may stop.',
    ].join(' '),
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

bool canRename(BuildContext context, Device d) => !d.isMaster;

Future<void> renameDevice(BuildContext context, Device d) async {
  final devices = context.read<DevicesCubit>(), window = context.window;
  final name = await askText(window, title: 'Rename device', text: d.name);
  if (name == null || !await window.did(devices.rename(d.id, name))) return;
  if (d.isThis && devices.nameStaysHere) window.toast('Other devices see it after the next engine update');
}

Future<void> allowDevice(BuildContext context, Device d, {required bool viewOnly}) =>
    context.window.did(context.read<DevicesCubit>().allow(d.id, viewOnly: viewOnly));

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
  if (!await window.did(devices.revoke(d.id))) return;
  if (d.isComputer) {
    deps.read<SessionsCubit>().forget(d.id);
    deps.read<TerminalsCubit>().forget(d.id);
    deps.read<PlacesCubit>().forgetNode(d.id);
  }
  deps.read<SettingsCubit>().set(DeviceSettings.selected, thisNode);
  window.toast('Removed ${d.name}');
}

Future<void> leaveMaster(BuildContext context) async {
  final window = context.window, settings = context.read<SettingsCubit>(), devices = context.read<DevicesCubit>();
  final name = devices.nameOf(devices.master);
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
  if (!yes || !await window.did(devices.leave())) return;
  settings
    ..set(DeviceSettings.remote, false)
    ..set(DeviceSettings.selected, thisNode);
  window.toast('Left $name');
}
