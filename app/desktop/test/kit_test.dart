// Every control of the kit on one picture, in the three themes.

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:playdown_desktop/data/models.dart';
import 'package:playdown_desktop/kit/file_icon_shapes.dart';
import 'package:playdown_desktop/kit/kit.dart';

import 'support/harness.dart';

void main() {
  test('every file has an icon that is there', () {
    for (final (name, icon) in [
      ('src/api/paging.ts', 'typescript'),
      ('paging.test.ts', 'test-ts'),
      ('types.d.ts', 'typescript-def'),
      ('App.tsx', 'react_ts'),
      ('tsconfig.app.json', 'tsconfig'),
      ('vite.config.ts', 'vite'),
      ('app.config.ts', 'typescript'),
      ('package.json', 'nodejs'),
      ('pnpm-lock.yaml', 'pnpm'),
      ('.github/workflows/ci.yml', 'github-actions-workflow'),
      ('.gitignore', 'git'),
      ('.env.example', 'settings'),
      ('Dockerfile', 'docker'),
      ('README.md', 'readme'),
      ('LICENSE', 'license'),
      ('licenses.ts', 'typescript'),
      ('CLAUDE.md', 'claude'),
      ('main.go', 'go'),
      ('no-ending', 'file'),
      ('', 'file'),
    ]) {
      expect(fileIcon(name), icon, reason: name);
    }
    expect(fileIconNames.where((n) => !fileIconShapes.containsKey(n)), isEmpty);
  });

  testWindow('all file icons', (t) async {
    final app = await pumpPiece(
      t,
      size: const Size(900, 560),
      Wrap(
        spacing: 14,
        runSpacing: 14,
        children: [
          for (final name in fileIconShapes.keys)
            SizedBox(
              width: 76,
              child: Column(
                children: [
                  CustomPaint(size: const Size.square(28), painter: FileIconPainter(name)),
                  Text(name, style: Tx.tiny, maxLines: 1),
                ],
              ),
            ),
        ],
      ),
    );
    await app.shot('file-icons', scale: 1.5);
  });

  for (final t in [ThemePick.dark, ThemePick.dimmed, ThemePick.light]) {
    testWindow('the kit, ${t.name}', (tester) async {
      final app = await pumpPiece(tester, const Gallery(), size: const Size(900, 720), theme: t, fill: true);
      await app.shot('kit-${t.name}', scale: 2);
    });
  }

  testWindow('a menu works with the keyboard', (tester) async {
    var picked = '';
    final app = await pumpPiece(
      tester,
      Builder(
        builder: (context) => Btn(
          'Open',
          onTap: () => showMenuUnder(context, [
            MenuItem('One', onTap: () => picked = 'one'),
            const MenuItem('Off'),
            const MenuLine(),
            MenuItem('More', children: [MenuItem('Two', onTap: () => picked = 'two')]),
          ]),
        ),
      ),
    );
    await tester.tap(find.text('Open'));
    await app.settle();
    await tester.sendKeyEvent(LogicalKeyboardKey.arrowDown);
    await tester.sendKeyEvent(LogicalKeyboardKey.arrowDown);
    await tester.sendKeyEvent(LogicalKeyboardKey.arrowRight);
    await app.settle();
    await app.shot('kit-menu');
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await app.settle();
    expect(picked, 'two');
    expect(find.text('One'), findsNothing);
  });

  testWindow('a question is answered', (tester) async {
    // In a whole window: there the popup layer is.
    final app = await pumpWindow(tester);
    final answer = askFirst(app.window, title: 'Delete plan.md?', yes: 'Delete', danger: true);
    await app.settle();
    await app.shot('kit-question');
    await tester.tap(find.text('Delete'));
    await app.settle();
    expect(await answer, isTrue);
    final again = askText(app.window, title: 'Rename', text: 'plan.md');
    await app.settle();
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await app.settle();
    expect(await again, isNull);
  });
}

class Gallery extends StatelessWidget {
  const Gallery({super.key});

  static void _no() {}

