// What was open when the engine ended the last time (contract, K6.6: "lost").

import 'dart:async';

import 'package:playdown_mobile/data/sync/models.dart' show Json;

import '../data/models.dart';
import '../state/lost.dart';
import '../state/sources.dart' show Refused;
import 'local.dart';

class LiveLost extends LostCubit {
  LiveLost(this._engine) {
    onClose(_engine.link.on('workspaces', (_) => _asked ? null : unawaited(_look())));
    onClose(_engine.link.on('close', (_) => _asked = false));
  }

  final LocalEngine _engine;

  /// Once for each connection: the engine is only new after one.
  bool _asked = false;

  Future<void> _look() async {
    _asked = true;
    try {
      final got = await _engine.call<Json>('sessions_lost');
      final rows = got['sessions'];
      if (isClosed) return;
      emit(
        Lost(
          crashed: got['crashed'] == true,
          sessions: [
            for (final s in rows is List ? rows : const [])
              if (s is Map)
                LostSession(
                  '${s['id']}',
                  '${s['name']}',
                  _engine.placeOf('${s['cwd']}'),
                  s['kind'] == 'chat' ? SessionKind.chat : SessionKind.terminal,
                ),
          ],
        ),
      );
    } on Refused {
      // An engine that does not remember them.
    }
  }

  @override
  Future<void> reopen(List<String> ids) async {
    await _engine.call<Object?>('sessions_reopen', {'ids': ids});
    if (!isClosed) emit(const Lost());
  }
}
