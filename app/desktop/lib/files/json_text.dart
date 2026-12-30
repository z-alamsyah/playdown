// Format and minify JSON, and say where it is wrong.

import 'dart:convert';

import '../settings/tools.dart' show ToolSettings;
import '../state/files.dart';
import '../state/settings.dart';
import '../state/window.dart';

/// 'Invalid JSON (line 2): unexpected “,”', or null when it is right.
String? jsonProblem(String text) {
  try {
    jsonDecode(text);
    return null;
  } on FormatException catch (e) {
    final at = (e.offset ?? text.length).clamp(0, text.length);
    final line = '\n'.allMatches(text.substring(0, at)).length + 1;
    return 'Invalid JSON (line $line): unexpected ${at < text.length ? '“${text[at].trim()}”' : 'end'}';
  }
}

Object? _sorted(Object? v) => switch (v) {
  Map<String, dynamic>() => {for (final k in v.keys.toList()..sort()) k: _sorted(v[k])},
  List() => [for (final e in v) _sorted(e)],
  _ => v,
};

void rewriteJson(WindowCubit window, T Function<T extends Object>() read, String path, {bool small = false}) {
  final files = read<FilesCubit>(), place = window.state.place!, text = files.of(place).text(path) ?? '';
  if (files.of(place).facts[path] == FileFact.readOnly) return window.toast('Read only');
  if (jsonProblem(text) case final wrong?) return window.toast(wrong, bad: true);
  final parsed = jsonDecode(text), value = read<SettingsCubit>().get(ToolSettings.sortKeys) ? _sorted(parsed) : parsed;
  files.edit(place, path, small ? jsonEncode(value) : const JsonEncoder.withIndent('  ').convert(value));
}
