// A picture of a chat, large, over the window: the chat stays visible behind
// it, and a click beside the picture closes it. In the place of the phone's
// own page (DeskNavigator), which is all black and closes only with its ✕.

import 'dart:typed_data';

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/data/sync/chat_sync.dart' show PictureError;
import 'package:playdown_mobile/ui/chat/pictures.dart' show PictureTexts, PictureViewer;
import 'package:playdown_mobile/ui/chrome/screen_image.dart' show screenPicture;

import '../kit/kit.dart';

class PictureRoute<T> extends PopupRoute<T> {
  PictureRoute(this.phone);

  final PictureViewer phone;

  @override
  Color get barrierColor => const Color(0xB8000000);
  @override
  bool get barrierDismissible => true;
  @override
  String get barrierLabel => 'Close picture';
  @override
  Duration get transitionDuration => const Duration(milliseconds: 140);

  @override
  Widget buildPage(BuildContext context, Animation<double> _, Animation<double> _) =>
      FocusScope(autofocus: true, child: _Picture(phone));

  @override
  Widget buildTransitions(BuildContext context, Animation<double> animation, Animation<double> _, Widget child) =>
      FadeTransition(opacity: animation, child: child);
}

class _Picture extends StatefulWidget {
  const _Picture(this.phone);

  final PictureViewer phone;

  @override
  State<_Picture> createState() => _PictureState();
}

class _PictureState extends State<_Picture> {
  final _zoom = TransformationController(), _image = GlobalKey();
  Uint8List? _full;
  String? _error;

  @override
  void initState() {
    super.initState();
    _fetch();
  }

  @override
  void dispose() {
    _zoom.dispose();
    super.dispose();
  }

  Future<void> _fetch() async {
    if (_error != null) setState(() => _error = null);
    try {
      final all = await widget.phone.load();
      if (mounted) setState(() => _full = all);
    } catch (e) {
      final offline = e is PictureError && e.code == 'offline';
      if (mounted) setState(() => _error = offline ? PictureTexts.offline : PictureTexts.failed);
    }
  }

  void _tap(TapUpDetails d) {
    final box = _image.currentContext?.findRenderObject() as RenderBox?;
    if (box == null || !(Offset.zero & box.size).contains(box.globalToLocal(d.globalPosition))) {
      return Navigator.of(context).pop();
    }
    if (_zoom.value.getMaxScaleOnAxis() > 1.01) {
      _zoom.value = Matrix4.identity();
      return;
    }
    const s = 2.5;
    final p = d.localPosition;
    _zoom.value = Matrix4.identity()
      ..translateByDouble(-p.dx * (s - 1), -p.dy * (s - 1), 0, 1)
      ..scaleByDouble(s, s, 1, 1);
  }

  @override
  Widget build(BuildContext context) {
    final src = _full ?? widget.phone.thumb, note = _error ?? (src == null ? PictureTexts.loading : null);
    return Stack(
      children: [
        Positioned.fill(
          child: GestureDetector(
            behavior: HitTestBehavior.opaque,
            onTapUp: _tap,
            child: InteractiveViewer(
              transformationController: _zoom,
              maxScale: 6,
              child: Padding(
                padding: const EdgeInsets.all(48),
                child: Center(
                  child: src == null
                      ? null
                      : ClipRRect(
                          key: _image,
                          borderRadius: BorderRadius.circular(8),
                          child: Image(image: screenPicture(context, src), gaplessPlayback: true),
                        ),
                ),
              ),
            ),
          ),
        ),
        Positioned(
          top: 10,
          right: 12,
          child: DecoratedBox(
            decoration: BoxDecoration(color: PdColors.high, borderRadius: BorderRadius.circular(8)),
            child: IconBtn(Ic.close, 'Close', onTap: () => Navigator.of(context).pop()),
          ),
        ),
        if (note != null)
          Positioned(
            left: 16,
            right: 16,
            bottom: 14,
            child: Column(
              spacing: 8,
              children: [
                Text(note, style: ui(12.5, color: const Color(0xFFE6EDF3))),
                if (_error != null) Btn(PictureTexts.again, small: true, onTap: _fetch),
              ],
            ),
          ),
      ],
    );
  }
}
