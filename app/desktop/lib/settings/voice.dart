import 'dart:async';

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../kit/kit.dart';
import '../state/settings.dart';
import '../state/window.dart';
import 'parts.dart';

abstract final class VoiceSettings {
  static const on = Setting<bool>('voice.on', true, keep: true);
  static const engine = Setting<bool>('voice.engine', true, keep: true);

  /// MB of 574.
  static const model = Setting<int>('voice.model', 574, keep: true);
  static const language = Setting<int>('voice.language', 0, keep: true);
}

class VoiceSection extends StatefulWidget {
  const VoiceSection({super.key});

  @override
  State<VoiceSection> createState() => _VoiceSectionState();
}

class _VoiceSectionState extends State<VoiceSection> {
  Timer? _installing, _loading;

  @override
  void dispose() {
    _installing?.cancel();
    _loading?.cancel();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final settings = context.watch<SettingsCubit>();
    final engine = settings.get(VoiceSettings.engine), model = settings.get(VoiceSettings.model);
    void set<T extends Object>(Setting<T> s, T v) => settings.set(s, v);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        const SetSwitch('Hold right Option to talk', VoiceSettings.on),
        SetRow(
          'Speech engine (whisper.cpp)',
          value: engine ? 'Installed' : (_installing != null ? 'Installing…' : null),
          children: [
            if (_installing != null)
              Btn(
                'Stop',
                small: true,
                onTap: () => setState(() {
                  _installing?.cancel();
                  _installing = null;
                }),
              )
            else
              Btn(
                engine ? 'Uninstall' : 'Install',
                small: true,
                onTap: engine
                    ? () => set(VoiceSettings.engine, false)
                    : () => setState(
                        () => _installing = Timer(const Duration(milliseconds: 1500), () {
                          set(VoiceSettings.engine, true);
                          setState(() => _installing = null);
                        }),
                      ),
              ),
          ],
        ),
        SetRow(
          'Model',
          value: model == 574 ? 'large-v3-turbo · 574 MB' : (_loading == null ? null : '$model / 574 MB'),
          children: [
            if (_loading != null) ...[
              SizedBox(width: 120, child: Bar(model / 574)),
              Btn(
                'Stop',
                small: true,
                onTap: () => setState(() {
                  _loading?.cancel();
                  _loading = null;
                  set(VoiceSettings.model, 0);
                }),
              ),
            ] else if (model == 574)
              Btn('Remove', small: true, onTap: () => set(VoiceSettings.model, 0))
            else
              Btn(
                'Download (574 MB)',
                small: true,
                onTap: () => setState(
                  () => _loading = Timer.periodic(const Duration(milliseconds: 200), (t) {
                    final now = (settings.get(VoiceSettings.model) + 82).clamp(0, 574);
                    set(VoiceSettings.model, now);
                    if (now == 574) {
                      t.cancel();
                      setState(() => _loading = null);
                    }
                  }),
                ),
              ),
          ],
        ),
        SetRow(
          'Language',
          children: [
            Seg(
              name: 'Language',
              items: const [SegItem('Auto'), SegItem('Indonesian'), SegItem('English')],
              index: settings.get(VoiceSettings.language),
              onPick: (i) => set(VoiceSettings.language, i),
            ),
          ],
        ),
        SetRow(
          'Engine and models',
          children: [Btn('Refresh', small: true, onTap: () => context.window.toast('Checked just now'))],
        ),
      ],
    );
  }
}
