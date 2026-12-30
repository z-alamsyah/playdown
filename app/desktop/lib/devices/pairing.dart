// The one pairing flow, for every kind of device: a code for apps and
// computers, one for browsers, the request that comes in, and joining another
// computer by its code or link.

import 'dart:async';

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../data/caps.dart';
import '../data/models.dart';
import '../dialogs/pointed.dart';
import '../kit/kit.dart';
import '../state/access.dart';
import '../state/settings.dart';
import '../state/window.dart';
import '../state/work.dart';
import 'device_state.dart';

const _id = 'pair';

/// Opens [PairDialog]: beside its button on the Devices page, else in the
/// middle of the window.
void openPairing(WindowCubit window) {
  final at = window.state.view == MainView.devices ? window.anchorOf('pair') : null;
  window.open(Popup(_id, anchor: at, dim: at == null, stays: true, (_) => const PairDialog()));
}

enum _Step { code, https, join }

class PairDialog extends StatefulWidget {
  const PairDialog({super.key});

  @override
  State<PairDialog> createState() => _PairDialogState();
}

class _PairDialogState extends State<PairDialog> {
  late final AccessCubit _access;
  Timer? _tick;
  int _left = 0;
  PairCode? _shown;
  Set<String> _known = {};
  String _trouble = '';
  _Step _step = _Step.code;
  bool _viewOnly = false, _wrong = false, _answering = false;
  final _address = TextEditingController(), _code = TextEditingController();

  @override
  void initState() {
    super.initState();
    _access = context.read<AccessCubit>();
    _known = {for (final d in context.read<DevicesCubit>().state) d.id};
    _tick = Timer.periodic(const Duration(seconds: 1), (_) {
      if (_left > 0) setState(() => _left--);
    });
    scheduleMicrotask(_open);
  }

  @override
  void dispose() {
    _tick?.cancel();
    _address.dispose();
    _code.dispose();
    // Not now: who watches it cannot be drawn while this goes away.
    scheduleMicrotask(() {
      _access
        ..unjoin()
        ..shut();
    });
    super.dispose();
  }

  /// A code, when there may be one.
  Future<void> _open() async {
    if (!mounted) return;
    final settings = context.read<SettingsCubit>();
    if (!settings.get(DeviceSettings.remote) || context.read<DevicesCubit>().master.isNotEmpty) return;
    var trouble = '';
    try {
      await _access.open();
    } on Refused catch (e) {
      trouble = e.words;
    }
    if (mounted) setState(() => _trouble = trouble);
  }

  void _close() => context.window.closePopup(_id);

  Future<void> _answer(Asking a, bool yes) async {
    if (_answering) return;
    final window = context.window, settings = context.read<SettingsCubit>(), devices = context.read<DevicesCubit>();
    setState(() => _answering = true);
    final ok = await window.did(_access.answer(a, yes: yes, viewOnly: _viewOnly));
    if (mounted) _close();
    if (!ok) return;
    final fresh = devices.state.where((d) => !_known.contains(d.id)).firstOrNull;
    if (yes && fresh != null) settings.set(DeviceSettings.selected, fresh.id);
    window.toast(yes ? 'Paired ${a.name}' : '${a.name} was turned away.', bad: !yes);
  }

  void _copy(String text, String said) {
    Clipboard.setData(ClipboardData(text: text));
    context.window.toast(said);
  }

  static String _bare(String code) => code.replaceAll(RegExp(r'[^A-Za-z0-9]'), '').toUpperCase();

  /// The code that was typed, or the one in a link.
  String get _given => _bare(_code.text.isEmpty ? _linkCode(_address.text) : _code.text);

  static String _linkCode(String text) {
    final link = Uri.tryParse(text.trim());
    return link?.scheme == 'playdown' ? link!.queryParameters['c'] ?? '' : '';
  }

  void _join() {
    final ok = _given.length == 8 && _address.text.trim().isNotEmpty;
    setState(() {
      _wrong = !ok;
      if (ok) _step = _Step.join;
    });
  }

  void _ask() {
    setState(() => _step = _Step.code);
    unawaited(context.window.did(_access.join(_address.text, _given)));
  }

