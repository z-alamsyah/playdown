// Who may come in: the address of this Mac, the pairing that is open, and the
// device that asks. Whether it is on at all are settings (DeviceSettings).

import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../data/models.dart';
import '../data/sample/data.dart';
import '../data/sample/qr.dart';
import 'work.dart';

/// An open pairing.
@immutable
class PairCode {
  const PairCode({
    required this.code,
    required this.qr,
    required this.computerLink,
    this.browserCode = '',
    this.browserLink = '',
    this.seconds = 600,
  });

  /// 'K7Q2-9XMF', for an app and for a computer.
  final String code;

  /// Rows of '#' and '.', without a margin.
  final List<String> qr;
  final String computerLink;

  /// Six digits, and the page with them in its address. '' without HTTPS.
  final String browserCode, browserLink;

  /// How long it is open from now.
  final int seconds;
}

/// Somebody at the door.
@immutable
class Asking {
  const Asking(this.id, this.name, this.about, this.confirm, {this.isComputer = false});

  final int id;

  /// 'Pixel 8', 'Android 14'
  final String name, about;

  /// The number that it shows too: '258 204'.
  final String confirm;
  final bool isComputer;
}

/// How asking to join another computer ends without a yes, by the names of the
/// contract (K6.6). [busy]: it is asked by another one just now. [self]: the
/// address is of this Mac. [update]: the Playdown there is too old.
enum JoinEnd { denied, timeout, full, code, fingerprint, unreachable, busy, self, update }

/// This Mac asks another one to let it in.
@immutable
class Joining {
  const Joining({this.name = '', this.confirm = '', this.end, this.done = false});

  /// Of the other computer, and the number that it shows too. '' until it
  /// answers.
  final String name, confirm;
  final JoinEnd? end;

  /// It said yes.
  final bool done;
}

@immutable
class Access {
  const Access({
    this.address = '',
    this.web = '',
    this.webStarting = false,
    this.trouble = '',
    this.webTrouble = '',
    this.bot = '',
    this.botStarting = false,
    this.botTrouble = '',
    this.code,
    this.asking,
    this.joining,
  });

  /// 'mac.tail1234.ts.net:7423', '' while nobody can connect.
  final String address;

  /// 'https://mac.tail1234.ts.net', '' without HTTPS.
  final String web;
  final bool webStarting;

  /// Why the one or the other does not work, for a person.
  final String trouble, webTrouble;

  /// The name of the Telegram bot that is at work, without '@'.
  final String bot;
  final bool botStarting;
  final String botTrouble;
  final PairCode? code;
  final Asking? asking;
  final Joining? joining;

  Access copyWith({
    String? address,
    String? web,
    bool? webStarting,
    String? trouble,
    String? webTrouble,
    String? bot,
    bool? botStarting,
    String? botTrouble,
    PairCode? Function()? code,
    Asking? Function()? asking,
    Joining? Function()? joining,
  }) => Access(
    address: address ?? this.address,
    web: web ?? this.web,
    webStarting: webStarting ?? this.webStarting,
    trouble: trouble ?? this.trouble,
    webTrouble: webTrouble ?? this.webTrouble,
    bot: bot ?? this.bot,
    botStarting: botStarting ?? this.botStarting,
    botTrouble: botTrouble ?? this.botTrouble,
    code: code == null ? this.code : code(),
    asking: asking == null ? this.asking : asking(),
    joining: joining == null ? this.joining : joining(),
  );
}

/// The sample: an app asks five seconds after pairing was opened, a browser
/// comes in three seconds after its link was copied.
class AccessCubit extends AppCubit<Access> {
  AccessCubit(this.devices, {this.group = false})
    : super(const Access(address: '$samplePairAddress:7423', web: 'https://$samplePairAddress')) {
    onClose(() => _script?.cancel());
  }
  AccessCubit.of(this.devices) : group = false, super(const Access());

  final DevicesCubit devices;

