// What the user has set, for all windows.
//
//   final wrap = context.select((SettingsCubit s) => s.get(Settings.wordWrap));
//   context.read<SettingsCubit>().set(Settings.wordWrap, true);
//
// An area may have its own: any `const Setting('area.name', first)`. With
// `keep: true` it is still there after a restart; an enum also gives its values.

import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:playdown_mobile/app/di/di.dart';

import 'keep.dart';

class Setting<T extends Object> {
  const Setting(this.id, this.initial, {this.keep = false, this.values});

  final String id;
  final T initial;
  final bool keep;

  /// Of an enum: it is kept by its name.
  final List<T>? values;

  static Object _plain(Object value) => value is Enum ? value.name : value;

  /// Null when what was kept is of no use.
  T? _from(Object? kept) => switch (kept) {
    null => null,
    final String name when values != null => values!.where((v) => (v as Enum).name == name).firstOrNull,
    final T value => value,
    // A whole number in the file.
    final int n when T == double => n.toDouble() as T,
    _ => null,
  };
}

enum ThemePick {
  auto('Auto, by time of day', 'Auto'),
  dark('Dark', 'Dark'),
  dimmed('Dim', 'Dim'),
  light('Light', 'Light');

  const ThemePick(this.label, this.short);

  final String label;
  final String short;
}

enum AwakePick {
  working('While agents are working'),
  hour1('For 1 hour'),
  hours2('For 2 hours'),
  hours4('For 4 hours'),
  always('Until I turn it off'),
  off('Off');

  const AwakePick(this.label);

  final String label;
}

/// The settings more than one area reads.
abstract final class Settings {
  static const theme = Setting<ThemePick>('theme', ThemePick.dark, keep: true, values: ThemePick.values);
  static const awake = Setting<AwakePick>('awake', AwakePick.always, keep: true, values: AwakePick.values);
  static const awakeScreen = Setting<bool>('awake.screen', false, keep: true);

  /// Size of the whole window content, 0.7 to 1.6.
  static const zoom = Setting<double>('zoom', 1, keep: true);

  static const editorSize = Setting<double>('editor.size', 12, keep: true);
  static const wordWrap = Setting<bool>('editor.wrap', false, keep: true);
  static const terminalSize = Setting<double>('terminal.size', 12, keep: true);
}

class SettingsCubit extends AppCubit<Map<String, Object>> {
  SettingsCubit([Keep? keep]) : _keep = keep ?? Keep(), super(const {}) {
    onClose(troubles.close);
  }

  final Keep _keep;

  /// Words for a person when a change was not taken.
  final troubles = StreamController<String>.broadcast();

  @protected
  void say(String words) => troubles.isClosed ? null : troubles.add(words);

  T get<T extends Object>(Setting<T> s) =>
      state[s.id] as T? ?? (s.keep ? s._from(_keep['set.${s.id}']) : null) ?? s.initial;

  void set<T extends Object>(Setting<T> s, T value) {
    if (get(s) == value) return;
    if (s.keep) _keep['set.${s.id}'] = Setting._plain(value);
    // `set(zoom, 1)`: Dart takes the 1 for a whole number.
    emit({...state, s.id: s._from(value) ?? value});
  }

  /// Back to its first value, as if it had never been set.
  void forget(Setting<Object> s) {
    if (s.keep) _keep['set.${s.id}'] = null;
    emit({...state}..remove(s.id));
  }

  void zoomBy(double step) => set(Settings.zoom, ((get(Settings.zoom) + step) * 10).round().clamp(7, 16) / 10);
}