  /// How asking the other computer goes on.
  void _joining(Joining? j) {
    if (j == null || !j.done && j.end != JoinEnd.code) return;
    scheduleMicrotask(() {
      if (!mounted) return;
      if (j.done) {
        context.window.toast(j.name.isEmpty ? 'Joined' : 'Joined ${j.name}');
        return _close();
      }
      setState(() => _wrong = true);
      _access.unjoin();
    });
  }

  /// Devices that came in while this is open and were not asked about: browsers.
  void _welcome(List<Device> all) {
    for (final d in all) {
      if (_known.contains(d.id) || _answering) continue;
      _known.add(d.id);
      final window = context.window;
      if (!d.isComputer) scheduleMicrotask(() => window.toast('Paired ${d.name}'));
    }
  }

  @override
  Widget build(BuildContext context) {
    final access = context.watch<AccessCubit>().state;
    _joining(access.joining);
    _welcome(context.watch<DevicesCubit>().state);
    if (access.code != _shown) {
      _shown = access.code;
      _left = _shown?.seconds ?? 0;
    }
    if (access.joining case final j? when j.end != JoinEnd.code) return _joiningStep(j);
    if (_step == _Step.code && access.asking != null) return _requestStep(access.asking!);
    return _stepOf(context, access);
  }

  Widget _stepOf(BuildContext context, Access access) => switch (_step) {
    _Step.code => _codeStep(context, access),
    _Step.https => DialogFrame(
      title: httpsQuestion,
      actions: [
        Btn('Cancel', small: true, onTap: () => setState(() => _step = _Step.code)),
        Btn(
          'Turn on',
          small: true,
          kind: BtnKind.primary,
          onTap: () {
            context.read<SettingsCubit>().set(DeviceSettings.https, true);
            setState(() => _step = _Step.code);
          },
        ),
      ],
      child: Text(httpsNote, style: Tx.row),
    ),
    _Step.join => _joinStep(context),
  };

  Widget _joiningStep(Joining j) {
    final who = j.name.isEmpty ? 'the other computer' : j.name, starts = j.name.isEmpty ? 'The other computer' : who;
    if (j.end == null) {
      return DialogFrame(
        title: j.confirm.isEmpty ? 'Connecting to $who…' : 'Approve on $who',
        actions: [Btn('Cancel', small: true, onTap: _close)],
        child: j.confirm.isEmpty
            ? Text('It has to be on, with remote access.', style: Tx.row)
            : _Number(j.confirm, '$starts shows the same number.'),
      );
    }
    return DialogFrame(
      title: switch (j.end!) {
        JoinEnd.denied => '$starts said no',
        JoinEnd.timeout => 'Nobody answered on $who',
        JoinEnd.full => '$starts is full',
        JoinEnd.unreachable => '$starts did not answer',
        JoinEnd.fingerprint || JoinEnd.code => 'This is another computer',
        JoinEnd.busy => '$starts is busy',
        JoinEnd.self => 'That is this Mac',
        JoinEnd.update => 'Update Playdown on $who',
      },
      actions: [
        Btn('Close', small: true, onTap: _close),
        Btn('Try again', small: true, kind: BtnKind.primary, onTap: _access.unjoin),
      ],
      child: Text(switch (j.end!) {
        JoinEnd.fingerprint => 'It is not the one the link was made on. Copy a new link there. The code was not sent.',
        JoinEnd.full => 'A master has 8 computers at most.',
        JoinEnd.unreachable => 'Check the address, and that remote access is on there.',
        JoinEnd.busy => 'Another computer is asking to join it. Answer that one first.',
        JoinEnd.self => 'Copy the link on the other computer.',
        JoinEnd.update => 'It is too old for this Mac.',
        _ => 'This Mac has not joined, and nothing changed.',
      }, style: Tx.row),
    );
  }

