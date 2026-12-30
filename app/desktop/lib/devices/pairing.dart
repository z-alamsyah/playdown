// The one pairing flow, for every kind of device: a code that runs out, the
// request that comes in, and joining another computer by its code.

import 'dart:async';

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../data/caps.dart';
import '../data/models.dart';
import '../data/sample/data.dart';
import '../dialogs/pointed.dart';
import '../kit/kit.dart';
import '../state/settings.dart';
import '../state/window.dart';
import '../state/work.dart';
import 'device_state.dart';
import 'sample_history.dart' show sampleQr;

const _id = 'pair';

/// Opens [PairDialog]: beside its button on the Devices page, else in the
/// middle of the window.
void openPairing(WindowCubit window) {
  final at = window.state.view == MainView.devices ? window.anchorOf('pair') : null;
  window.open(Popup(_id, anchor: at, dim: at == null, stays: true, (_) => const PairDialog()));
}

enum _Step { code, request, join, waiting }

class PairDialog extends StatefulWidget {
  const PairDialog({super.key});

  @override
  State<PairDialog> createState() => _PairDialogState();
}

class _PairDialogState extends State<PairDialog> {
  static const _open = 300;
  Timer? _tick;
  int _left = _open, _codes = 0, _waits = 3;
  _Step _step = _Step.code;
  bool _viewOnly = false, _wrong = false;
  final _address = TextEditingController(), _code = TextEditingController();

  @override
  void initState() {
    super.initState();
    _tick = Timer.periodic(const Duration(seconds: 1), (_) {
      // The sample: Mac mini says yes after three seconds.
      if (_step == _Step.waiting && --_waits == 0) {
        final deps = context.deps, window = context.window;
        _close();
        return joinMaster(deps, window);
      }
      if (_left == 0 || _step == _Step.request || _step == _Step.waiting) return;
      setState(() {
        _left--;
        // The sample: somebody scans the code after five seconds.
        if (_step == _Step.code && _codes == 0 && _left == _open - 5 && _asking != null) _step = _Step.request;
      });
    });
  }

  @override
  void dispose() {
    _tick?.cancel();
    _address.dispose();
    _code.dispose();
    super.dispose();
  }

  void _close() => context.window.closePopup(_id);

  /// Who asks: the new tablet, and after it a computer that was removed.
  Device? get _asking {
    final devices = context.read<DevicesCubit>();
    if (devices.find(sampleNewDevice.id) == null) return sampleNewDevice;
    if (context.read<Caps>().group && devices.find('studio') == null) {
      return const Device(
        id: 'studio',
        name: 'Studio',
        kind: DeviceKind.desktop,
        state: DeviceState.connected,
        status: 'Connected',
        about: 'Computer · macOS',
        paired: 'Today',
      );
    }
    return null;
  }

  void _answer(Device d, bool yes) {
    final window = context.window, settings = context.read<SettingsCubit>();
    if (yes) {
      context.read<DevicesCubit>().add(d.isComputer ? d : d.copyWith(viewOnly: _viewOnly));
      settings.set(DeviceSettings.selected, d.id);
    }
    _close();
    window.toast(yes ? 'Paired ${d.name}' : '${d.name} was turned away.', bad: !yes);
  }

  void _join() {
    final ok = _code.text.replaceAll(RegExp(r'[^A-Za-z0-9]'), '').length == 8 && _address.text.trim().isNotEmpty;
    setState(() {
      _wrong = !ok;
      if (ok) _step = _Step.join;
    });
  }

  @override
  Widget build(BuildContext context) => switch (_step) {
    _Step.code => _codeStep(context),
    _Step.request => _requestStep(_asking!),
    _Step.join => _joinStep(context),
    _Step.waiting => DialogFrame(
      title: 'Approve on Mac mini',
      actions: [Btn('Cancel', small: true, onTap: _close)],
      child: const _Number('071 936', 'Mac mini shows the same number.'),
    ),
  };

