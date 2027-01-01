// The arrows up and down in the message field (lib/chat/recall.dart), apart
// from the keys: test/keyboard_test.dart.

import 'package:flutter_test/flutter_test.dart';
import 'package:playdown_desktop/chat/recall.dart';
import 'package:playdown_mobile/data/sync/models.dart' show ChatView, SyncTurn;

void main() {
  List<Sent> chat(List<Map<String, Object?>> turns) => sentIn(
    ChatView(
      chat: 'one',
      turns: [for (final (i, t) in turns.indexed) SyncTurn(ix: i, h: '$i', json: t)],
    ),
  );

  test('what was sent: once in a row, not from the menus, never without its end', () {
    final cut = '${'a' * 6000}…';
    expect(
      chat([
        {'u': 'one'},
        {'u': ' one '},
        {'rows': const []},
        {'u': '/model opus', 'c': '/model'},
        {'u': '/compact', 'c': '/compact'},
        {'u': cut},
        {'u': 'one'},
      ]),
      [(0, 'one'), (4, '/compact'), (6, 'one')],
    );
  });

  test('on into what is loaded meanwhile', () {
    final r = Recall();
    var asked = 0;
    String? up(String field, List<Sent> sent) => r.step(field, up: true, sent: sent, older: () => asked++);
    final part = [(8, 'eight'), (9, 'nine')], all = [(6, 'six'), (7, 'seven'), ...part];
    expect(up('draft', part), 'nine');
    expect(up('nine', part), 'eight');
    expect(asked, greaterThan(0));
    // Not there yet, then it is.
    expect(up('eight', part), isNull);
    expect([up('eight', all), up('seven', all), up('six', all)], ['seven', 'six', null]);
    String? down(String field) => r.step(field, up: false, sent: all);
    expect([down('six'), down('seven'), down('eight'), down('nine')], ['seven', 'eight', 'nine', 'draft']);
    expect(down('draft'), isNull);
  });

  test('what was not sent stays where it was written', () {
    final r = Recall(), sent = [(0, 'one')];
    r.clear('not sent', sent);
    sent.add((1, 'two'));
    r
      ..clear('nor this', sent)
      ..clear('  ', sent)
      ..clear('two', sent);
    final seen = <String>[];
    for (String? at = ''; at != null;) {
      at = r.step(at, up: true, sent: sent);
      if (at != null) seen.add(at);
    }
    expect(seen, ['nor this', 'two', 'not sent', 'one']);
  });
}
