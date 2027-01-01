// The accounts of the agents, and who reads their limits. This one is the
// sample; the engine's is in lib/engine/tools.dart.

import 'package:flutter/foundation.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../data/models.dart' show Limit;
import '../data/sample/data.dart' show samplePlan;
import 'sources.dart';

enum ClaudeState { ready, missing, signedOut }

@immutable
class ExtraAccount {
  const ExtraAccount(this.name, this.folder, {this.signedIn = false, this.locked = false, this.limits = const []});

  /// 'work', '~/.claude-work'
  final String name, folder;
  final bool signedIn;

  /// As [Provider.locked].
  final bool locked;

  /// As quota-axi has read them.
  final List<Limit> limits;
}

@immutable
class Provider {
  const Provider(this.id, this.name, {this.found = false, this.on = false, this.note = '', this.locked = false});

  final String id, name;

  /// A login of it is on this computer.
  final bool found;

  /// Its limits are read.
  final bool on;

  /// What was read, or why it could not be: '5-hour 28% used'.
  final String note;

  /// Its login is in the Keychain, and macOS asks the person first.
  final bool locked;
}

@immutable
class Accounts {
  const Accounts({
    this.claude,
    this.version = '',
    this.account = '',
    this.plan = '',
    this.statusLine = false,
    this.quota,
    this.extra = const [],
    this.found = const [],
    this.providers = const [],
    this.reader = false,
    this.readerVersion = '',
    this.needsNode = false,
    this.brew = false,
    this.busy = '',
  });

  /// Null until it is known.
  final ClaudeState? claude;

  /// '2.1', '' when it is not told.
  final String version;

  /// 'dina@example.com', 'Max plan'
  final String account, plan;

  /// Claude Code tells its limits through its status line.
  final bool statusLine;

  /// The same account, read by quota-axi; null when that is not known.
  final Provider? quota;
  final List<ExtraAccount> extra;

  /// Folders that look like an account and are not in [extra].
  final List<String> found;

  /// The most useful first.
  final List<Provider> providers;

  /// quota-axi, which reads the limits of all but the default Claude account.
  final bool reader;
  final String readerVersion;

  /// It cannot run: there is no Node.js, or an old one.
  final bool needsNode;

  /// Homebrew is there, which can install it.
  final bool brew;

  /// What goes on: 'Installing…', ''.
  final String busy;

  Accounts copyWith({
    ClaudeState? claude,
    String? version,
    String? account,
    String? plan,
    bool? statusLine,
    Provider? quota,
    List<ExtraAccount>? extra,
    List<String>? found,
    List<Provider>? providers,
    bool? reader,
    String? readerVersion,
    bool? needsNode,
    bool? brew,
    String? busy,
  }) => Accounts(
    claude: claude ?? this.claude,
    version: version ?? this.version,
    account: account ?? this.account,
    plan: plan ?? this.plan,
    statusLine: statusLine ?? this.statusLine,
    quota: quota ?? this.quota,
    extra: extra ?? this.extra,
    found: found ?? this.found,
    providers: providers ?? this.providers,
    reader: reader ?? this.reader,
    readerVersion: readerVersion ?? this.readerVersion,
    needsNode: needsNode ?? this.needsNode,
    brew: brew ?? this.brew,
    busy: busy ?? this.busy,
  );
}

/// What a person types is a name or a folder; null when it is neither.
String? accountFolder(String typed) {
  final v = typed.trim();
  if (RegExp(r'^[A-Za-z0-9_-]{1,24}$').hasMatch(v)) return '~/.claude-$v';
  return RegExp(r'^[~/][^\s]*[^\s/]$').hasMatch(v) ? v : null;
}

String accountName(String folder) => folder.split('/').last.replaceFirst('.claude-', '');

/// All of them throw [Refused].
class AccountsCubit extends AppCubit<Accounts> {
  AccountsCubit() : super(_sample);
  AccountsCubit.of(super.first);

  static final _sample = Accounts(
    claude: ClaudeState.ready,
    version: '2.1',
    account: 'dina@example.com',
    plan: samplePlan,
    statusLine: true,
    quota: const Provider('claude', 'Claude Code', found: true),
    extra: const [ExtraAccount('work', '~/.claude-work', signedIn: true)],
    found: const ['~/.claude-client'],
    providers: [
      const Provider('codex', 'Codex', found: true),
      for (final name in const [
        'Cursor', 'Amp', 'Aider', 'Augment', 'Cline', 'Copilot', 'Continue', 'Crush', 'Droid', 'Gemini', 'Goose', //
        'Grok', 'Kilo', 'Kimi', 'OpenCode', 'Qwen', 'Roo', 'Warp',
      ])
        Provider(name.toLowerCase(), name),
    ],
    reader: true,
    readerVersion: '0.1.74',
  );

  /// Looks again at everything.
  Future<void> check() async => emit(state.copyWith(claude: ClaudeState.ready));

  /// Has macOS ask for the login of a [Provider.locked] one.
  Future<void> unlock(Provider p) async {}

  /// The same for another account of Claude Code.
  Future<void> unlockAccount(ExtraAccount a) async {}

  Future<void> connectClaude({required bool on}) async => emit(state.copyWith(statusLine: on));

  Future<void> add(String folder) async => emit(
    state.copyWith(
      extra: [...state.extra.where((a) => a.folder != folder), ExtraAccount(accountName(folder), folder)],
      found: [...state.found]..remove(folder),
    ),
  );

  Future<void> remove(ExtraAccount a) async => emit(state.copyWith(extra: [...state.extra]..remove(a)));

  Future<void> connect(Provider p, {required bool on}) async => emit(
    state.copyWith(
      quota: p.id == 'claude' ? Provider(p.id, p.name, found: p.found, on: on) : null,
      providers: [for (final x in state.providers) x == p ? Provider(p.id, p.name, found: p.found, on: on) : x],
    ),
  );

  Future<void> installReader({required bool on}) async => emit(state.copyWith(reader: on));

  /// With Homebrew.
  Future<void> installNode() async => emit(state.copyWith(needsNode: false));

  /// Stops an installation.
  void stop() {}

  /// What to run in a terminal to sign in, or null when that was all; [a] is
  /// another account than the default one.
  String? signIn([ExtraAccount? a]) {
    emit(
      a == null
          ? state.copyWith(claude: ClaudeState.ready)
          : state.copyWith(
              extra: [for (final x in state.extra) x == a ? ExtraAccount(a.name, a.folder, signedIn: true) : x],
            ),
    );
    return null;
  }

  /// For tests and pictures.
  void pretend(ClaudeState s) => emit(state.copyWith(claude: s));
}
