// Device commands. (Show devices is view.devices, in the shell.)

import '../state/commands.dart';
import 'devices.dart';

void registerDevicesCommands(Commands all) {
  all.add(Command('devices.pair', 'Pair a device…', group: 'Devices', run: (c) => openPairing(c.window)));
}
