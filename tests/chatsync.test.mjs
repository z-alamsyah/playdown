import assert from "node:assert/strict";
import { CidLog, cidOf, firstChanged, haveOf, pageRange, slicePage, stamp, turnHash, windowHashes } from "../src/lib/claude-ui/sync.ts";

// The hash: FNV-1a 32-bit, base 36, the same for the same JSON every time.
assert.equal(turnHash(""), (0x811c9dc5).toString(36), "offset basis for nothing");
assert.equal(turnHash("a"), (0xe40c292c).toString(36), "the published FNV-1a value for 'a'");
const turn = JSON.stringify({ k: "k3", d: true, u: "hi", rows: [{ t: "text", x: "hello" }] });
assert.equal(turnHash(turn), turnHash(JSON.stringify(JSON.parse(turn))), "stable across a rebuild of the same turn");
assert.notEqual(turnHash(turn), turnHash(turn.replace("hello", "hellO")));
assert.match(turnHash("ünïcødé 🙂"), /^[0-9a-z]{1,7}$/);

// Numbering: `ix` is the place in the whole chat, so it moves with the window.
const chat = (n) => Array.from({ length: n }, (_, i) => ({ k: `k${i}`, u: `m${i}` }));
const windowOf = (all, max, prev) => {
  const offset = Math.max(0, all.length - max);
  const objs = all.slice(offset).map((t) => ({ ...t }));
  const turns = objs.map((o) => JSON.stringify(o));
  const from = firstChanged(prev, offset, turns);
  const hs = windowHashes(prev?.hs, from, turns);
  return { offset, turns, hs, from, objs: stamp(objs, offset, hs) };
};
let w = windowOf(chat(30), 50);
assert.equal(w.offset, 0);
assert.deepEqual(w.objs.map((o) => o.ix), [...Array(30).keys()]);
const w2 = windowOf(chat(31), 50, w);
assert.equal(w2.from, 30, "one new turn: only it goes");
assert.deepEqual(w2.hs.slice(0, 30), w.hs, "unchanged turns keep their hash");
w = windowOf(chat(50), 50, w2);
const slid = windowOf(chat(51), 50, w);
assert.equal(slid.offset, 1);
assert.equal(slid.from, 0, "the window moved: everything goes again (older phones need that)");
assert.equal(slid.objs[0].ix, 1);
assert.equal(slid.objs[49].ix, 50);
assert.equal(slid.objs[0].h, w.objs[1].h, "the same turn keeps its hash when the window slides");
assert.equal(slid.objs[0].h, turnHash(JSON.stringify(chat(51)[1])), "h is over the turn without ix/h");

// A turn that changed in place: from there on.
const edited = chat(10);
const before = windowOf(edited, 50);
edited[7] = { ...edited[7], u: "changed" };
const after = windowOf(edited, 50, before);
assert.equal(after.from, 7);
assert.notEqual(after.hs[7], before.hs[7]);
assert.equal(after.hs[8], before.hs[8]);

// `have` from a phone: malformed pairs are left out.
const have = haveOf([[1, "a"], ["2", "b"], [3], [-1, "c"], [4, 5], [6, "x".repeat(40)], [7, "g"]]);
assert.deepEqual([...have], [[1, "a"], [7, "g"]]);
assert.equal(haveOf("nope").size, 0);
assert.equal(haveOf(Array.from({ length: 500 }, (_, i) => [i, "h"])).size, 100, "at most 100 pairs are read");

// Pages: the turns just before `before`, oldest first, at most 100.
const all = chat(230);
const make = (ix) => {
  const o = { ...all[ix] };
  return { o, s: JSON.stringify(o) };
};
let p = slicePage(all.length, 180, 50, new Map(), make);
assert.equal(p.from, 130);
assert.deepEqual(p.turns.map((t) => t.ix), Array.from({ length: 50 }, (_, i) => 130 + i));
assert.equal(p.turns[0].h, turnHash(JSON.stringify(all[130])));
assert.equal(slicePage(all.length, 230, 500, new Map(), make).turns.length, 100, "n is capped at 100");
p = slicePage(all.length, 20, 50, new Map(), make);
assert.deepEqual([p.from, p.turns.length, p.turns[0].ix], [0, 20, 0], "near the top: what is left");
p = slicePage(all.length, 0, 50, new Map(), make);
assert.deepEqual(p, { from: 0, turns: [] }, "before 0: the top was reached");
p = slicePage(all.length, 9999, 10, new Map(), make);
assert.deepEqual([p.from, p.turns.at(-1).ix], [220, 229], "before past the end: the newest");
assert.deepEqual(pageRange(230, 180, 0), { lo: 179, hi: 180 }, "at least one turn");
// Turns the phone holds with the same hash are left out; a different hash is sent.
const held = new Map([[100, turnHash(JSON.stringify(all[100]))], [101, "stale"]]);
p = slicePage(all.length, 102, 3, held, make);
assert.deepEqual(p.turns.map((t) => t.ix), [99, 101]);
assert.equal(p.from, 99);
// The byte budget: the page stops early, `from` says where.
p = slicePage(all.length, 200, 100, new Map(), make, 50);
assert.ok(p.turns.length > 0 && p.turns.length < 100);
assert.equal(p.from, p.turns[0].ix);
assert.equal(p.turns.at(-1).ix, 199);

// Client ids: a repeat is known, a message that was not sent can be retried.
const log = new CidLog(3);
log.add("c", "a");
assert.ok(log.has("c", "a"));
assert.ok(!log.has("other", "a"), "per chat");
log.add("c", "a");
log.add("c", "b");
log.add("c", "c");
log.add("c", "d");
assert.ok(!log.has("c", "a"), "only the newest are kept");
assert.ok(log.has("c", "b") && log.has("c", "d"));
log.drop("c", "b");
assert.ok(!log.has("c", "b"), "not sent: a retry must go through");
log.forget("c");
assert.ok(!log.has("c", "d"));
assert.equal(new CidLog().max, 200);
// A `cid` is plain, or the message is not sent (null); none at all is an older phone.
assert.equal(cidOf(undefined), undefined);
assert.equal(cidOf(null), undefined);
assert.equal(cidOf("8f0c2a5e-1b7d-4c39-9a51-0d6e2f4b7a10"), "8f0c2a5e-1b7d-4c39-9a51-0d6e2f4b7a10");
assert.equal(cidOf("m:1_a.b"), "m:1_a.b");
for (const bad of ["", "a b", 'x"y', "é", "c".repeat(65), 7, {}, ["a"]]) assert.equal(cidOf(bad), null, String(bad));
assert.equal(cidOf("c".repeat(64)), "c".repeat(64));

console.log("chatsync ok");
