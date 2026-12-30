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
  final _token = TextEditingController(), _chat = TextEditingController();

  @override
  void dispose() {
    _token.dispose();
    _chat.dispose();
    super.dispose();
  }

  bool get _ok =>
      RegExp(r'^\d+:[\w-]+$').hasMatch(_token.text.trim()) && RegExp(r'^-?\d+$').hasMatch(_chat.text.trim());

  void _save() {
    if (!_ok) return;
    final window = context.window, chat = _chat.text.trim();
    context.read<SettingsCubit>()
      ..set(DeviceSettings.telegramToken, _token.text.trim())
      ..set(DeviceSettings.telegram, chat);
    window
      ..closePopup()
      ..toast('Messages go to chat $chat');
  }

  @override
  Widget build(BuildContext context) => DialogFrame(
    title: 'Telegram messages',
    actions: [
      Btn('Cancel', small: true, onTap: context.window.closePopup),
      Btn('Turn on', small: true, kind: BtnKind.primary, onTap: _ok ? _save : null),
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
          hint: '123456:ABC…',
          autofocus: true,
          onChanged: (_) => setState(() {}),
        ),
        const SizedBox(height: 6),
        Text('Chat ID, from @userinfobot', style: Tx.small),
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
