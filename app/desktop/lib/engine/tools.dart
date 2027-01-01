// Accounts, speech to text and updates, from the engine (contract, K6.6:
// "quota", "voice", "update").

import 'dart:async';
import 'dart:convert';

import 'package:flutter/foundation.dart' show Uint8List;
import 'package:playdown_mobile/data/sync/models.dart' show Json;

import '../data/models.dart' show Limit;
import '../state/accounts.dart';
import '../state/sources.dart' show Refused;
import '../state/tools.dart';
import '../state/work.dart' show EngineCubit, EngineState;
import 'lists.dart' show untilThen;
import 'local.dart';

/// Things that are downloaded or built take as long as they take.
const _long = Duration(minutes: 30);

List<Json> _rowsOf(Object? all) => all is List ? all.whereType<Map<String, dynamic>>().toList() : const [];

class LiveAccounts extends AccountsCubit {
  LiveAccounts(this._engine) : super.of(const Accounts()) {
    onClose(_engine.link.on('hello', (_) => unawaited(_claude().then((_) {}, onError: (_) {}))));
  }

  final LocalEngine _engine;
  String _login = 'claude auth login';

  String _short(String path) => _engine.placeOf(path).path;
  String _whole(String path) => path.startsWith('~') ? '${_engine.home}${path.substring(1)}' : path;

  /// The default account of Claude Code.
  Future<void> _claude() async {
    // It asks the person's shell where Claude Code is, as a chat does.
    // `agent_providers` looks in the usual places only, and says more of the account.
    final asked = _engine.call<Json>('claude_status').then<Json>((s) => s, onError: (_) => const <String, dynamic>{});
    final all = _rowsOf(await _engine.call<Object?>('agent_providers')), status = await asked;
    final read = await _settings().then((s) => s['meterProviders'], onError: (_) => null);
    final c = all.where((p) => p['id'] == 'claude').firstOrNull;
    if (isClosed || c == null) return;
    if (c['login_cmd'] is String) _login = c['login_cmd'] as String;
    final plan = '${c['plan'] ?? status['plan'] ?? ''}';
    emit(
      state.copyWith(
        claude: c['installed'] != true && status['found'] != true
            ? ClaudeState.missing
            : (c['logged_in'] == true || status['signed_in'] == true ? ClaudeState.ready : ClaudeState.signedOut),
        version: '${status['version'] ?? ''}',
        account: '${c['account'] ?? ''}',
        plan: plan.isEmpty ? '' : '${plan[0].toUpperCase()}${plan.substring(1)} plan',
        statusLine: c['connected'] == true,
        // More of it is known after [check].
        quota: state.quota == null && read is List && read.contains('claude')
            ? const Provider('claude', 'Claude Code', on: true)
            : null,
      ),
    );
  }

  Provider _provider(Object? id, Object? name, List<String> on, List<Json> auth, List<Json> read) {
    final row = read.where((r) => r['id'] == id && r['folder'] == null).firstOrNull;
    return Provider(
      '$id',
      '$name',
      found: auth.any((a) => a['id'] == id && a['folder'] == null && a['state'] != 'none'),
      on: on.contains(id),
      note: _note(row),
      locked: row != null && _locked(row),
    );
  }

  static bool _locked(Json row) => row['reason'] == 'keychain_access_required';

  Future<Json> _settings() => _engine.call<Json>('settings_get');

  static List<String> _folders(Object? all) => [for (final f in (all as Map?)?['claude'] as List? ?? const []) '$f'];

