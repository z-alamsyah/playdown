import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../dialogs/dialogs.dart';
import '../data/caps.dart';
import '../kit/kit.dart';
import '../state/settings.dart';
import '../state/window.dart';
import '../state/windows.dart';
import '../state/work.dart';
import 'parts.dart';

/// Settings of the general section that nothing outside it reads yet.
abstract final class GeneralSettings {
  /// Index in [windowColours], of one window.
  static Setting<int> colourOf(String windowId) => WindowsCubit.colourOf(windowId);
  static const filesRight = Setting<bool>('window.filesRight', false, keep: true);
  static const notifyAsk = Setting<bool>('notify.ask', true, keep: true);
  static const notifyDone = Setting<bool>('notify.done', true, keep: true);
  static const notifyTerminal = Setting<bool>('notify.terminal', false, keep: true);
  static const newWindow = Setting<String>('window.new', 'picker', keep: true);
  static const atLogin = Setting<bool>('engine.atLogin', false, keep: true);
}

const windowColours = [
  ('Blue', Color(0xFF58A6FF)),
  ('Orange', Color(0xFFDB8543)),
  ('Green', Color(0xFF3FB950)),
  ('Red', Color(0xFFF85149)),
  ('Grey', Color(0xFF8D96A0)),
];

class GeneralSection extends StatelessWidget {
  const GeneralSection({super.key});

  static const _autoNote =
      'Follows the clock: dark 18:00–06:00, dimmed 06:01–10:00 and 15:01–17:59, light 10:01–15:00. Right now: ';