  Widget _codeStep(BuildContext context) {
    final devices = context.watch<DevicesCubit>().state;
    final settings = context.watch<SettingsCubit>();
    final group = context.read<Caps>().group;
    final alone = settings.get(DeviceSettings.master).isEmpty && devices.where((d) => d.isComputer).length == 1;
    final body = Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        if (!settings.get(DeviceSettings.remote))
          Row(
            children: [
              Expanded(child: Text('Remote access is off, so there is no code.', style: Tx.row)),
              Btn('Turn on', small: true, onTap: () => settings.set(DeviceSettings.remote, true)),
            ],
          )
        else if (_left == 0)
          Row(
            children: [
              Expanded(child: Text('The code expired.', style: Tx.row)),
              Btn(
                'New code',
                small: true,
                kind: BtnKind.primary,
                onTap: () => setState(() {
                  _left = _open;
                  _codes++;
                }),
              ),
            ],
          )
        else
          Row(
            crossAxisAlignment: CrossAxisAlignment.start,
            spacing: 16,
            children: [
              const _Qr(),
              Expanded(
                child: Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Text('Pairing code of this Mac', style: Tx.small),
                    Text(
                      _codes.isEven ? samplePairCode : 'M4TR-8HWP',
                      style: mono(28, w: FontWeight.w500, line: 38, spacing: 1),
                    ),
                    const SizedBox(height: 6),
                    Text('Address', style: Tx.small),
                    Row(
                      children: [
                        Expanded(
                          child: Text(samplePairAddress, style: mono(12), maxLines: 1, overflow: TextOverflow.ellipsis),
                        ),
                        Btn(
                          'Copy',
                          small: true,
                          onTap: () {
                            Clipboard.setData(const ClipboardData(text: samplePairAddress));
                            context.window.toast('Address copied');
                          },
                        ),
                      ],
                    ),
                    const SizedBox(height: 10),
                    Text('Open for ${_left ~/ 60}:${'${_left % 60}'.padLeft(2, '0')}', style: ui(12)),
                  ],
                ),
              ),
            ],
          ),
        const SizedBox(height: 10),
        Text(
          'Scan it, or type the address and code.'
          '${group ? ' A computer that joins gets this Mac as its master.' : ''}',
          style: Tx.small,
        ),
        // A Mac that has computers of its own cannot join another one.
        if (alone) ...[
          const SizedBox(height: 14),
          Container(height: 1, color: PdColors.border),
          const SizedBox(height: 12),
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
            Text('That code is not right. Check it on the other computer.', style: ui(12, color: Ink.bad)),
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

  Widget _requestStep(Device d) => DialogFrame(
    title: d.isComputer ? 'Let “${d.name}” join?' : 'Let “${d.name}” connect?',
    actions: [
      Btn('Deny', small: true, onTap: () => _answer(d, false)),
      Btn('Approve', small: true, kind: BtnKind.primary, onTap: () => _answer(d, true)),
    ],
    child: Column(
      mainAxisSize: MainAxisSize.min,
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        Text(d.isComputer ? d.about : 'Tablet · Android app', style: Tx.rowMuted),
        const SizedBox(height: 10),
        _Number(d.isComputer ? '071 936' : '258 204', 'Approve only if “${d.name}” shows the same number.'),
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
    final viewers = context.read<DevicesCubit>().state.where((d) => !d.isComputer).length;
    return DialogFrame(
      title: 'Join “Mac mini”?',
      actions: [
        Btn('Cancel', small: true, onTap: _close),
        Btn('Join', small: true, kind: BtnKind.primary, onTap: () => setState(() => _step = _Step.waiting)),
      ],
      child: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.start,
        spacing: 6,
        children: [
          const Text(
            'Mac mini becomes the master. It and its devices can open this Mac. This Mac cannot open Mac mini.',
          ),
          if (viewers > 0)
            Text(
              '$viewers ${viewers == 1 ? 'device' : 'devices'} paired with this Mac '
              '${viewers == 1 ? 'loses' : 'lose'} access. Pair ${viewers == 1 ? 'it' : 'them'} with Mac mini.',
              style: ui(12.5, color: Ink.warn),
            ),
        ],
      ),
    );
  }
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
  const _Qr();

  @override
  Widget build(BuildContext context) => Semantics(
    label: 'Pairing code as a picture',
    child: Container(
      width: 148,
      height: 148,
      padding: const EdgeInsets.all(11.5),
      decoration: BoxDecoration(color: const Color(0xFFFFFFFF), borderRadius: BorderRadius.circular(8)),
      child: const CustomPaint(painter: _QrPainter()),
    ),
  );
}

class _QrPainter extends CustomPainter {
  const _QrPainter();

  @override
  void paint(Canvas canvas, Size size) {
    final cell = size.width / sampleQr.length, ink = Paint();
    // Hard edges, so that no light shows between two dark squares.
    ink
      ..isAntiAlias = false
      ..color = const Color(0xFF0D1117);
    for (final (y, row) in sampleQr.indexed) {
      for (var x = 0; x < row.length; x++) {
        if (row[x] == '#') canvas.drawRect(Rect.fromLTWH(x * cell, y * cell, cell, cell), ink);
      }
    }
  }

  @override
  bool shouldRepaint(_QrPainter old) => false;
}
