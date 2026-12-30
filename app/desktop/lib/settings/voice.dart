import 'dart:async';

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../kit/kit.dart';
import '../state/settings.dart';
import '../state/tools.dart';
import '../state/window.dart';
import 'parts.dart';

abstract final class VoiceSettings {
  static const on = Setting<bool>('voice.on', true, keep: true);
  static const language = Setting<int>('voice.language', 0, keep: true);
}

class VoiceSection extends StatefulWidget {
  const VoiceSection({super.key});

  @override
  State<VoiceSection> createState() => _VoiceSectionState();
}

class _VoiceSectionState extends State<VoiceSection> {
  @override
  void initState() {
    super.initState();
    unawaited(context.read<VoiceCubit>().check().then((_) {}, onError: (_) {}));
  }

  @override
  Widget build(BuildContext context) {
    final settings = context.watch<SettingsCubit>(), voice = context.watch<VoiceCubit>(), now = voice.state;
    final window = context.window;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        const SetSwitch('Hold right Option to talk', VoiceSettings.on),
        SetRow(
          'Speech engine (whisper.cpp)',
          value: now.installing ? 'Installing…' : (now.engine ? 'Installed' : null),
          children: [
            if (now.installing)
              Btn('Stop', small: true, onTap: voice.stopInstall)
            else if (!now.engine)
              Btn('Install', small: true, onTap: () => window.did(voice.install()))
            else if (voice.removes)
              Btn('Uninstall', small: true, onTap: voice.removeEngine),
          ],
        ),
        SetRow(
          'Model',
          value: now.loading
              ? '${now.done} / ${now.total} MB'
              : (now.model.isEmpty ? null : '${now.model} · ${now.total} MB'),
          children: [
            if (now.loading) ...[
              SizedBox(width: 120, child: Bar(now.done / now.total)),
              Btn('Stop', small: true, onTap: voice.stopDownload),
            ] else if (now.model.isEmpty)
              Btn('Download (${now.total} MB)', small: true, onTap: () => window.did(voice.download()))
            else if (voice.removes)
              Btn('Remove', small: true, onTap: voice.removeModel),
          ],
        ),
        SetRow(
          'Language',
          children: [
            Seg(
              name: 'Language',
              items: const [SegItem('Auto'), SegItem('Indonesian'), SegItem('English')],
              index: settings.get(VoiceSettings.language),
              onPick: (i) => settings.set(VoiceSettings.language, i),
            ),
          ],
        ),
        SetRow(
          'Engine and models',
          children: [Btn('Refresh', small: true, onTap: () => window.did(voice.check(), 'Checked just now'))],
        ),
      ],
    );
  }
}
