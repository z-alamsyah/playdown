// 'Telegram messages': the bot that sends them and the chat that gets them.

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../kit/kit.dart';
import '../state/settings.dart';
import '../state/window.dart';
import 'device_state.dart';

void setUpTelegram(WindowCubit window) =>
    window.open(Popup('telegram', dim: true, stays: true, (_) => const _Telegram()));

class _Telegram extends StatefulWidget {
  const _Telegram();

  @override
  State<_Telegram> createState() => _TelegramState();
}

class _TelegramState extends State<_Telegram> {
  final _token = TextEditingController();
  late final _chat = TextEditingController(text: context.read<SettingsCubit>().get(DeviceSettings.telegram));

  /// There is a bot already; its token is never shown again.
  late final _has = context.read<SettingsCubit>().get(DeviceSettings.telegramToken).isNotEmpty;

  @override
  void dispose() {
    _token.dispose();
    _chat.dispose();
    super.dispose();
  }

  /// Without a chat the bot answers whoever writes to it with the ID of theirs.
  bool get _ok {
    final token = _token.text.trim(), chat = _chat.text.trim();
    return (token.isEmpty ? _has : RegExp(r'^\d+:[\w-]+$').hasMatch(token)) &&
        (chat.isEmpty || RegExp(r'^-?\d+$').hasMatch(chat));
  }

  void _save() {
    if (!_ok) return;
    final window = context.window, token = _token.text.trim(), settings = context.read<SettingsCubit>();
    // The chat first (contract, K6.6).
    settings.set(DeviceSettings.telegram, _chat.text.trim());
    if (token.isNotEmpty) settings.set(DeviceSettings.telegramToken, token);
    // The row says how it goes.
    window.closePopup();
  }

  @override
  Widget build(BuildContext context) => DialogFrame(
    title: 'Telegram messages',
    actions: [
      Btn('Cancel', small: true, onTap: context.window.closePopup),
      Btn(_has ? 'Save' : 'Turn on', small: true, kind: BtnKind.primary, onTap: _ok ? _save : null),
    ],
    child: Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      spacing: 4,
      children: [
        Text('Bot token, from @BotFather', style: Tx.small),
        Field(
          controller: _token,
          name: 'Bot token',
          hint: _has ? 'As it is' : '123456:ABC…',
          autofocus: true,
          onChanged: (_) => setState(() {}),
        ),
        const SizedBox(height: 6),
        Text('Chat ID. Leave it empty, and the bot tells you when you write to it', style: Tx.small),
        Field(
          controller: _chat,
          name: 'Chat ID',
          hint: '123456789',
          onChanged: (_) => setState(() {}),
          onSubmitted: (_) => _save(),
        ),
      ],
    ),
  );
}
