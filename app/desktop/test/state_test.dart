// Panes, tabs, terminals, files and sessions, without widgets.

import 'package:flutter/widgets.dart' show Axis;
import 'package:flutter_test/flutter_test.dart';
import 'package:playdown_desktop/data/models.dart';
import 'package:playdown_desktop/data/sample/engine.dart';
import 'package:playdown_desktop/sessions/next.dart';
import 'package:playdown_desktop/shell/app.dart';
import 'package:playdown_desktop/state/commands.dart';
import 'package:playdown_desktop/state/files.dart';
import 'package:playdown_desktop/state/panes.dart';
import 'package:playdown_desktop/state/terminals.dart';
import 'package:playdown_desktop/state/windows.dart';
import 'package:playdown_desktop/state/work.dart';
import 'package:playdown_mobile/app/di/di.dart';

import 'support/harness.dart';

const a = FileTab('a'), b = FileTab('b'), c = FileTab('c');

String draw(PaneNode n) => switch (n) {
  PaneLeaf(:final tabs, :final active) =>
    '[${tabs.map((t) => '${(t as FileTab).path}${t == active ? '*' : ''}').join(' ')}]',
  PaneSplit(:final axis, :final children) => '${axis == Axis.horizontal ? 'H' : 'V'}(${children.map(draw).join(' ')})',
};

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  group('panes', () {
    final p = Panes.of(const [a, b]);

    test('open, close', () {
      expect(draw(p.open(c).root), '[a c* b]');
      expect(draw(p.open(b).root), '[a b*]');
      expect(draw(p.close(1, a).root), '[b*]');
      expect(draw(p.close(1, a).close(1, b).root), '[]');
    });

    test('split and join in the same direction', () {
      final right = p.split(1, c, DropSide.right);
      expect(draw(right.root), 'H([a* b] [c*])');
      expect(right.focusedLeaf.active, c);
      final three = right.split(right.focused, a, DropSide.right);
      expect(draw(three.root), 'H([a* b] [c*] [a*])');
      expect((three.root as PaneSplit).weights, [1 / 3, 1 / 3, 1 / 3]);
      final down = right.split(1, c, DropSide.up);
      expect(draw(down.root), 'H(V([c*] [a* b]) [c*])');
      expect(draw(down.close(down.focused, c).root), 'H([a* b] [c*])');
    });

    test('move a tab', () {
      final two = p.split(1, c, DropSide.right), right = two.focused;
      expect(draw(two.moveTab(a, 1, right, DropSide.centre).root), 'H([b*] [c a*])');
      expect(draw(two.moveTab(a, 1, 1, DropSide.centre, index: 2).root), 'H([b a*] [c*])');
      expect(draw(two.moveTab(c, right, 1, DropSide.down).root), 'V([a* b] [c*])');
      expect(draw(p.moveTab(b, 1, 1, DropSide.right).root), 'H([a*] [b*])');
      expect(draw(Panes.of(const [a]).moveTab(a, 1, 1, DropSide.right).root), '[a*]');
      expect(two.moveTab(a, 1, right, DropSide.down).focusedLeaf.active, a);
    });

    test('a split makes all in that row or column of one size', () {
      List<double> sizes(PaneNode n) => (n as PaneSplit).weights;
      for (final (side, across) in const [
        (DropSide.right, DropSide.down),
        (DropSide.left, DropSide.up),
        (DropSide.down, DropSide.right),
        (DropSide.up, DropSide.left),
      ]) {
        final two = p.split(1, c, side);
        expect(sizes(two.root), [1 / 2, 1 / 2]);
        // Also after a divider was moved, and whichever pane is split.
        final moved = two.resize(two.root.id, 0, .2);
        for (final l in moved.leaves) {
          final three = moved.split(l.id, c, side);
          expect(three.leaves, hasLength(3));
          expect(sizes(three.root), everyElement(closeTo(1 / 3, 1e-9)));
          expect(sizes(three.split(three.focused, c, side).root), everyElement(closeTo(1 / 4, 1e-9)));
        }
        // The other way only that pane is divided.
        final crossed = moved.split(moved.focused, c, across), root = crossed.root as PaneSplit;
        expect(root.weights, (moved.root as PaneSplit).weights);
        expect(sizes(root.children.whereType<PaneSplit>().single), [1 / 2, 1 / 2]);
      }
    });

    test('sizes stay within the limits', () {
      final two = p.split(1, c, DropSide.right), id = two.root.id;
      expect((two.resize(id, 0, .2).root as PaneSplit).weights, [.7, .3]);
      final far = (two.resize(id, 0, 5, min: .1).root as PaneSplit).weights;
      expect(far[0], closeTo(.9, 1e-9));
    });
  });

  group('the app', () {
    late Deps deps;
    late WindowCubit w;

    setUp(() {
      deps = desktopDeps();
      w = deps.read<WindowCubit>(deps.read<WindowsCubit>().openWork(webApp));
    });
    tearDown(() => deps.close());

    test('opens as in the design', () async {
      await pumpEventQueue();
      expect(w.state.panes.leaves.map((l) => l.tabs.length), [2, 2]);
      expect(w.state.session, wave);
      expect(w.state.file, 'src/api/paging.ts');
      expect(w.state.bench.dock, ['dev', 'zsh']);
      expect(deps.read<FilesCubit>().of(webApp).children().map((e) => e.name), [
        '.claude', 'docs', 'public', 'src', 'tests', //
        '.env.example', '.gitignore', 'index.html', 'package.json', 'pnpm-lock.yaml', 'README.md', 'tsconfig.json',
      ]);
    });

    test('a renamed file keeps its tab, a deleted one loses it', () {
      final files = deps.read<FilesCubit>();
      expect(files.move(webApp, 'src/api', 'src/net'), isTrue);
      expect(w.state.panes.leaves.last.active, const FileTab('src/net/paging.ts'));
      expect(files.of(webApp).isUnsaved('src/net/paging.ts'), isTrue);
      files.delete(webApp, 'src/net');
      expect(w.state.panes.leaves.last.tabs, const [FileTab('docs/plan.md')]);
      expect(files.move(webApp, 'docs/plan.md', 'docs/wave-1.md'), isFalse);
    });

    test('typing back to the saved text is nothing to save', () {
      final files = deps.read<FilesCubit>();
      files.edit(webApp, 'README.md', 'x');
      expect(files.of(webApp).isUnsaved('README.md'), isTrue);
      files.edit(webApp, 'README.md', files.of(webApp).saved['README.md']!);
      expect(files.of(webApp).isUnsaved('README.md'), isFalse);
    });

    test('a terminal moves to a pane and back; closing it closes its tab', () async {
      w.dropOnPane(const TerminalTab('zsh'), null, 1, DropSide.down);
      expect(w.state.bench.dock, ['dev']);
      expect(w.state.panes.leaves.length, 3);
      w.showTerminal('zsh');
      expect(w.state.tab, const TerminalTab('zsh'));
      w.dropOnDock(const TerminalTab('zsh'), w.state.panes.focused, 0);
      expect(w.state.bench.dock, ['zsh', 'dev']);
      expect(w.state.panes.leaves.length, 2);
      w.closeTerminal('zsh');
      w.closeTerminal('dev');
      await pumpEventQueue();
      expect(w.state.bench.dock, isEmpty);
      expect(w.state.dock, isFalse);
      w.toggleDock();
      await pumpEventQueue();
      expect(w.state.dock, isTrue);
      expect(w.state.bench.dock.length, 1);
    });

    test('a split shows another chat: one that cannot be seen, else a new one', () async {
      final sessions = deps.read<SessionsCubit>(), before = sessions.state.length;
      List<List<PaneTab>> tabs() => [for (final l in w.state.panes.leaves) l.tabs];
      final files = tabs().last;
      await w.split(DropSide.right);
      expect(tabs(), [
        const [ChatTab(wave)],
        const [ChatTab(fixPaging)],
        files,
      ]);
      expect(w.state.tab, const ChatTab(fixPaging));
      expect(sessions.state.length, before);
      // Nothing is left that cannot be seen. A double click is one.
      await Future.wait([w.split(DropSide.down), w.split(DropSide.down)]);
      expect(sessions.state.length, before + 1);
      final fresh = (w.state.tab! as ChatTab).session;
      expect([wave, fixPaging], isNot(contains(fresh)));
      expect(sessions.find(fresh)!.place, webApp);
      expect(tabs(), [
        const [ChatTab(wave)],
        const [ChatTab(fixPaging)],
        [ChatTab(fresh)],
        files,
      ]);
      // The button of a pane that has not the focus.
      await w.split(DropSide.right, pane: w.state.panes.leaves.first.id);
      expect(sessions.state.length, before + 2);
      expect(w.state.panes.allTabs.whereType<ChatTab>().toSet(), hasLength(4));
      expect(tabs()[1], [w.state.tab]);
    });

    test('a split of a terminal is a new one, which is not in the dock; a file is in both', () async {
      final terms = deps.read<TerminalsCubit>(), before = terms.state.length;
      w.dropOnPane(const TerminalTab('zsh'), null, 1, DropSide.down);
      await w.split(DropSide.right);
      await pumpEventQueue();
      expect(terms.state.length, before + 1);
      final fresh = (w.state.tab! as TerminalTab).id;
      expect(terms.find(fresh)!.place, webApp);
      expect(w.state.panes.leafWith(const TerminalTab('zsh')), isNotNull);
      expect(w.state.bench.dock, ['dev']);
      expect(w.state.bench.dockActive, 'dev');
      expect(w.state.dock, isTrue);
      const plan = FileTab('docs/plan.md');
      w.openTab(plan);
      await w.split(DropSide.down);
      expect(w.state.panes.allTabs.where((t) => t == plan), hasLength(2));
    });

    test('a new session of a split stays in its folder when another one is opened meanwhile', () async {
      w.panes((_) => Panes.of(const [ChatTab(wave)]));
      final split = w.split(DropSide.right);
      w.openPlace(docsSite);
      final there = w.state.panes;
      await split;
      expect(w.state.panes, same(there));
      w.openPlace(webApp);
      expect(w.state.panes.allTabs.toSet(), hasLength(2));
      expect(w.state.panes.leaves, hasLength(2));
    });

    test('the shell answers', () {
      final terms = deps.read<TerminalsCubit>();
      String text(String id) => terms.screen(id)!.buffer.lines.toList().map((l) => l.getText().trimRight()).join('\n');
      terms.screen('zsh')!.textInput('echo hello');
      terms.screen('zsh')!.textInput('\r');
      expect(
        text('zsh'),
        contains(
          r'web-app main $ echo hello'
          '\nhello',
        ),
      );
      terms.interrupt('dev');
      expect(terms.find('dev')!.running, isFalse);
      expect(text('dev'), contains('^C'));
    });

    test('an ended session loses its tab, and the window goes to the folder of another', () async {
      deps.read<SessionsCubit>().end(wave);
      await pumpEventQueue();
      expect(w.state.panes.leaves.first.tabs, const [ChatTab(fixPaging)]);
      w.openSession(intro);
      expect(w.state.place, docsSite);
      expect(w.state.tab, const ChatTab(intro));
      w.openPlace(webApp);
      expect(w.state.panes.leaves.first.tabs, const [ChatTab(fixPaging)]);
      w.openSession(pnpmDev);
      expect(w.state.bench.dockActive, 'dev');
    });

    test('the next session is in any folder, and each has its turn', () async {
      const all = <(Place, PaneTab)>[
        (webApp, ChatTab(wave)),
        (webApp, ChatTab(fixPaging)),
        (webApp, TerminalTab('dev')),
        (webApp, TerminalTab('zsh')),
        (apiMac, ChatTab(rateTests)),
        (apiMac, ChatTab(seed)),
        (apiMac, TerminalTab('api')),
        (docsSite, ChatTab(intro)),
        (apiMini, ChatTab(migrate)),
        (apiMini, ChatTab(evals)),
      ];
      final c = CommandContext(deps, w.id);
      expect(sessionsInOrder(c), all);
      final run = deps.read<Commands>().run;
      w.openTab(const ChatTab(fixPaging));
      run('session.previous', c);
      expect((w.state.place, w.state.tab), all.first);
      run('session.previous', c);
      expect((w.state.place, w.state.tab), all.last);
      run('session.next', c);
      expect((w.state.place, w.state.tab), all.first);
      // From the page of all sessions too.
      w
        ..openSession(seed)
        ..show(MainView.sessions);
      run('session.previous', c);
      expect((w.state.place, w.state.tab, w.state.view), (apiMac, const ChatTab(rateTests), MainView.work));
      // Only a file is seen: the first one of this folder.
      w
        ..openPlace(webApp)
        ..panes((_) => Panes.of(const [FileTab('README.md'), ChatTab(wave)]))
        ..toggleDock();
      expect(w.state.dock, isFalse);
      run('session.next', c);
      expect(w.state.tab, const ChatTab(wave));
      // The folder of another window stays there.
      deps.read<WindowsCubit>().openWork(apiMac);
      expect(sessionsInOrder(c).map((s) => s.$1).toSet(), {webApp, docsSite, apiMini});
    });

    test('an agent asks, is answered, works and is done', () async {
      final sessions = deps.read<SessionsCubit>();
      expect(sessions.send(wave, 'hello'), isFalse);
      sessions.answer(wave, allow: false);
      expect(sessions.find(wave)!.state, SessionState.done);
      final ref = await sessions.start(place: webApp, prompt: 'Add rows');
      expect(sessions.find(ref)!.state, SessionState.work);
      sessions.stop(ref);
      expect(sessions.find(ref)!.now, 'Stopped');
      expect(SampleEngine.thinking, greaterThan(Duration.zero));
    });

    test('every shortcut is used once, and every command runs', () async {
      final all = deps.read<Commands>();
      final keys = [
        for (final c in all.all)
          if (c.shortcut != null) keysLabel(c.shortcut),
      ];
      expect(keys.toSet().length, keys.length);
      expect(keysLabel(all.find('window.new')!.shortcut), '⇧⌘N');
      for (final c in all.all.toList()) {
        if (c.id == 'app.quit' || c.id.startsWith('window.close')) continue;
        all.run(c.id, CommandContext(deps, w.id));
        await pumpEventQueue();
      }
    });
  });
}