  @override
  Widget build(BuildContext context) => Padding(
    padding: const EdgeInsets.all(20),
    child: Row(
      crossAxisAlignment: CrossAxisAlignment.start,
      spacing: 24,
      children: [
        Expanded(
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            spacing: 14,
            children: [
              Row(
                spacing: 8,
                children: [
                  const Btn('Allow', onTap: _no, kind: BtnKind.primary),
                  const Btn('Cancel', onTap: _no),
                  const Btn('End session', onTap: _no, kind: BtnKind.danger),
                  const Btn('Details', onTap: _no, kind: BtnKind.flat),
                  const Btn('Off', onTap: null),
                ],
              ),
              const Row(
                spacing: 8,
                children: [
                  Btn('Allow', onTap: _no, kind: BtnKind.primary, small: true),
                  Btn('Deny', onTap: _no, small: true),
                  Btn('New agent', onTap: _no, icon: Ic.plus, keys: '⌘N'),
                  Kbd('⌘K'),
                ],
              ),
              Row(
                spacing: 12,
                children: [
                  Seg(
                    items: const [SegItem('Work'), SegItem('Sessions'), SegItem('Devices')],
                    index: 1,
                    onPick: (_) {},
                  ),
                  Seg(items: const [SegItem('Chat'), SegItem('Terminal')], index: 0, small: true, onPick: (_) {}),
                ],
              ),
              Row(
                spacing: 12,
                children: [
                  Switcher(on: true, onChanged: (_) {}, name: 'On'),
                  Switcher(on: false, onChanged: (_) {}, name: 'Off'),
                  const StepperBox(text: '12 px', name: 'Size', onLess: _no, onMore: _no),
                ],
              ),
              const Row(
                children: [
                  ToolBtn('Annotate', Ic.addcomment, onTap: _no),
                  ToolBtn('Find', Ic.search, onTap: _no, on: true),
                  ToolBtn('Outline', Ic.list, onTap: _no),
                  IconBtn(Ic.newfile, 'New file', onTap: _no),
                  IconBtn(Ic.newfolder, 'New folder', onTap: _no, on: true),
                ],
              ),
              const Field(hint: 'Link or address'),
              const Field.filter(hint: 'Filter files'),
              SelectField(
                value: 1,
                name: 'Model',
                width: 180,
                choices: const [(1, 'Opus 5.5 · High'), (2, 'Haiku 5.5')],
                onPick: (_) {},
              ),
              Row(spacing: 10, children: [for (final s in SessionState.values) StateGlyph(s), StateGlyph.on()]),
              Row(
                spacing: 8,
                children: [
                  for (final f in ['a.ts', 'a.md', 'a.json', '.gitignore', 'a.png', '.env', 'a']) FileIcon(f),
                ],
              ),
              Row(
                spacing: 8,
                children: [
                  for (final f in ['x', 'docs', 'public', 'src', 'components', 'tests']) FolderIcon(f),
                ],
              ),
              const TipBox('Split right', keys: r'⌘\'),
              const ToastView(Toast('Path copied')),
              const ToastView(Toast('Couldn’t save paging.ts: permission denied', bad: true)),
            ],
          ),
        ),
        SizedBox(
          width: 272,
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.stretch,
            children: [
              const BlockTitle('Sessions in other folders', link: 'All 8', onLink: _no),
              const SectionLabel('Needs you', count: 1),
              SessionCard(sampleSessions[1], onTap: _no),
              const SectionLabel('Working', count: 2),
              SessionCard(sampleSessions[4], onTap: _no),
              SessionCard(sampleSessions[5], onTap: _no, selected: true),
              const SizedBox(height: 16),
              const BlockTitle('Limits', note: 'Max plan'),
              const SizedBox(height: 8),
              const Bar(.39),
              const SizedBox(height: 8),
              const Bar(.08, low: true),
              const SizedBox(height: 16),
              Sparkline(sampleLoads['mac']!.cpuTrend),
              const SizedBox(height: 16),
              const MenuPanel(
                current: 0,
                items: [
                  MenuItem('Close', keys: '⌘W', onTap: _no),
                  MenuItem('Close others', keys: '⌥⌘W', onTap: _no),
                  MenuLine(),
                  MenuItem('Off'),
                  MenuItem('End session', danger: true, onTap: _no),
                ],
              ),
            ],
          ),
        ),
      ],
    ),
  );
}
