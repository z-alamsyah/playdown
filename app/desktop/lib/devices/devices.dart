// Area 4: every computer, phone, tablet and browser on one page, and the one
// way to pair them. Owner: the devices and settings agent.

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../kit/kit.dart';
import '../state/settings.dart';
import '../state/work.dart';
import 'device_list.dart';
import 'device_page.dart';
import 'device_state.dart';
import 'own_usage.dart';

export 'commands.dart';
export 'device_state.dart' show showDevice;
export 'pairing.dart' show PairDialog, openPairing;

/// The whole page under the title bar in the Devices view, its own left
/// column (Sz.leftDevices) included.
class DevicesPage extends StatelessWidget {
  const DevicesPage({super.key});

  @override
  Widget build(BuildContext context) {
    final devices = context.watch<DevicesCubit>();
    final picked = context.select((SettingsCubit s) => s.get(DeviceSettings.selected));
    final own = picked == DeviceSettings.playdown;
    final device = devices.find(picked) ?? devices.state.firstWhere((d) => d.isThis);
    return LayoutBuilder(
      builder: (context, box) => Row(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          SizedBox(
            width: box.maxWidth < 900 ? 280 : Sz.leftDevices,
            child: DeviceList(selected: own ? picked : device.id),
          ),
          Expanded(child: own ? const OwnPage() : DevicePage(device: device)),
        ],
      ),
    );
  }
}
