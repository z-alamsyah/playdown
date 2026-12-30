// The settings that the engine keeps, among those of the app: whoever sets one
// tells the engine, and what it says counts. Widgets do not know the
// difference.

import 'dart:async';

import 'package:playdown_mobile/data/sync/models.dart' show Json;

import '../devices/device_state.dart' show DeviceSettings;
import '../dialogs/quit.dart' show QuitSettings;
import '../settings/general.dart' show GeneralSettings;
import '../settings/tools.dart' show ToolSettings;
import '../state/settings.dart';
import '../state/sources.dart' show Refused;
import 'local.dart';

class LiveSettings extends SettingsCubit {
  LiveSettings(this._engine, super.keep) {
    onClose(_engine.link.on('hello', (_) => unawaited(_ask())));
    onClose(_engine.link.on('settings', (e) => _said('${e['key']}', e['value'])));
    onClose(_engine.link.on('awake', (e) => e['state'] is Map<String, dynamic> ? _awake(e['state'] as Json) : null));
  }

  final LocalEngine _engine;

  /// By their name in the engine (K6.6, "settings").
  static const _theirs = <String, Setting<Object>>{
    'remoteAccess': DeviceSettings.remote,
    'remoteHttps': DeviceSettings.https,
    'telegramToken': DeviceSettings.telegramToken,
    'telegramChat': DeviceSettings.telegram,
    'agentCommand': ToolSettings.command,
    'shellIntegration': ToolSettings.markFailed,
    'login': GeneralSettings.atLogin,
  };
  static final _names = {for (final MapEntry(:key, :value) in _theirs.entries) value.id: key};
  static final _awakeIds = {Settings.awake.id, Settings.awakeScreen.id};

  /// Off until the engine says so.
  static final _off = {DeviceSettings.remote.id, DeviceSettings.https.id, GeneralSettings.atLogin.id};

  static const _minutes = {AwakePick.hour1: 60, AwakePick.hours2: 120, AwakePick.hours4: 240};

  @override
  T get<T extends Object>(Setting<T> s) {
    if (!_names.containsKey(s.id) && !_awakeIds.contains(s.id)) return super.get(s);
    return state[s.id] as T? ??
        (_off.contains(s.id) ? false as T : (s.id == Settings.awake.id ? AwakePick.off as T : s.initial));
  }

  /// Without telling the engine.
  void _show(Setting<Object> s, Object value) {
    if (!isClosed && state[s.id] != value) emit({...state, s.id: value});
  }

  @override
  void set<T extends Object>(Setting<T> s, T value) {
    final name = _names[s.id], was = get(s);
    if (name == null && !_awakeIds.contains(s.id)) {
      super.set(s, value);
      // How it goes on after the app is a setting of the app, which the engine follows.
      if (s.id == QuitSettings.background.id && _engine.up) _engine.tell('engine_mode', {'keep': value});
      return;
    }
    if (was == value) return;
    // Shown at once, and taken back when the engine says no.
    _show(s, value);
    final Future<Object?> told;
    if (name == null) {
      told = _engine.call<Json>('keep_awake_set', switch (value) {
        final AwakePick a => {
          'mode': _minutes[a] ?? (a == AwakePick.off ? 'off' : (a == AwakePick.always ? 'until-off' : 'agents')),
        },
        _ => {'display': value},
      });
    } else if (name == 'login') {
      told = _engine.call<Object?>('engine_mode', {'login': value});
    } else {
      told = _engine.call<Object?>('settings_set', {'key': name, 'value': value});
    }
    unawaited(
      told.then(
        (_) {},
        onError: (Object e) {
          _show(s, was);
          if (e is Refused) say(e.words);
        },
      ),
    );
  }

  Future<void> _ask() async {
    try {
      (await _engine.call<Json>('settings_get')).forEach(_said);
      _awake(await _engine.call<Json>('keep_awake_get'));
    } on Refused {
      // An engine without them: they stay as they are.
    }
  }

  void _said(String name, Object? value) {
    final s = _theirs[name];
    if (s == null) return;
    // A secret is only said to be there.
    if (name == 'telegramToken') return _show(s, value == true ? 'set' : '');
    if (value.runtimeType == s.initial.runtimeType) _show(s, value!);
  }

  void _awake(Json now) {
    _show(Settings.awakeScreen, now['display'] == true);
    _show(Settings.awake, switch (now['mode']) {
      'agents' => AwakePick.working,
      'until-off' => AwakePick.always,
      final num m => _minutes.entries.reduce((a, b) => (a.value - m).abs() <= (b.value - m).abs() ? a : b).key,
      _ => AwakePick.off,
    });
  }
}
