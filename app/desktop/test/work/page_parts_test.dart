// An HTML page with the files beside it: put into the page, as it reaches nothing.

import 'dart:convert';

import 'package:flutter_test/flutter_test.dart';
import 'package:playdown_desktop/data/models.dart';
import 'package:playdown_desktop/files/page_parts.dart';
import 'package:playdown_desktop/files/web_view.dart' show ClosedPage;
import 'package:playdown_desktop/state/files.dart';

import '../support/harness.dart';

String _b64(String text) => base64Encode(utf8.encode(text));

void main() {
  const disk = {
    'site.css': ('text/css', 'body{background:url(img/a.png)} @import "css/more.css"; /* url(no.png) */'),
    'css/more.css': ('text/css', "p{background:url('../img/a.png?v=2')} @import url(more.css);"),
    'app.js': ('text/javascript', 'go()'),
    'img/a.png': ('image/png', 'PNG'),
    'img/with space.png': ('image/png', 'SPACE'),
  };
  late PageParts parts;
  setUp(() {
    parts = PageParts((path) async {
      final (mime, text) = disk[path] ?? ('', '');
      return mime.isEmpty ? null : (mime: mime, base64: _b64(text));
    });
  });
  final png = 'data:image/png;base64,${_b64('PNG')}';

  test('scripts, pictures and sets of them', () async {
    expect(
      await parts.page(
        '<script defer src="./app.js?x=1"></script><IMG alt="a>b" src=img/a.png><img src=\'/img/a.png\'>',
      ),
      '<script defer src="data:text/javascript;base64,${_b64('go()')}"></script>'
      '<IMG alt="a>b" src="$png"><img src="$png">',
    );
    expect(
      await parts.page('<img srcset="img/a.png 1x, gone.png 2x" src="img/with%20space.png">'),
      '<img srcset="$png 1x, gone.png 2x" src="data:image/png;base64,${_b64('SPACE')}">',
    );
    expect(await parts.page('<p style="background:url(\'img/a.png\')">'), contains(png));
    // Each file is read once.
    expect(parts.asked.toSet().length, parts.asked.length);
  });

  test('a style sheet brings its own files, from its own folder', () async {
    String inside(String s) => utf8.decode(base64Decode(RegExp('text/css;base64,([^"]+)').firstMatch(s)![1]!));
    final page = await parts.page('<link rel="stylesheet" href="site.css"><style>b{background:url(img/a.png)}</style>');
    expect(page, contains('<style>b{background:url("$png")}</style>'));
    final site = inside(page);
    expect(site, startsWith('body{background:url("$png")} @import url("data:text/css'));
    expect(site, endsWith('/* url(no.png) */'));
    expect(inside(site), startsWith('p{background:url("$png")}'));
    expect(parts.asked, isNot(contains('no.png')));
  });

  test('what is no file of the page stays as it is', () async {
    const page =
        '<!-- <img src="img/a.png"> --><a href="other.html">x</a><img src="https://example.com/a.png">'
        '<img src="//example.com/a.png"><img src="data:image/png;base64,AA=="><script>s = \'<img src="img/a.png">\'</script>'
        '<link rel="preload" href="app.js"><img src="gone.png"><svg><use href="#a"/></svg>';
    expect(await parts.page(page), page);
    expect(parts.asked, ['gone.png']);
    expect(PageParts.pathOf('../x/./y.png', 'a/b/'), 'a/x/y.png');
    expect(PageParts.pathOf('../../x.png', 'a/'), '../x.png');
    expect(PageParts.pathOf('100%.png', ''), '100%.png');
  });

  testWindow('the preview has them, and follows them on disk', (t) async {
    const place = Place('mac', '~/code/other');
    final app = await pumpWindow(t, place: place), files = app.read<FilesCubit>();
    files
      ..create(place, 'site/index.html', text: '<link rel=stylesheet href=look.css><h1>Shop</h1>')
      ..create(place, 'site/look.css', text: 'h1{color:red}');
    app.window
      ..openFile('site/index.html')
      ..changeFile('site/index.html', (v) => v.copyWith(preview: true));
    await app.settle();
    String page() => t.widget<ClosedPage>(find.byType(ClosedPage)).html;
    expect(page(), contains(_b64('h1{color:red}')));
    expect(page(), contains("default-src 'none'"));
    files
      ..took(place, 'site/look.css', 'h1{color:blue}')
      ..touched.add((place, 'site/look.css'));
    await t.pump(const Duration(milliseconds: 400));
    await app.settle();
    expect(page(), contains(_b64('h1{color:blue}')));
  });
}
