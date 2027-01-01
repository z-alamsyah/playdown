// Several computers: a Master and its Member, on the engine's demo.

import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:playdown_desktop/data/caps.dart';
import 'package:playdown_desktop/data/models.dart';
import 'package:playdown_desktop/devices/device_state.dart';
import 'package:playdown_desktop/engine/nodes.dart';
import 'package:playdown_desktop/state/access.dart';
import 'package:playdown_desktop/state/files.dart';
import 'package:playdown_desktop/state/panes.dart';
import 'package:playdown_desktop/state/settings.dart';
import 'package:playdown_desktop/state/terminals.dart';
import 'package:playdown_desktop/state/window.dart';
import 'package:playdown_desktop/state/work.dart';
import 'package:playdown_mobile/app/di/di.dart';

import 'demo.dart';

void main() {
  test('whose line it is', () {
    const id = 'fa20765d7207fc5c';
    expect(Nodes.split('{"ev":"sessions","sessions":[]}'), (null, '{"ev":"sessions","sessions":[]}'));
    expect(Nodes.split('{"ev":"sessions","sessions":[],"node":"$id"}'), (id, '{"ev":"sessions","sessions":[]}'));
    // Text that only looks like it.
    final said = jsonEncode({'ev': 'ui', 'text': 'x,"node":"$id"'});
    expect(Nodes.split(said), (null, said));
    final nodes = jsonEncode({
      'ev': 'nodes',
      'nodes': [
        {'node': id},
      ],
    });
    expect(Nodes.split(nodes), (null, nodes));
    expect(Nodes.split('{"ev":"ui_ack","id":"c1","node":"$id","ok":false,"why":"offline"}').$1, id);
    expect(namedFor(id, '{"op":"attach","id":"t1"}'), '{"node":"$id","op":"attach","id":"t1"}');
    // A large one goes in parts: together they are the message for that computer.
    final whole = jsonEncode({'op': 'ui_send', 'id': 'c1', 'text': 'a "b" c'});
    final parts = [
      for (final (i, d) in [whole.substring(0, 12), whole.substring(12)].indexed)
        jsonDecode(namedFor(id, jsonEncode({'op': 'part', 'k': '3', 'i': i, 'n': 2, 'd': d}))) as Map<String, dynamic>,
    ];
    expect(parts.map((p) => p['k']), everyElement('$id/3'));
    expect(jsonDecode('${parts[0]['d']}${parts[1]['d']}'), {'node': id, ...jsonDecode(whole) as Map});
    expect(Nodes.split('{"ev":"part","i":1,"k":"$id/3"}'), (id, '{"ev":"part","i":1,"k":"3"}'));
  });

  group('demo', skip: demoEngine == null ? 'PLAYDOWN_DEMO_ENGINE is not set' : false, () {
    late Demo demo;
    late Deps deps;
    tearDown(() => demo.end());

    Future<void> start(String scenario) async {
      demo = await Demo.start(scenario: scenario);
      deps = demo.deps;
    }

    DevicesCubit devices() => deps.read<DevicesCubit>();
    Device? server() => devices().state.where((d) => d.name == 'Linux server').firstOrNull;

    test('a Member is opened like this computer', () async {
      await start('group');
      final sessions = deps.read<SessionsCubit>(), terms = deps.read<TerminalsCubit>();
      await until(() => server()?.isUp ?? false, 'the server');
      expect(deps.read<Caps>().group, isTrue);
      final node = server()!.id, place = Place(node, '~/billing-api');
      expect(devices().machineOf(node)!.cores, 8);
      expect(devices().master, '');
      // The same ids are on both.
      final there = SessionRef(node, 'c1');
      await until(() => sessions.find(there) != null, 'its sessions');
      expect(sessions.find(const SessionRef('mac', 'c1')), isNotNull);
      expect(sessions.find(there)!.place, place);
      await until(() => sessions.find(there)!.model.isNotEmpty, 'what was said before we were connected');
      expect(deps.read<PlacesCubit>().state, contains(place));
      expect(devices().placeName(place), 'billing-api · Linux server');

      // A terminal there.
      final id = await terms.open(place);
      expect(id, startsWith('$node/'));
      expect(terms.find(id)!.place, place);
      final hide = terms.show(id);
      String text() => [for (final l in terms.screen(id)!.buffer.lines.toList()) l.getText()].join('\n');
      await until(() => text().trim().isNotEmpty, 'its screen');
      terms.run(id, 'echo from-$node');
      await until(() => text().contains('from-$node'), 'its answer');
      hide();
      terms.end(id);
      await until(() => terms.find(id) == null, 'the end');
      expect(terms.find('t1'), isNotNull);

      // A chat there, and its files.
      final ref = await sessions.start(place: place, name: 'There', prompt: 'Hello');
      expect(ref.node, node);
      sessions.rename(ref, 'Renamed');
      await until(() => sessions.find(ref)?.name == 'Renamed', 'the name');
      final files = deps.read<FilesCubit>()..of(place);
      await until(() => files.of(place).known && files.of(place).saved.isNotEmpty, 'its files');
      expect(files.create(place, 'new.txt', text: 'hi'), isTrue);
      await until(() => files.of(place).text('new.txt') == 'hi', 'the new file');
      expect(await deps.read<PlacesCubit>().inside(node, '~'), contains('~/billing-api'));

      // Its load, beside the one here.
      final loads = deps.read<LoadsCubit>(), a = loads.watch(node), b = loads.watch('mac');
      await until(() => loads.state.containsKey(node) && loads.state.containsKey('mac'), 'both loads');
      expect(loads.state[node]!.memTotal, greaterThan(0));
      a();
      b();

      deps.read<HistoryCubit>().look(place);
      await until(() => deps.read<HistoryCubit>().state.any((h) => h.place == place), 'its history');
    });

    test('it goes and comes back, is renamed and taken out', () async {
      await start('group');
      final sessions = deps.read<SessionsCubit>();
      await until(() => server()?.isUp ?? false, 'the server');
      final node = server()!.id, ref = SessionRef(node, 'c1');
      await until(() => sessions.find(ref) != null, 'its sessions');
      final window = deps.read<WindowCubit>('w9')..openSession(ref);
      expect(window.state.place!.node, node);

      demo.group('offline');
      await until(() => server()!.state == DeviceState.unreachable, 'offline');
      expect(sessions.find(ref), isNotNull, reason: 'as it was seen last');
      expect(sessions.find(ref)!.place, Place(node, '~/billing-api'));
      expect(deps.read<SessionSource>().linkOf(node).online, isFalse);
      await expectLater(deps.read<TerminalsCubit>().open(Place(node, '~/billing-api')), throwsA(isA<Refused>()));
      window.panes((_) => Panes.of([ChatTab(ref)]));
      await window.split(DropSide.right);
      expect(window.state.panes.leaves, hasLength(1));
      expect(window.state.toast!.bad, isTrue);
      demo.group('online');
      await until(() => server()!.isUp && deps.read<SessionSource>().linkOf(node).online, 'back');
      demo.group('view on');
      await until(() => server()!.viewOnly && deps.read<SessionSource>().linkOf(node).viewOnly, 'only looking');
      demo.group('update');
      await until(() => server()!.state == DeviceState.old, 'too old');

      await devices().rename(node, 'Build server');
      await until(() => devices().nameOf(node) == 'Build server', 'the name');
      await devices().revoke(node);
      await until(() => devices().find(node) == null, 'gone');
      await until(() => sessions.find(ref) == null, 'its sessions gone');
      expect(deps.read<PlacesCubit>().state.any((p) => p.node == node), isFalse);
      expect(window.state.place, isNull, reason: 'its window has no folder any more');
      expect(sessions.find(const SessionRef('mac', 'c1')), isNotNull);
    });

    test('a computer asks to join', () async {
      await start('');
      expect(server(), isNull);
      final access = deps.read<AccessCubit>();
      deps.read<SettingsCubit>().set(DeviceSettings.remote, true);
      await access.open();
      await until(() => access.state.code != null, 'the code');
      demo.group('ask');
      await until(() => access.state.asking?.isComputer ?? false, 'the server');
      expect(access.state.asking!.about, 'Computer · Linux');
      await access.answer(access.state.asking!, yes: true);
      await until(() => server()?.isUp ?? false, 'in the list');
      expect(access.state.asking, isNull);
    });

    test('this computer joins another, and leaves it', () async {
      await start('');
      final access = deps.read<AccessCubit>();
      Future<JoinEnd> ends(String code) async {
        await access.join('100.64.0.9', code);
        await until(() => access.state.joining?.end != null, 'the end of $code');
        final end = access.state.joining!.end!;
        access.unjoin();
        return end;
      }

      expect(await ends('DENYDENY'), JoinEnd.denied);
      expect(await ends('FULLFULL'), JoinEnd.full);
      expect(await ends('AWAYAWAY'), JoinEnd.unreachable);
      await expectLater(access.join('not an address', 'K7Q29XMF'), throwsA(isA<Refused>()));
      expect(access.state.joining, isNull);

      await access.join('playdown://pair?c=K7Q29XMF&a=100.64.0.9%3A7424&n=Mac%20mini&f=ab12', 'K7Q29XMF');
      await until(() => access.state.joining?.confirm.isNotEmpty ?? false, 'the number');
      expect(access.state.joining!.name, 'Mac mini');
      await until(() => access.state.joining?.done ?? false, 'the yes');
      await until(() => devices().master.isNotEmpty, 'the master');
      expect(devices().nameOf(devices().master), 'Mac mini');
      expect(devices().state.where((d) => d.isOpen), hasLength(1));
      await devices().allow('mac', viewOnly: true);
      await until(() => devices().find('mac')!.viewOnly, 'only looking');
      await devices().leave();
      await until(() => devices().master.isEmpty, 'alone again');
    });

    test('the master takes this computer out', () async {
      await start('member');
      await until(() => devices().master.isNotEmpty, 'the master');
      final said = <String>[], sub = deps.read<SettingsCubit>().troubles.stream.listen(said.add);
      demo.group('removed');
      await until(() => devices().master.isEmpty && said.isNotEmpty, 'out');
      expect(said.single, 'This Mac was removed from its group');
      await sub.cancel();
    });
  });
}