  Widget _codeStep(BuildContext context, Access access) {
    final devices = context.watch<DevicesCubit>().state;
    final settings = context.watch<SettingsCubit>();
    final group = context.read<Caps>().group;
    final code = access.code, live = settings.get(DeviceSettings.remote) && code != null && _left > 0;
    final master = devices.where((d) => d.isMaster).firstOrNull;
    final alone = devices.where((d) => d.isComputer).length == 1;
    final body = Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        if (master != null)
          Text('This Mac has joined ${master.name}. Pair devices there.', style: Tx.row)
        else if (!settings.get(DeviceSettings.remote))
          Row(
            children: [
              Expanded(child: Text('Remote access is off, so there is no code.', style: Tx.row)),
              Btn(
                'Turn on',
                small: true,
                onTap: () {
                  settings.set(DeviceSettings.remote, true);
                  _open();
                },
              ),
            ],
          )
        else if (code == null || access.trouble.isNotEmpty)
          Text(
            [access.trouble, _trouble].firstWhere((t) => t.isNotEmpty, orElse: () => 'Waiting for Tailscale…'),
            style: Tx.row,
          )
        else if (_left == 0)
          Row(
            children: [
              Expanded(child: Text('The code expired.', style: Tx.row)),
              Btn('New code', small: true, kind: BtnKind.primary, onTap: _open),
            ],
          )
        else
          Row(
            crossAxisAlignment: CrossAxisAlignment.start,
            spacing: 16,
            children: [
              _Qr(code.qr),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text('Pairing code of this Mac', style: Tx.small),
                    Text(code.code, style: mono(28, w: FontWeight.w500, line: 38, spacing: 1)),
                    const SizedBox(height: 6),
                    Text('Address', style: Tx.small),
                    Row(
                      children: [
                        Expanded(
                          child: Text(access.address, style: mono(12), maxLines: 1, overflow: TextOverflow.ellipsis),
                        ),
                        Btn('Copy', small: true, onTap: () => _copy(access.address, 'Address copied')),
                      ],
                    ),
                    const SizedBox(height: 10),
                    Text('Open for ${_left ~/ 60}:${'${_left % 60}'.padLeft(2, '0')}', style: ui(12)),
                  ],
                ),
              ),
            ],
          ),
        if (live && master == null) ...[
          const SizedBox(height: 10),
          Text('For the Playdown app: scan it, or type the address and code.', style: Tx.small),
          ..._line(),
          _Way(
            'Browser',
            note: !settings.get(DeviceSettings.https)
                ? 'Needs HTTPS through Tailscale'
                : access.webTrouble.isNotEmpty
                ? access.webTrouble
                : code.browserCode.isEmpty
                ? 'Getting a certificate…'
                : access.web,
            children: settings.get(DeviceSettings.https) && code.browserCode.isEmpty
                ? const []
                : settings.get(DeviceSettings.https)
                ? [
                    Text(code.browserCode, style: mono(17, w: FontWeight.w500)),
                    Btn(
                      'Copy link',
                      small: true,
                      onTap: () {
                        _copy(code.browserLink, 'Link copied');
                        _access.linkCopied();
                      },
                    ),
                  ]
                : [Btn('Turn on…', small: true, onTap: () => setState(() => _step = _Step.https))],
          ),
          if (group) ...[
            const SizedBox(height: 10),
            _Way(
              'Computer',
              note: 'Joins with the code above. This Mac becomes its master',
              children: [Btn('Copy link', small: true, onTap: () => _copy(code.computerLink, 'Link copied'))],
            ),
          ],
        ],
        // A Mac that has computers of its own cannot join another one.
        if (alone) ...[
          ..._line(),
          Row(
            children: [
              Expanded(child: Text('Join another computer', style: group ? Tx.strong : Tx.rowMuted)),
              if (!group) const Tag.soon(),
            ],
          ),
        ],
        if (alone && group) ...[
          const SizedBox(height: 8),
          Row(
            spacing: 8,
            children: [
              Expanded(
                child: Field(controller: _address, hint: 'Link or address', name: 'Link or address'),
              ),
              SizedBox(
                width: 92,
                child: Field(controller: _code, hint: 'Code', name: 'Code', onSubmitted: (_) => _join()),
              ),
              Btn('Join', onTap: _join),
            ],
          ),
          if (_wrong) ...[
            const SizedBox(height: 6),
            Text('That code is wrong or has expired. Check it on the other computer.', style: ui(12, color: Ink.bad)),
          ],
        ],
        const SizedBox(height: 12),
        Align(
          alignment: Alignment.centerRight,
          child: Btn('Done', small: true, onTap: _close),
        ),
      ],
    );
    return PointedBox(side: PointSide.right, width: 456, title: 'Pair a device', child: body);
  }

  static List<Widget> _line() => [
    const SizedBox(height: 12),
    Container(height: 1, color: PdColors.border),
    const SizedBox(height: 12),
  ];

  Widget _requestStep(Asking d) => DialogFrame(
    title: d.isComputer ? 'Let “${d.name}” join?' : 'Let “${d.name}” connect?',
    actions: [
      Btn('Deny', small: true, onTap: () => _answer(d, false)),
      Btn('Approve', small: true, kind: BtnKind.primary, onTap: () => _answer(d, true)),
    ],
    child: Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Text(d.about, style: Tx.rowMuted),
        const SizedBox(height: 10),
        _Number(d.confirm, 'Approve only if “${d.name}” shows the same number.'),
        const SizedBox(height: 12),
        if (d.isComputer)
          Text('This Mac and its devices can open it. It cannot open this Mac.', style: Tx.row)
        else
          Row(
            spacing: 10,
            children: [
              Expanded(child: Text('Access', style: Tx.row)),
              Seg(
                small: true,
                name: 'Access',
                items: const [SegItem('Everything'), SegItem('View only')],
                index: _viewOnly ? 1 : 0,
                onPick: (i) => setState(() => _viewOnly = i == 1),
              ),
            ],
          ),
      ],
    ),
  );

  Widget _joinStep(BuildContext context) {
    final names = [
      for (final d in context.read<DevicesCubit>().state)
        if (!d.isComputer) d.name,
    ];
    final one = names.length == 1, who = _access.whoAt(_address.text), it = who.isEmpty ? 'that computer' : who;
    return DialogFrame(
      title: who.isEmpty ? 'Join this computer?' : 'Join “$who”?',
      actions: [
        Btn('Cancel', small: true, onTap: _close),
        Btn('Join', small: true, kind: BtnKind.primary, onTap: _ask),
      ],
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.start,
        spacing: 6,
        children: [
          Text(
            '${who.isEmpty ? 'It' : who} becomes the master. It and its devices can open this Mac. '
            'Playdown on this Mac can no longer open other computers.',
          ),
          if (names.isNotEmpty)
            Text(
              '${one ? names.first : '${names.take(names.length - 1).join(', ')} and ${names.last}'} '
              '${one ? 'loses' : 'lose'} access to this Mac. Pair ${one ? 'it' : 'them'} with $it.',
              style: ui(12.5, color: Ink.warn),
            ),
        ],
      ),
    );
  }
}

