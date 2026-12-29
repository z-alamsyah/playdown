import assert from "node:assert/strict";
import { TOP, WINDOW, atTop, drawn, earlier, latest } from "../src/lib/claude-ui/window.ts";

const chat = (...rows) => rows.map((n) => ({ rows: Array(n).fill(0) }));

// Short chats are drawn whole; an empty one has nothing to draw.
assert.deepEqual(latest([]), TOP);
assert.equal(drawn([], TOP), 0);
assert.deepEqual(latest(chat(3, 5, 2)), TOP);
assert.equal(drawn(chat(3, 5, 2), TOP), 13, "a message counts as a row");

// Many short turns: cut between turns, about WINDOW rows.
const many = chat(...Array(100).fill(4));
const s = latest(many);
assert.equal(s.row, 0);
assert.ok(drawn(many, s) >= WINDOW && drawn(many, s) <= WINDOW + 5);

// One turn with hundreds of rows: cut inside it.
const long = chat(2, 500);
assert.deepEqual(latest(long, 80), { turn: 1, row: 420 });
assert.equal(drawn(long, { turn: 1, row: 420 }), 81);
// Not a cut that hides only a few rows.
assert.deepEqual(latest(chat(85), 80), TOP);

// Going up always ends at the top, and never skips or goes back.
for (const c of [many, long, chat(0, 0, 0, 300, 0, 7), chat(...Array(400).fill(0))]) {
  let at = latest(c);
  let n = drawn(c, at);
  for (let i = 0; !atTop(at); i++) {
    assert.ok(i < 50, "reaches the top");
    at = earlier(c, at);
    assert.ok(drawn(c, at) > n, "each step draws more");
    n = drawn(c, at);
  }
}

// A start that is no place in the chat anymore (it was cut or replaced).
assert.equal(drawn(chat(1), { turn: 3, row: 0 }), -1);
assert.equal(drawn(chat(1), { turn: 0, row: 9 }), -1);
assert.equal(drawn([], { turn: 1, row: 0 }), -1);
console.log("window: ok");