  @override
  Future<void> check() async {
    await _claude();
    final (
      settings,
      status,
      found,
    ) = await (_settings(), _engine.call<Json>('quota_status'), _engine.call<Json>('agent_folders_found')).wait
        .onError<ParallelWaitError<Object?, Object?>>((e, _) => throw const Refused('The accounts could not be read'));
    final own = _folders(settings['agentFolders']), on = [...?settings['meterProviders'] as List?].cast<String>();
    final reader = status['installed'] is String;
    // Without the reader nobody can say who is signed in.
    var auth = const <Json>[], read = const <Json>[];
    if (reader) {
      auth = _rowsOf(await _engine.call<Object?>('quota_auth'));
      if (on.isNotEmpty || own.isNotEmpty) {
        try {
          read = _rowsOf(await _engine.call<Object?>('quota_read', const {}, const Duration(minutes: 2)));
        } on Refused {
          // Shown without what is left.
        }
      }
    }
    if (isClosed) return;
    bool there(Json a) => a['state'] != 'none';
    emit(
      state.copyWith(
        extra: [
          for (final f in own)
            ExtraAccount(
              accountName(f),
              _short(f),
              signedIn: auth.any((a) => a['folder'] == f && there(a)),
              locked: read.any((r) => r['folder'] == f && _locked(r)),
              limits: _limits(read.where((r) => r['folder'] == f).firstOrNull),
            ),
        ],
        found: [
          for (final f in _folders(found))
            if (!own.contains(f)) _short(f),
        ],
        quota: _provider('claude', 'Claude Code', on, auth, read),
        // Claude has a place of its own above.
        providers: [
          for (final p in _rowsOf(status['providers']))
            if (p['id'] != 'claude') _provider(p['id'], p['name'], on, auth, read),
        ]..sort((a, b) => (b.on || b.found ? 1 : 0) - (a.on || a.found ? 1 : 0)),
        reader: reader,
        readerVersion: '${status['installed'] ?? status['version'] ?? ''}',
        needsNode: status['node_ok'] != true,
        brew: status['brew'] == true,
        busy: status['node_installing'] == true ? _node : (status['installing'] == true ? 'Installing…' : ''),
      ),
    );
  }

  static List<Limit> _limits(Json? row) => [
    for (final w in _rowsOf(row?['windows']).where((w) => w['left'] is num).take(2))
      Limit(
        '',
        '${w['label']}',
        w['resets_at'] is num ? 'resets in ${untilThen(w['resets_at'] as num)}' : '',
        (100 - (w['left'] as num) * 100).round().clamp(0, 100),
      ),
  ];

  /// '5-hour 28% used', or why not.
  static String _note(Json? row) {
    if (row == null) return '';
    final w = _rowsOf(row['windows']).where((w) => w['left'] is num).firstOrNull;
    if (w != null) return '${w['label']} ${100 - ((w['left'] as num) * 100).round()}% used';
    return row['not_set_up'] == true || row['status'] == 'auth_required' ? 'Sign in again' : '${row['error'] ?? ''}';
  }

  @override
  Future<void> connectClaude({required bool on}) async {
    await _engine.call<Object?>('claude_meter_connect', {'on': on});
    await _claude();
  }

  Future<void> _keep(List<String> Function(List<String> now) how) async {
    final all = (await _settings())['agentFolders'] as Map<String, dynamic>? ?? const {};
    await _engine.call<Object?>('settings_set', {
      'key': 'agentFolders',
      'value': {...all, 'claude': how(_folders(all))},
    });
    await check();
  }

  @override
  Future<void> add(String folder) async {
    final made = await _engine.call<String>('agent_folder_add', {'provider': 'claude', 'input': _whole(folder)});
    await _keep((now) => [...now.where((f) => f != made), made]);
  }

  @override
  Future<void> remove(ExtraAccount a) => _keep((now) => [...now.where((f) => f != _whole(a.folder))]);

  @override
  Future<void> connect(Provider p, {required bool on}) async {
    final now = [...?(await _settings())['meterProviders'] as List?].cast<String>();
    await _engine.call<Object?>('settings_set', {
      'key': 'meterProviders',
      'value': [...now.where((id) => id != p.id), if (on) p.id],
    });
    await check();
  }

