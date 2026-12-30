// HTML pages and Mermaid diagrams, in a web view that reaches nothing: a
// policy that forbids every address, and no navigation (proved in
// experiments/e3_desk/lib/preview.dart).

import 'dart:convert';
import 'dart:io' show gzip;

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:playdown_mobile/app/di/di.dart';
import 'package:playdown_mobile/ui/chat/chat.dart' show MarkdownView, MdStyle;
import 'package:webview_flutter/webview_flutter.dart';

import '../kit/kit.dart';

const _closed =
    "<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; script-src 'unsafe-inline'; "
    "style-src 'unsafe-inline'; img-src data:; font-src data:; form-action 'none'\">";

/// Dashes around what the mouse is on; a click tells its words.
const _pick = '''
<style>.pd-over{outline:2px dashed #9a6700!important;outline-offset:2px;cursor:pointer}</style>
<script>(()=>{let o;const c=()=>o&&o.classList.remove('pd-over');
document.addEventListener('mouseover',e=>{c();if(e.target===document.body||e.target===document.documentElement){o=null;return}
o=e.target;o.classList.add('pd-over')});
document.addEventListener('click',e=>{e.preventDefault();e.stopPropagation();if(!o)return;
PD.postMessage(JSON.stringify({text:(o.innerText||o.tagName.toLowerCase()).trim().split('\\n')[0]}))},true)})()</script>''';

/// One page of closed HTML. White without a web view (in tests).
class ClosedPage extends StatefulWidget {
  const ClosedPage(this.html, {super.key, this.onMessage});

  final String html;
  final ValueChanged<Map<String, Object?>>? onMessage;

  static bool get works => WebViewPlatform.instance != null;

  @override
  State<ClosedPage> createState() => _ClosedPageState();
}

class _ClosedPageState extends State<ClosedPage> {
  WebViewController? _web;

  @override
  void initState() {
    super.initState();
    if (ClosedPage.works) _start();
  }

  Future<void> _start() async {
    final c = _web = WebViewController();
    await c.setJavaScriptMode(JavaScriptMode.unrestricted);
    await c.addJavaScriptChannel(
      'PD',
      onMessageReceived: (m) {
        final said = jsonDecode(m.message);
        if (mounted && said is Map) widget.onMessage?.call(said.cast());
      },
    );
    await c.setNavigationDelegate(
      NavigationDelegate(
        onNavigationRequest: (r) => r.url == 'about:blank' ? NavigationDecision.navigate : NavigationDecision.prevent,
      ),
    );
    await c.loadHtmlString(widget.html);
  }

  @override
  void didUpdateWidget(ClosedPage old) {
    super.didUpdateWidget(old);
    if (old.html != widget.html) _web?.loadHtmlString(widget.html);
  }

  @override
  Widget build(BuildContext context) => ColoredBox(
    color: const Color(0xFFFFFFFF),
    child: _web == null ? const SizedBox.expand() : WebViewWidget(controller: _web!),
  );
}

/// An HTML file as a page. [onAnnotate]: a click picks an element.
class HtmlPreview extends StatelessWidget {
  const HtmlPreview(this.source, {super.key, this.onAnnotate});

  final String source;
  final void Function(int line, String quote)? onAnnotate;

  /// The line in the source that has [words], from 1.
  static int lineOf(String source, String words) =>
      source.split('\n').indexWhere((l) => l.contains(words)).clamp(0, 1 << 30) + 1;

  @override
  Widget build(BuildContext context) => ClosedPage(
    // The policy comes first, before anything of the page itself.
    '<!doctype html><html><head>$_closed<meta charset="utf-8">${onAnnotate == null ? '' : _pick}</head>$source</html>',
    onMessage: (m) {
      if (m['text'] case final String text) onAnnotate?.call(lineOf(source, text), text);
    },
  );
}

/// A ```mermaid block. The source as code while the drawing library is not
/// there, and with a line that says why when it cannot be drawn.
class MermaidView extends StatefulWidget {
  const MermaidView(this.fenced, {super.key});

  final String fenced;

  /// Large, so it is read once.
  static final Future<String?> _library = rootBundle
      .load('lib/files/assets/mermaid.min.js.gz')
      .then<String?>(
        (b) => utf8.decode(gzip.decode(Uint8List.sublistView(b))).replaceAll('</script', r'<\/script'),
        onError: (Object _) => null,
      );

  @override
  State<MermaidView> createState() => _MermaidViewState();
}

class _MermaidViewState extends State<MermaidView> {
  double _height = 120;
  String? _wrong;

  String get _code => (widget.fenced.split('\n')..removeAt(0)).where((l) => !l.trimLeft().startsWith('```')).join('\n');

  @override
  void didUpdateWidget(MermaidView old) {
    super.didUpdateWidget(old);
    if (old.fenced != widget.fenced) _wrong = null;
  }

  @override
  Widget build(BuildContext context) {
    context.watch<PaletteCubit>();
    final source = MarkdownView(widget.fenced, style: MdStyle.preview);
    if (!ClosedPage.works) return source;
    if (_wrong != null) {
      return Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        spacing: 6,
        children: [
          Row(
            spacing: 7,
            children: [
              PdIcon(Ic.warn, size: 14, color: Ink.warn),
              Expanded(child: Text(_wrong!, style: Tx.row)),
            ],
          ),
          source,
        ],
      );
    }
    return FutureBuilder(
      future: MermaidView._library,
      builder: (context, js) {
        if (js.data == null) return source;
        final ground = '#${(PdColors.bg.toARGB32() & 0xFFFFFF).toRadixString(16).padLeft(6, '0')}';
        return SizedBox(
          height: _height,
          child: ClosedPage(
            '<!doctype html><html><head>$_closed<meta charset="utf-8">'
            '<style>html,body{overflow:hidden}svg{display:block}</style></head>'
            '<body style="margin:0;background:$ground">'
            '<pre class="mermaid" style="margin:0">${const HtmlEscape().convert(_code)}</pre><script>${js.data}</script>'
            "<script>mermaid.initialize({startOnLoad:false,securityLevel:'strict',theme:'${Ink.isLight ? 'default' : 'dark'}'});"
            "mermaid.run().then(()=>PD.postMessage(JSON.stringify({height:document.querySelector('svg').getBoundingClientRect().height})))"
            '.catch(e=>PD.postMessage(JSON.stringify({error:String(e.str||e.message||e)})))</script></body></html>',
            onMessage: (m) => setState(() {
              if (m['height'] case final num h) _height = h.toDouble() + 4;
              if (m['error'] case final String e) {
                final line = RegExp(r'line (\d+)').firstMatch(e)?[1];
                _wrong = line == null ? 'Diagram error' : 'Diagram error on line $line';
              }
            }),
          ),
        );
      },
    );
  }
}