/// Another way in, on one line under the code.
class _Way extends StatelessWidget {
  const _Way(this.title, {required this.note, required this.children});

  final String title, note;
  final List<Widget> children;

  @override
  Widget build(BuildContext context) => Row(
    spacing: 10,
    children: [
      Expanded(
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(title, style: Tx.strong),
            Text(note, style: Tx.small, maxLines: 1, overflow: TextOverflow.ellipsis),
          ],
        ),
      ),
      ...children,
    ],
  );
}

class _Number extends StatelessWidget {
  const _Number(this.number, this.note);

  final String number, note;

  @override
  Widget build(BuildContext context) => Column(
    mainAxisSize: MainAxisSize.min,
    crossAxisAlignment: CrossAxisAlignment.start,
    children: [
      Text('Confirmation number', style: Tx.small),
      Text(number, style: mono(28, w: FontWeight.w500, line: 38, spacing: 1)),
      Text(note, style: ui(12.5, color: PdColors.softText)),
    ],
  );
}

class _Qr extends StatelessWidget {
  const _Qr(this.rows);

  final List<String> rows;

  @override
  Widget build(BuildContext context) => Semantics(
    label: 'Pairing code as a picture',
    child: Container(
      width: 148,
      height: 148,
      padding: const EdgeInsets.all(11.5),
      decoration: BoxDecoration(color: const Color(0xFFFFFFFF), borderRadius: BorderRadius.circular(8)),
      child: CustomPaint(painter: _QrPainter(rows)),
    ),
  );
}

class _QrPainter extends CustomPainter {
  const _QrPainter(this.rows);

  final List<String> rows;

  @override
  void paint(Canvas canvas, Size size) {
    final cell = size.width / rows.length, ink = Paint();
    // Hard edges, so that no light shows between two dark squares.
    ink
      ..isAntiAlias = false
      ..color = const Color(0xFF0D1117);
    for (final (y, row) in rows.indexed) {
      for (var x = 0; x < row.length; x++) {
        if (row[x] == '#') canvas.drawRect(Rect.fromLTWH(x * cell, y * cell, cell, cell), ink);
      }
    }
  }

  @override
  bool shouldRepaint(_QrPainter old) => old.rows != rows;
}