  /// The question of macOS waits for the person.
  @override
  Future<void> unlock(Provider p) => _unlock({'provider': p.id});

  @override
  Future<void> unlockAccount(ExtraAccount a) => _unlock({'provider': 'claude', 'folder': _whole(a.folder)});

  Future<void> _unlock(Json who) async {
    await _engine.call<Object?>('quota_allow_keychain', who, const Duration(minutes: 5));
    await check();
  }

  @override
  Future<void> installReader({required bool on}) =>
      _setup(on ? 'quota_install' : 'quota_uninstall', on ? 'Installing…' : 'Removing…');

  static const _node = 'Installing Node.js…';

  @override
  Future<void> installNode() => _setup('quota_install_node', _node);

  Future<void> _setup(String cmd, String busy) async {
    emit(state.copyWith(busy: busy));
    try {
      await _engine.call<Object?>(cmd, const {}, _long);
    } on Refused catch (e) {
      // The person stopped it.
      if (e.words.toLowerCase() != 'stopped') rethrow;
    } finally {
      if (!isClosed) emit(state.copyWith(busy: ''));
    }
    await check();
  }

  @override
  void stop() => _engine.tell('quota_setup_stop', {'job': state.busy == _node ? 'node' : 'install'});

  @override
  String signIn([ExtraAccount? a]) =>
      a == null ? _login : "CLAUDE_CONFIG_DIR='${_whole(a.folder).replaceAll("'", r"'\''")}' $_login";
}

class LiveVoice extends VoiceCubit {
  LiveVoice(this._engine, this._language) : super.of(const Voice()) {
    // Right Option works only when it is there.
    onClose(_engine.link.on('hello', (_) => unawaited(check().then((_) {}, onError: (_) {}))));
    onClose(() => _later?.cancel());
  }

  final LocalEngine _engine;

  /// 'id', 'en', or null: it finds out.
  final String? Function() _language;

  /// The name of the file.
  String _model = '';

  @override
  Future<String> write(Uint8List wav) => _engine.call<String>('voice_transcribe', {
    'dataBase64': base64Encode(wav),
    'model': _model,
    'lang': ?_language(),
    // The engine itself gives up after three.
  }, const Duration(minutes: 4));

  /// Installing or downloading was begun here, and tells of itself.
  bool _busy = false;
  Timer? _later;

  static bool _stopped(Refused e) => e.words.toLowerCase() == 'stopped';

  @override
  Future<void> check() async {
    final s = await _engine.call<Json>('voice_status');
    if (isClosed) return;
    final models = s['models'];
    final first = models is List && models.isNotEmpty ? models.first : null;
    _model = '${(first is Map ? first['name'] : first) ?? ''}';
    emit(
      state.copyWith(
        engine: s['cli'] is String,
        installing: s['installing'] == true,
        model: _name(_model),
        loading: s['downloading'] == true,
      ),
    );
    // It goes on from before this app was opened, or another one began it.
    _later?.cancel();
    if (_busy || !(state.installing || state.loading)) return;
    _later = Timer(const Duration(seconds: 1), () {
      if (state.loading) unawaited(_progress());
      unawaited(check().then((_) {}, onError: (_) {}));
    });
  }

  /// 'ggml-large-v3-turbo-q5_0.bin' is 'large-v3-turbo'.
  static String _name(String model) =>
      model.split('/').last.replaceFirst('ggml-', '').replaceFirst(RegExp(r'(-q\d.*)?\.bin$'), '');

  @override
  Future<void> install() async {
    emit(state.copyWith(installing: true));
    _busy = true;
    try {
      await _engine.call<Object?>('voice_install_cli', const {}, _long);
    } on Refused catch (e) {
      if (!_stopped(e)) rethrow;
    } finally {
      _busy = false;
      if (!isClosed) emit(state.copyWith(installing: false));
    }
    await check();
  }