  /// Whether computers can ask too.
  final bool group;
  Timer? _script;
  int _codes = 0;

  /// Lets devices ask: a new code. Throws [Refused].
  Future<void> open() async {
    final first = _codes.isEven;
    final code = first ? samplePairCode : 'M4TR-8HWP', digits = first ? sampleBrowserCode : '093 615';
    _codes++;
    String bare(String s) => s.replaceAll(RegExp('[^A-Z0-9]'), '');
    final link = Uri(
      scheme: 'playdown',
      host: 'pair',
      queryParameters: {'c': bare(code), 'a': state.address, 'n': 'MacBook', 'f': '3b9c51e07a42'},
    );
    emit(
      state.copyWith(
        code: () => PairCode(
          code: code,
          qr: sampleQr,
          computerLink: '$link',
          browserCode: digits,
          browserLink: '${state.web}/#pair=${bare(digits)}',
        ),
        asking: () => null,
      ),
    );
    if (_codes == 1) _script = Timer(const Duration(seconds: 5), () => emit(state.copyWith(asking: () => _next)));
  }

  /// Who asks: the new tablet, and after it a computer that was removed.
  Asking? get _next {
    if (devices.find(sampleNewDevice.id) == null) {
      return const Asking(1, 'Galaxy Tab', 'Tablet · Android app', '258 204');
    }
    if (group && devices.find('studio') == null) {
      return const Asking(2, 'Studio', 'Computer · macOS', '071 936', isComputer: true);
    }
    return null;
  }

  /// Nobody can ask any more.
  void shut() {
    _script?.cancel();
    _codes = 0;
    if (!isClosed) emit(state.copyWith(code: () => null, asking: () => null, joining: () => null));
  }

  /// These codes end that way in the sample, any other is approved.
  static const _ends = {
    'DENYDENY': JoinEnd.denied,
    'WAITWAIT': JoinEnd.timeout,
    'PASTPAST': JoinEnd.code,
    'FAKEFAKE': JoinEnd.fingerprint,
    'BUSYBUSY': JoinEnd.busy,
    'SELFSELF': JoinEnd.self,
    'OLDFOLKS': JoinEnd.update,
  };

  /// Whose [link] it is, as far as it says; ''.
  String whoAt(String link) => 'Mac mini';

  /// Asks another computer: [link] as it was copied there, or its address with
  /// [code]. How it goes is in [Access.joining]. Throws [Refused].
  Future<void> join(String link, String code) async {
    // Nobody comes in meanwhile.
    _script?.cancel();
    emit(
      state.copyWith(
        joining: () => const Joining(name: 'Mac mini', confirm: '071 936'),
      ),
    );
    _script = Timer(const Duration(seconds: 3), () {
      final end = _ends[code];
      if (end == null) devices.joined();
      emit(
        state.copyWith(
          joining: () => Joining(name: 'Mac mini', end: end, done: end == null),
        ),
      );
    });
  }

  /// Stops asking, or its end was read.
  void unjoin() {
    _script?.cancel();
    if (!isClosed) emit(state.copyWith(joining: () => null));
  }

  /// The link for a browser was copied.
  void linkCopied() {
    if (devices.find(sampleNewBrowser.id) != null) return;
    _script?.cancel();
    _script = Timer(const Duration(seconds: 3), () => devices.add(sampleNewBrowser));
  }

  /// The answer to [a]; it is in the list of devices soon after a yes.
  Future<void> answer(Asking a, {required bool yes, bool viewOnly = false}) async {
    if (!yes) return;
    devices.add(
      a.isComputer
          ? const Device(
              id: 'studio',
              name: 'Studio',
              kind: DeviceKind.desktop,
              state: DeviceState.connected,
              status: 'Connected',
              about: 'Computer · macOS',
              paired: 'Today',
            )
          : sampleNewDevice.copyWith(viewOnly: viewOnly),
    );
  }
}
