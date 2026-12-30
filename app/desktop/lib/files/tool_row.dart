// The row over an open file: Edit | Preview, where it is, and its tools.

import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';

import '../kit/kit.dart';
import '../state/links.dart';
import '../state/files.dart';
import '../state/window.dart';
import 'file_pane.dart';
import 'json_text.dart';
import 'outline.dart';

class FileToolRow extends StatelessWidget {
  const FileToolRow({super.key, required this.path, required this.view, required this.width, required this.onChange});

  final String path;
  final FileView view;
  final double width;
  final void Function(FileView Function(FileView v) how) onChange;

  @override
  Widget build(BuildContext context) {
    final type = fileType(path), window = context.window;
    final image = type == FileType.image, page = view.preview && type == FileType.html;
    final seg = hasPreview(path), bare = width < (seg ? 420 : 330);
    final json = type == FileType.json;
    // The words of the buttons, and 'Edit | Preview'.
    final used = (seg ? 122 : 6) + (image ? 0 : (bare ? 100 : 250)) + (json ? 130 : 0);
    final place = context.win((w) => w.place);
    return Container(
      height: Sz.toolRow,
      padding: const EdgeInsets.symmetric(horizontal: 8),
      decoration: BoxDecoration(
        border: Border(bottom: BorderSide(color: Ink.line)),
      ),
      child: Row(
        children: [
          if (seg)
            Seg(
              name: 'View',
              small: true,
              items: const [SegItem('Edit'), SegItem('Preview')],
              index: view.preview ? 1 : 0,
              onPick: (i) => onChange((v) => v.copyWith(preview: i == 1)),
            ),
          Expanded(
            child: width - used < 120
                ? const SizedBox.shrink()
                : Padding(
                    padding: const EdgeInsets.only(left: 10, right: 8),
                    child: _Crumbs(
                      path: path,
                      symbol: view.outline && !view.preview && width > 640
                          ? outlineOf(
                              path,
                              context.select((FilesCubit f) => f.of(place).text(path)) ?? '',
                            ).where((o) => o.line <= view.line).lastOrNull?.name
                          : null,
                    ),
                  ),
          ),
          if (json && !bare && width > 420) ...[
            Btn('Format', small: true, kind: BtnKind.flat, onTap: () => rewriteJson(window, context.read, path)),
            Btn(
              'Minify',
              small: true,
              kind: BtnKind.flat,
              onTap: () => rewriteJson(window, context.read, path, small: true),
            ),
          ],
          if (!image) ...[
            ToolBtn(
              'Annotate',
              Ic.addcomment,
              bare: bare,
              keys: '⇧⌘A',
              on: view.annotate,
              onTap: () => onChange((v) => v.copyWith(annotate: !v.annotate)),
            ),
            if (page)
              ToolBtn(
                'Open in browser',
                Ic.external,
                bare: bare || width < 520,
                onTap: () => openInItsApp(context.deps, window, place!, path),
              )
            else ...[
              ToolBtn(
                'Find',
                Ic.search,
                bare: bare,
                keys: '⌘F',
                on: view.find,
                onTap: () => onChange((v) => v.copyWith(find: !v.find)),
              ),
              ToolBtn(
                'Outline',
                Ic.list,
                bare: bare,
                keys: '⇧⌘O',
                on: view.outline && !view.annotate,
                onTap: () => onChange((v) => v.copyWith(outline: v.annotate || !v.outline, annotate: false)),
              ),
            ],
          ],
        ],
      ),
    );
  }
}

/// src › api › paging.ts › listOrders
class _Crumbs extends StatelessWidget {
  const _Crumbs({required this.path, this.symbol});

  final String path;
  final String? symbol;

  @override
  Widget build(BuildContext context) {
    final parts = path.split('/').where((s) => s.isNotEmpty).toList(), place = context.win((w) => w.place);
    final folders = parts.length == 1 ? [place?.name ?? ''] : parts.sublist(0, parts.length - 1);
    final last = ui(12, w: FontWeight.w500);
    Widget next() => Padding(
      padding: const EdgeInsets.symmetric(horizontal: 4),
      child: PdIcon(Ic.right, size: 12, color: Ink.muted),
    );
    return Semantics(
      label: path,
      excludeSemantics: true,
      child: LayoutBuilder(
        builder: (context, box) {
          // The name matters most: without room the folders go.
          final names = (parts.last.length + (symbol?.length ?? 0)) * 7.5 + (symbol == null ? 20 : 40);
          final roomy = box.maxWidth - names > folders.length * 34;
          return Row(
            children: [
              if (roomy)
                Flexible(
                  child: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      for (final f in folders) ...[
                        Flexible(
                          child: Text(
                            f,
                            style: ui(12, color: Ink.muted),
                            maxLines: 1,
                            overflow: TextOverflow.ellipsis,
                          ),
                        ),
                        next(),
                      ],
                    ],
                  ),
                ),
              FileIcon(path, size: 14),
              const SizedBox(width: 5),
              roomy
                  ? Text(parts.last, style: last, maxLines: 1, overflow: TextOverflow.ellipsis)
                  : Flexible(
                      child: Text(parts.last, style: last, maxLines: 1, overflow: TextOverflow.ellipsis),
                    ),
              if (symbol != null) ...[next(), Text(symbol!, style: last, maxLines: 1)],
            ],
          );
        },
      ),
    );
  }
}