  @override
  Future<void> download() async {
    emit(state.copyWith(loading: true, done: 0));
    _busy = true;
    final often = Timer.periodic(const Duration(seconds: 1), (_) => unawaited(_progress()));
    try {
      await _engine.call<Object?>('voice_download_model', const {}, _long);
    } on Refused catch (e) {
      if (!_stopped(e)) rethrow;
    } finally {
      often.cancel();
      _busy = false;
      if (!isClosed) emit(state.copyWith(loading: false));
    }
    await check();
  }

  Future<void> _progress() async {
    try {
      final p = await _engine.call<Json>('voice_download_progress');
      final done = (p['done'] as num? ?? 0) ~/ 1000000, total = (p['total'] as num? ?? 0) ~/ 1000000;
      if (!isClosed && state.loading && total > 0) emit(state.copyWith(done: done, total: total));
    } on Refused {
      // The next one.
    }
  }

  @override
  Future<void> removeEngine() async {
    emit(state.copyWith(removing: true));
    try {
      await _engine.call<Object?>('voice_remove', const {'what': 'cli'}, _long);
    } finally {
      if (!isClosed) emit(state.copyWith(removing: false));
    }
    await check();
  }

  @override
  Future<void> removeModel() async {
    await _engine.call<Object?>('voice_remove', {'what': 'model', 'model': _model});
    await check();
  }

  @override
  void stopInstall() => _engine.tell('voice_setup_stop', {'job': 'install'});
  @override
  void stopDownload() => _engine.tell('voice_setup_stop', {'job': 'download'});
}

class LiveUpdates extends UpdatesCubit {
  LiveUpdates(this._engine, this._health);

  final LocalEngine _engine;
  final EngineCubit _health;

  @override
  String get restartNote => 'Sessions stop; chats can be resumed.';
  @override
  bool get quits => true;

  /// '1.10.0' comes after '1.9.2'.
  static bool isNewer(String a, String b) {
    List<int> parts(String v) => [for (final p in v.split(RegExp('[-+]')).first.split('.')) int.tryParse(p) ?? 0];
    final x = parts(a), y = parts(b);
    for (var i = 0; i < x.length || i < y.length; i++) {
      final d = (i < x.length ? x[i] : 0) - (i < y.length ? y[i] : 0);
      if (d != 0) return d > 0;
    }
    return false;
  }

  @override
  Future<void> check() async {
    emit(state.copyWith(step: UpdateStep.checking));
    try {
      final got = await _engine.call<Json>('app_update_check', const {}, const Duration(minutes: 1));
      if (isClosed) return;
      final latest = '${got['latest']}';
      emit(switch (null) {
        // Compared here too: an engine outside of an app does not know our version.
        _ when !isNewer(latest, state.version) => state.copyWith(step: UpdateStep.none, checked: true),
        _ when got['newer'] == true => state.copyWith(
          step: UpdateStep.found,
          latest: latest,
          byHand: got['way'] != 'install',
        ),
        // In place already, and waiting for the restart.
        _ => state.copyWith(step: UpdateStep.ready, latest: latest),
      });
    } on Refused {
      if (!isClosed) emit(state.copyWith(step: UpdateStep.none));
      rethrow;
    }
  }

  @override
  Future<void> install() async {
    emit(state.copyWith(step: UpdateStep.loading));
    try {
      final now = await _engine.call<Object?>('app_update_install', const {}, _long);
      if (!isClosed) emit(state.copyWith(step: UpdateStep.ready, latest: '$now'));
    } on Refused {
      if (!isClosed) emit(state.copyWith(step: UpdateStep.found));
      rethrow;
    }
  }

  @override
  Future<List<String>?> restart({bool force = false}) async {
    final got = await _engine.call<Json>('app_update_restart', {'force': force});
    if (got['busy'] case final List<dynamic> ids) return [for (final id in ids) '$id'];
    if (!isClosed) _health.show(EngineState.stopped);
    return null;
  }
}
