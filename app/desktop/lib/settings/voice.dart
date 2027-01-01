import 'dart:async';

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../kit/kit.dart';
import '../state/settings.dart';
import '../state/tools.dart';
import '../state/window.dart';
import '../voice/voice.dart' show VoiceSettings;
import 'parts.dart';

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
        const SetSwitch('Hold right Option to talk', VoiceSettings.on, note: 'Or tap it, and tap again to stop'),
        SetRow(
          'Speech engine (whisper.cpp)',
          value: now.installing
              ? 'Installing…'
              : now.removing
              ? 'Removing…'
              : (now.engine ? 'Installed' : null),
          children: [
            if (now.installing)
              Btn('Stop', small: true, onTap: voice.stopInstall)
            else if (!now.engine)
              Btn('Install', small: true, onTap: () => window.did(voice.install()))
            else
              Btn('Uninstall', small: true, onTap: now.removing ? null : () => window.did(voice.removeEngine())),
          ],
        ),
        SetRow(
          'Model',
          value: now.loading
              ? '${now.done} / ${now.total} MB'
              : (now.model.isEmpty
                    ? null
                    : now.model == Voice.offered
                    ? '${now.model} · ${now.total} MB'
                    : now.model),
          children: [
            if (now.loading) ...[
              SizedBox(width: 120, child: Bar(now.done / now.total, color: context.accent.main)),
              Btn('Stop', small: true, onTap: voice.stopDownload),
            ] else if (now.model.isEmpty)
              Btn('Download (${now.total} MB)', small: true, onTap: () => window.did(voice.download()))
            else
              Btn('Remove', small: true, onTap: () => window.did(voice.removeModel())),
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
