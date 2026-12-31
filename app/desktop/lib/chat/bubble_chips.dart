// What was sent with a message, in its bubble: the same chips as in the message
// field before it was sent (the phone's Composer, _AttachChip).

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/icons.dart' show PdIcons;
import 'package:playdown_mobile/ui/chat/composer.dart' show ComposerAttachment;
import 'package:playdown_mobile/ui/chat/pictures.dart' show BubbleAttachments;
import 'package:playdown_mobile/ui/chrome/screen_image.dart' show sizedPicture;

import '../kit/kit.dart';

/// For ChatLook.attachments.
Widget bubbleChips(BuildContext context, BubbleAttachments all) => Wrap(
  alignment: WrapAlignment.end,
  spacing: 6,
  runSpacing: 6,
  children: [
    // The engine does not tell the name of a picture.
    for (final (n, bytes) in all.pictures.indexed)
      _Chip(
        ComposerAttachment(
          label: 'Picture',
          thumb: bytes,
          onOpen: all.onOpen == null ? null : () => all.onOpen!(n, bytes),
        ),
      ),
    for (final f in all.files)
      _Chip(ComposerAttachment(label: f.substring(f.lastIndexOf('/') + 1), icon: PdIcons.file)),
  ],
);

class _Chip extends StatelessWidget {
  const _Chip(this.a);

  final ComposerAttachment a;

  @override
  Widget build(BuildContext context) {
    final icon = Icon(a.icon, size: 16, color: PdColors.muted), thumb = a.thumb;
    final chip = Container(
      height: 40,
      padding: const EdgeInsets.only(left: 8, right: 10),
      decoration: BoxDecoration(color: PdColors.highest, borderRadius: BorderRadius.circular(10)),
      child: Row(
        mainAxisSize: MainAxisSize.min,
        spacing: 6,
        children: [
          if (thumb == null)
            icon
          else
            ClipRRect(
              borderRadius: BorderRadius.circular(4),
              child: Image(
                image: sizedPicture(context, thumb, size: const Size.square(26), zoom: 2),
                width: 26,
                height: 26,
                fit: BoxFit.cover,
                gaplessPlayback: true,
                errorBuilder: (_, _, _) => icon,
              ),
            ),
          Text(a.shortLabel, maxLines: 1, style: ui(12.5, color: PdColors.text)),
        ],
      ),
    );
    final open = a.onOpen;
    if (open == null) return a.shortLabel == a.label ? chip : Tip(a.label, child: chip);
    return Semantics(
      button: true,
      label: 'Open picture',
      excludeSemantics: true,
      child: MouseRegion(
        cursor: SystemMouseCursors.click,
        child: GestureDetector(onTap: open, child: chip),
      ),
    );
  }
}
