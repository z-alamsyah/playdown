// The names that a person gave to sessions before engines kept them: each is
// given to the engine when its conversation is opened again, and forgotten here.

import '../state/keep.dart';

class SessionNames {
  SessionNames(this._keep)
    : _all = {
        if (_keep[_key] case final Map<String, Object?> kept)
          for (final MapEntry(:key, :value) in kept.entries) key: '$value',
      };

  static const _key = 'sessionNames';
  final Keep _keep;
  final Map<String, String> _all;

  String? operator [](String conversation) => _all[conversation];

  void forget(String conversation) {
    if (_all.remove(conversation) != null) _keep[_key] = _all.isEmpty ? null : {..._all};
  }
}
