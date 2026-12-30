// The names that a person gave to sessions. The engine keeps one only while the
// session is open, so they are remembered here, by the conversation of Claude
// Code: past sessions show them, and one that opens again gets its name back.

import '../state/keep.dart';

class SessionNames {
  SessionNames(this._keep)
    : _all = {
        if (_keep['sessionNames'] case final Map<String, Object?> kept)
          for (final MapEntry(:key, :value) in kept.entries) key: '$value',
      };

  final Keep _keep;
  final Map<String, String> _all;

  /// The oldest go first.
  static const _most = 500;

  String? operator [](String conversation) => _all[conversation];

  /// [name] null: it has its own title again.
  void operator []=(String conversation, String? name) {
    if (conversation.isEmpty || _all[conversation] == name) return;
    _all.remove(conversation);
    if (name != null) _all[conversation] = name;
    while (_all.length > _most) {
      _all.remove(_all.keys.first);
    }
    _keep['sessionNames'] = {..._all};
  }
}