  @override
  Widget build(BuildContext context) {
    final settings = context.watch<SettingsCubit>(), theme = settings.get(Settings.theme);
    final windows = context.watch<WindowsCubit>().state.work, deps = context.deps;
    final zoom = settings.get(Settings.zoom), front = context.read<WindowsCubit>().frontWork ?? '';
    final picked = GeneralSettings.colourOf(front);
    final dock = windows.isEmpty
        ? DockSide.bottom
        : context.select((WindowCubit c) => c.state.dockSide, windows.first.id);
    final engine = context.watch<EngineCubit>();
    final sessions = context.select((SessionsCubit c) => c.state.where((s) => s.ref.node == 'mac').length);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        const SetGroup('Appearance', first: true),
        SetRow(
          'Theme',
          note: theme == ThemePick.auto ? '$_autoNote${Ink.theme.name}.' : null,
          children: [
            Seg(
              name: 'Theme',
              items: const [SegItem('Auto'), SegItem('Dark'), SegItem('Dimmed'), SegItem('Light')],
              index: theme.index,
              onPick: (i) => settings.set(Settings.theme, ThemePick.values[i]),
            ),
          ],
        ),
        SetRow(
          'Colour of this window',
          children: [
            Row(
              spacing: 4,
              children: [
                for (final (i, (name, colour)) in windowColours.indexed)
                  _Swatch(name, colour, on: settings.get(picked) == i, onTap: () => settings.set(picked, i)),
              ],
            ),
          ],
        ),
        SetRow(
          'Zoom',
          children: [
            StepperBox(
              name: 'Zoom',
              text: '${(zoom * 100).round()}%',
              onLess: zoom <= .7 ? null : () => settings.zoomBy(-.1),
              onMore: zoom >= 1.6 ? null : () => settings.zoomBy(.1),
            ),
          ],
        ),
        if (context.can(Cap.files))
          SetRow(
            'Files column',
            children: [
              Seg(
                name: 'Files column',
                items: const [SegItem('Left'), SegItem('Right')],
                index: settings.get(GeneralSettings.filesRight) ? 1 : 0,
                onPick: (i) => settings.set(GeneralSettings.filesRight, i == 1),
              ),
            ],
          ),
        SetRow(
          'Terminal dock',
          children: [
            Seg(
              name: 'Terminal dock',
              items: const [SegItem('Bottom'), SegItem('Right')],
              index: dock == DockSide.right ? 1 : 0,
              onPick: (i) {
                for (final w in windows) {
                  deps.read<WindowCubit>(w.id).dockAt(i == 1 ? DockSide.right : DockSide.bottom);
                }
              },
            ),
          ],
        ),
        const SetGroup('While agents work'),
        if (context.can(Cap.awake))
          SetRow(
            'Keep this Mac awake',
            children: [
              Switcher(
                name: 'Keep this Mac awake',
                on: settings.get(Settings.awake) != AwakePick.off,
                onChanged: (on) => settings.set(Settings.awake, on ? AwakePick.working : AwakePick.off),
              ),
            ],
          ),
        const SetSwitch('Notify when an agent needs you', GeneralSettings.notifyAsk),
        const SetSwitch('Notify when an agent finishes', GeneralSettings.notifyDone),
        const SetSwitch('Notify when a terminal exits', GeneralSettings.notifyTerminal),
        const SetGroup('Windows'),
        SetRow(
          'A new window opens',
          children: [
            SelectField<String>(
              name: 'A new window opens',
              width: 150,
              value: settings.get(GeneralSettings.newWindow),
              choices: const [('picker', 'The folder picker'), ('last', 'The last folder')],
              onPick: (v) => settings.set(GeneralSettings.newWindow, v),
            ),
          ],
        ),
        const SetGroup('Engine'),
        if (engine.state == EngineState.stopped)
          SetRow(
            'State',
            value: 'Stopped',
            children: [Btn('Start', small: true, onTap: () => startEngine(deps))],
          )
        else
          SetRow(
            'State',
            children: [
              if (engine.state == EngineState.starting)
                Text('Starting…', style: ui(12, color: Ink.muted))
              else ...[
                const StateGlyph.on(),
                Text('Running', style: Tx.row),
                Text('· ${context.read<EngineCubit>().about} · $sessions sessions', style: ui(12, color: Ink.muted)),
                Btn('Stop', small: true, kind: BtnKind.danger, onTap: () => stopEngine(deps, context.window)),
              ],
            ],
          ),
        SetRow(
          'Keep running after quitting',
          children: [
            Switcher(
              name: 'Keep running after quitting',
              on: settings.get(QuitSettings.background),
              onChanged: (on) async {
                if (!on &&
                    !await askFirst(
                      context.window,
                      title: 'Turn off?',
                      text: 'Quitting Playdown then stops your sessions, and phones lose their connection.',
                      yes: 'Turn off',
                    )) {
                  return;
                }
                settings.set(QuitSettings.background, on);
              },
            ),
          ],
        ),
        if (!settings.get(QuitSettings.background))
          SetRow(
            'Quitting while agents work',
            children: [
              SelectField<QuitPick>(
                name: 'Quitting while agents work',
                width: 150,
                value: settings.get(QuitSettings.pick),
                choices: [for (final p in QuitPick.values) (p, p.label)],
                onPick: (v) => settings.set(QuitSettings.pick, v),
              ),
            ],
          ),
        const SetSwitch('Start at login', GeneralSettings.atLogin),
        if (context.can(Cap.load))
          SetRow(
            'CPU and memory history',
            value: '7 days kept',
            children: [
              Btn(
                'Clear',
                small: true,
                onTap: () => context.window.did(context.read<LoadsCubit>().clearHistory(), 'History cleared'),
              ),
            ],
          ),
      ],
    );
  }
}

class _Swatch extends StatelessWidget {
  const _Swatch(this.name, this.colour, {required this.on, required this.onTap});

  final String name;
  final Color colour;
  final bool on;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) => Tap(
    onTap: onTap,
    label: name,
    tip: name,
    selected: on,
    radius: 11,
    builder: (_, _) => Container(
      width: 24,
      height: 24,
      padding: const EdgeInsets.all(3),
      decoration: BoxDecoration(
        shape: BoxShape.circle,
        border: Border.all(color: on ? PdColors.text : const Color(0x00000000), width: 1.5),
      ),
      child: DecoratedBox(
        decoration: BoxDecoration(shape: BoxShape.circle, color: colour),
      ),
    ),
  );
}
