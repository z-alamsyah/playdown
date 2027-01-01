// The files that an HTML page is made of, put into the page itself: the web
// view has no network and no disk, so there is nothing else it could read.

import 'dart:convert';

/// A file of a page: what it is, and what is in it.
typedef PagePart = ({String mime, String base64});

/// Reads [path], from the folder of the page. Null: the page does not get it.
typedef ReadPart = Future<PagePart?> Function(String path);

/// What a page asks for by itself. What its scripts fetch later is not there.
class PageParts {
  PageParts(this._read);

  final ReadPart _read;

  /// A page of a whole site must not fill the memory.
  static const _most = 200, _mostSize = 40 << 20;

  final _got = <String, Future<PagePart?>>{};
  int _size = 0;

  /// All that were asked for, also those that are not there (yet).
  Iterable<String> get asked => _got.keys;

  /// A tag with its attributes. What is said in a comment, a script or a style
  /// is no tag.
  static final _tags = RegExp(
    r'''<!--[\s\S]*?-->|(<(script|style)\b(?:"[^"]*"|'[^']*'|[^'">])*>)([\s\S]*?)(?=</\2\s*>|$)|<[a-z](?:"[^"]*"|'[^']*'|[^'">])*>''',
    caseSensitive: false,
  );
  static final _attribute = RegExp(
    r'''(\s)(src|href|xlink:href|poster|srcset|style)(\s*=\s*)("[^"]*"|'[^']*'|[^\s"'>]+)''',
    caseSensitive: false,
  );
  static final _inCss = RegExp(
    r'''/\*[\s\S]*?\*/|url\(\s*("[^"]*"|'[^']*'|[^)"'\s]+)\s*\)|(@import\s+)("[^"]*"|'[^']*')''',
    caseSensitive: false,
  );
  static final _scheme = RegExp(r'^[a-z][a-z0-9+.-]*:', caseSensitive: false);
  static final _isLink = RegExp(r'^<(a|area|base|form|iframe|use)\b', caseSensitive: false);
  static final _isStylesheet = RegExp(r'''\brel\s*=\s*["']?[^"'>]*\b(stylesheet|icon)\b''', caseSensitive: false);

  Future<String> page(String html) => _each(html, _tags, (m) async {
    if (m[1] case final String open) {
      final inside = m[3]!;
      return '${await _tag(open)}${m[2]!.toLowerCase() == 'style' ? await _css(inside, '') : inside}';
    }
    return m[0]!.startsWith('<!--') ? m[0]! : _tag(m[0]!);
  });

  Future<String> _tag(String tag) async {
    // A link leads to another page, and is not followed here.
    if (_isLink.hasMatch(tag)) return tag;
    if (tag.toLowerCase().startsWith('<link') && !_isStylesheet.hasMatch(tag)) return tag;
    return _each(tag, _attribute, (m) async {
      final raw = m[4]!, quoted = raw.startsWith('"') || raw.startsWith("'");
      final said = (quoted ? raw.substring(1, raw.length - 1) : raw).replaceAll('&amp;', '&');
      final now = switch (m[2]!.toLowerCase()) {
        'style' => await _css(said.replaceAll('&quot;', '"'), ''),
        'srcset' => await _set(said),
        _ => await _data(said, ''),
      };
      if (now == null || now == said) return m[0]!;
      return '${m[1]}${m[2]}${m[3]}"${now.replaceAll('&', '&amp;').replaceAll('"', '&quot;')}"';
    });
  }

  /// 'small.png 1x, large.png 2x'
  Future<String> _set(String said) async {
    final all = said.split(RegExp(r',\s+')).map((one) async {
      final parts = one.trim().split(RegExp(r'\s+'));
      return [await _data(parts.first, '') ?? parts.first, ...parts.skip(1)].join(' ');
    });
    return (await Future.wait(all)).join(', ');
  }

  /// [folder]: of the style sheet, which its addresses start from.
  Future<String> _css(String css, String folder, [int depth = 0]) => _each(css, _inCss, (m) async {
    final raw = m[1] ?? m[3];
    if (raw == null) return m[0]!;
    final said = raw.startsWith('"') || raw.startsWith("'") ? raw.substring(1, raw.length - 1) : raw;
    final now = await _data(said, folder, depth + 1);
    return now == null ? m[0]! : '${m[2] ?? ''}url("$now")';
  });

  Future<String?> _data(String address, String folder, [int depth = 0]) async {
    final path = pathOf(address, folder);
    // Style sheets can ask for each other in a ring.
    if (path == null || depth > 4) return null;
    if (_got.length >= _most && !_got.containsKey(path)) return null;
    final part = await (_got[path] ??= _read(path));
    if (part == null || (_size += part.base64.length) > _mostSize) return null;
    var inside = part.base64;
    if (part.mime == 'text/css') {
      final css = utf8.decode(base64Decode(inside), allowMalformed: true);
      final own = path.contains('/') ? path.substring(0, path.lastIndexOf('/') + 1) : '';
      inside = base64Encode(utf8.encode(await _css(css, own, depth)));
    }
    return 'data:${part.mime};base64,$inside';
  }

  /// From the folder of the page; null for an address on the web. '/a.css' is
  /// taken from that folder too, as a page that was built for a site has it.
  static String? pathOf(String address, String folder) {
    final said = address.trim();
    if (said.isEmpty || said.startsWith('#') || said.startsWith('//') || _scheme.hasMatch(said)) return null;
    final bare = said.split(RegExp('[?#]')).first;
    if (bare.isEmpty) return null;
    String plain;
    try {
      plain = Uri.decodeComponent(bare);
    } catch (_) {
      // A name with a % of its own.
      plain = bare;
    }
    final whole = plain.startsWith('/') ? plain.substring(1) : '$folder$plain', parts = <String>[];
    for (final p in whole.split('/')) {
      if (p == '..' && parts.isNotEmpty && parts.last != '..') {
        parts.removeLast();
      } else if (p != '.' && p.isNotEmpty) {
        parts.add(p);
      }
    }
    return parts.isEmpty ? null : parts.join('/');
  }

  static Future<String> _each(String text, RegExp what, Future<String> Function(RegExpMatch m) how) async {
    final all = what.allMatches(text).toList();
    if (all.isEmpty) return text;
    final now = await Future.wait(all.map(how)), out = StringBuffer();
    var at = 0;
    for (final (i, m) in all.indexed) {
      out
        ..write(text.substring(at, m.start))
        ..write(now[i]);
      at = m.end;
    }
    out.write(text.substring(at));
    return '$out';
  }
}
