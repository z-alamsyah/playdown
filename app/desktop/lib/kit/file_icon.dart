// File type and folder icons, 16 pixels, by the full name of the file.

import 'package:flutter/widgets.dart';

import 'icon.dart';

/// The icon of a file: `FileIcon('paging.ts')`. A path works too.
class FileIcon extends StatelessWidget {
  const FileIcon(this.name, {super.key, this.size = 16});

  final String name;
  final double size;

  @override
  Widget build(BuildContext context) => ExcludeSemantics(
    child: CustomPaint(size: Size.square(size), painter: _FilePainter(fileType(name))),
  );
}

enum FileType { ts, md, json, yaml, html, git, image, svg, sheet, shell, page }

FileType fileType(String path) {
  final name = path.substring(path.lastIndexOf('/') + 1).toLowerCase();
  if (name.startsWith('.git')) return FileType.git;
  if (name.startsWith('.env')) return FileType.page;
  return switch (name.substring(name.lastIndexOf('.') + 1)) {
    'ts' || 'tsx' => FileType.ts,
    'md' || 'markdown' || 'mdx' => FileType.md,
    'json' => FileType.json,
    'yaml' || 'yml' => FileType.yaml,
    'html' || 'htm' => FileType.html,
    'png' || 'jpg' || 'jpeg' || 'gif' || 'webp' || 'avif' || 'ico' => FileType.image,
    'svg' => FileType.svg,
    'csv' || 'xls' || 'xlsx' || 'tsv' => FileType.sheet,
    'sh' || 'zsh' || 'bash' => FileType.shell,
    _ => FileType.page,
  };
}

class _FilePainter extends CustomPainter {
  const _FilePainter(this.type);

  final FileType type;

  static const _dark = Color(0xFF1C2733), _white = Color(0xFFFFFFFF);

  static final _page = svgPath('M14 3.5H7a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8.5l-5-5z');
  static final _fold = svgPath('M14 3.5V8.5H19');
  static final _angles = svgPath('m9.8 9-3 3 3 3M14.2 9l3 3-3 3');
  static final _hill = svgPath('m5.8 16.6 3.7-3.7 2.7 2.7 2.3-2.3 3.7 3.3');
  static final _prompt = svgPath('m7.5 9 3 3-3 3M12.5 15.5H17');
  static final _ticks = svgPath(
    'M12 6.6v2M12 15.4v2M6.6 12h2M15.4 12h2M8.2 8.2l1.4 1.4M14.4 14.4l1.4 1.4M15.8 8.2l-1.4 1.4M9.6 14.4l-1.4 1.4',
  );

  @override
  void paint(Canvas canvas, Size size) {
    canvas.scale(size.width / 24);
    Paint line(Color c, double w) => Paint()
      ..color = c
      ..style = PaintingStyle.stroke
      ..strokeWidth = w
      ..strokeCap = StrokeCap.round
      ..strokeJoin = StrokeJoin.round;
    void box(int color) => canvas.drawRRect(
      RRect.fromRectAndRadius(const Rect.fromLTWH(3, 3.5, 18, 17), const Radius.circular(3.5)),
      Paint()..color = Color(color),
    );
    void word(String s, Color c, [double size = 8.5]) {
      final t = TextPainter(
        text: TextSpan(
          text: s,
          style: TextStyle(fontFamily: 'CupertinoSystemText', fontSize: size, fontWeight: FontWeight.w800, color: c),
        ),
        textDirection: TextDirection.ltr,
      )..layout();
      final base = t.computeDistanceToActualBaseline(TextBaseline.alphabetic);
      t.paint(canvas, Offset(12 - t.width / 2, 15.3 - base));
      t.dispose();
    }

    switch (type) {
      case FileType.ts:
        box(0xFF0288D1);
        word('TS', _white);
      case FileType.md:
        box(0xFF42A5F5);
        word('M↓', _white);
      case FileType.json:
        box(0xFFFBC02D);
        word('{}', _dark);
      case FileType.yaml:
        box(0xFFFF5252);
        word('Y', _white);
      case FileType.html:
        box(0xFFE44D26);
        canvas.drawPath(_angles, line(_white, 1.7));
      case FileType.git:
        box(0xFF78909C);
        canvas
          ..drawCircle(const Offset(12, 12), 2.2, line(_white, 1.5))
          ..drawPath(_ticks, line(_white, 1.5));
      case FileType.image:
        box(0xFF26A69A);
        canvas
          ..drawCircle(const Offset(9.2, 9.6), 1.5, Paint()..color = _white)
          ..drawPath(_hill, line(_white, 1.6));
      case FileType.svg:
        box(0xFFFFB300);
        word('SVG', _dark, 6.5);
      case FileType.sheet:
        box(0xFF43A047);
        word('X', _white);
      case FileType.shell:
        box(0xFF4CAF50);
        canvas.drawPath(_prompt, line(_white, 1.7));
      case FileType.page:
        canvas
          ..drawPath(_page, Paint()..color = const Color(0xFF8B98A5))
          ..drawPath(_fold, line(const Color(0x8CFFFFFF), 1.4));
    }
  }

  @override
  bool shouldRepaint(_FilePainter old) => old.type != type;
}

/// A folder in the tree, coloured by its name as in the design.
class FolderIcon extends StatelessWidget {
  const FolderIcon(this.name, {super.key, this.size = 16});

  final String name;
  final double size;

  static const _shape =
      'M3 6.5a2 2 0 0 1 2-2h3.6a2 2 0 0 1 1.6.8l.9 1.2H19a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-10z';

  @override
  Widget build(BuildContext context) => PdIcon(
    _shape,
    size: size,
    color: switch (name.substring(name.lastIndexOf('/') + 1)) {
      'docs' => const Color(0xFF42A5F5),
      'public' || 'assets' => const Color(0xFFFFCA28),
      'src' || 'lib' => const Color(0xFF4CAF50),
      'components' => const Color(0xFF7E57C2),
      'tests' || 'test' => const Color(0xFFE57373),
      _ => const Color(0xFF90A4AE),
    },
  );
}
