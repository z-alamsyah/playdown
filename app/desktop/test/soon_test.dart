// An engine without groups: other computers are coming soon. And the last
// window quits.

import 'package:flutter_test/flutter_test.dart';
import 'package:playdown_desktop/data/caps.dart';
import 'package:playdown_desktop/devices/devices.dart';
import 'package:playdown_desktop/dialogs/dialogs.dart';
import 'package:playdown_desktop/state/windows.dart';
import 'package:playdown_desktop/state/work.dart';
import 'package:playdown_mobile/app/di/di.dart';

import 'support/harness.dart';

class _Native extends NativeWindows {
  int quits = 0;
  @override
  void quit() => quits++;
}

class _Engine extends EngineCubit {
  bool? kept;
  @override
  Future<void> goodbye({required bool keep}) async => kept = keep;
}

final _now = <Setup>[
  put<Caps>(Caps(without: const {Cap.group})),
];

void main() {
  testWindow('other computers are coming soon', (t) async {
    final app = await pumpWindow(t, setups: _now);
    bool here(String node) => node == thisNode;
    expect(app.read<SessionsCubit>().state.every((s) => here(s.ref.node)), isTrue);
    expect(app.read<HistoryCubit>().state.every((h) => here(h.place.node)), isTrue);
    expect(app.read<PlacesCubit>().state.every((p) => here(p.node)), isTrue);
    expect(find.textContaining('· MacBook'), findsNothing);
    await app.shot('soon-main');

    openPlaceSwitcher(app.window);
    await app.settle();
    expect(find.text('Coming soon'), findsOneWidget);
    await app.shot('soon-places');
    app.window
      ..closePopup()
      ..show(MainView.sessions);
    await app.settle();
    expect(find.textContaining('on this Mac'), findsOneWidget);
    await app.shot('soon-sessions');

    app.window.show(MainView.devices);
    await app.settle();
    expect(find.text('Mac mini'), findsNothing);
    expect(find.text('Coming soon'), findsOneWidget);
    await app.shot('soon-devices');
    openPairing(app.window);
    await app.settle();
    expect(find.text('Join another computer'), findsOneWidget);
    expect(find.text('Join'), findsNothing);
    expect(find.textContaining('master'), findsNothing);
    await app.shot('soon-pair');
    app.window.closePopup();
    await app.settle();
  });

  testWindow('start screen without other computers', (t) async {
    final app = await pumpWindow(t, place: null, setups: _now);
    expect(find.textContaining('Folder on'), findsNothing);
    await app.shot('soon-start');
  });

  testWindow('closing the last window goes on in the menu bar, without a question', (t) async {
    final native = _Native(), engine = _Engine();
    final app = await pumpWindow(t, setups: [..._now, put<NativeWindows>(native), put<EngineCubit>(engine)]);
    final closing = requestClose(app.deps, app.windowId);
    await app.settle();
    await t.tap(find.text('Save all'));
    await app.settle();
    await closing;
    expect(find.text('Quit Playdown?'), findsNothing);
    expect((native.quits, engine.kept), (1, true));
  });

  testWindow('without the menu bar: closing the last window quits, and asks while agents work', (t) async {
    final native = _Native();
    final app = await pumpWindow(t, setups: [..._now, put<NativeWindows>(native)]);
    app.read<SettingsCubit>().set(QuitSettings.background, false);
    final windows = app.read<WindowsCubit>(), second = windows.openWork(apiMac);
    await requestClose(app.deps, second);
    expect(native.quits, 0);
    expect(windows.state.work.length, 1);

    final cancelled = requestClose(app.deps, app.windowId);
    await app.settle();
    // The sample has a file that is not saved: that comes first.
    await t.tap(find.text('Save all'));
    await app.settle();
    expect(find.text('Quit Playdown?'), findsOneWidget);
    await t.tap(find.text('Cancel'));
    await app.settle();
    await cancelled;
    expect(native.quits, 0);
    expect(windows.state.work.length, 1);

    app.read<SettingsCubit>().set(QuitSettings.pick, QuitPick.keep);
    await requestClose(app.deps, app.windowId);
    expect(native.quits, 1);
  });
}
