// The defects of xterm 4.0.0 found in Desktop 0. All fail on the original.
import 'package:flutter_test/flutter_test.dart';
import 'package:xterm/xterm.dart';

String text(Terminal t) => t.buffer.lines.toList().map((l) => l.getText().trimRight()).join('\n').trimRight();
void rows(Terminal t, int from, int to) {
  for (var i = from; i <= to; i++) {
    t.write('row $i\r\n');
  }
}

void main() {
  test('a line knows its place after the scrollback is cleared', () {
    final t = Terminal(maxLines: 100)..resize(20, 5);
    rows(t, 1, 50);
    t.write('\x1b[H\x1b[2J\x1b[3Jone\r\ntwo');
    for (var i = 0; i < t.buffer.lines.length; i++) {
      expect(t.buffer.lines[i].index, i);
    }
    final a = t.buffer.createAnchor(0, 0), b = t.buffer.createAnchor(3, 0);
    expect(t.buffer.getText(BufferRangeLine(a.offset, b.offset)), 'one');
  });

  test('a full buffer keeps its order when the width changes', () {
    final t = Terminal(maxLines: 30)..resize(20, 5);
    rows(t, 1, 47);
    final before = text(t);
    t.resize(40, 5);
    expect(text(t), before);
    t.resize(12, 5);
    expect(text(t), before);
  });

  test('columns a program jumped over are spaces', () {
    final t = Terminal()..resize(40, 5);
    t.write('Trust\x1b[1Cthis\x1b[1Cfolder?');
    expect(t.buffer.lines[0].getText(), 'Trust this folder?');
    t.write('\r\n中文 ok');
    expect(t.buffer.lines[1].getText(), '中文 ok');
  });

  test('a keyboard setting is not a text style', () {
    final t = Terminal()..write('\x1b[>4;2mplain');
    expect(t.buffer.lines[0].getAttributes(0), 0);
  });
}
