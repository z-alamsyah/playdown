import assert from "node:assert/strict";
import {
  arranged, boxStyle, dividerStyle, dropAt, dropBox, inserted, nextSplitDir, paneIds, place, resized, roomFor, swapped, without,
} from "../src/lib/termSplit.ts";

const row = (a, b, at = 0.5) => ({ dir: "row", at, a, b });
const col = (a, b, at = 0.5) => ({ dir: "column", at, a, b });
const near = (a, b) => assert.ok(Math.abs(a - b) < 1e-9, `${a} is not ${b}`);
const pane = (tree, id) => place(tree).panes.find((p) => p.id === id);

/** The panes fill the stage and do not overlap. */
function tiles(tree) {
  const { panes } = place(tree);
  near(panes.reduce((sum, p) => sum + p.w * p.h, 0), 1);
  for (const [i, a] of panes.entries()) {
    for (const b of panes.slice(i + 1)) {
      const over = Math.min(a.l + a.w, b.l + b.w) - Math.max(a.l, b.l) > 1e-9 && Math.min(a.t + a.h, b.t + b.h) - Math.max(a.t, b.t) > 1e-9;
      assert.ok(!over, `${a.id} and ${b.id} overlap`);
    }
  }
}
const many = (n) => Array.from({ length: n }, (_, i) => String(i + 1));
const user = { w: 845, h: 760 }; // the panel at the right
for (const dir of ["cols", "line", "rows"]) {
  for (let n = 1; n <= 20; n++) {
    const tree = arranged(many(n), dir, user);
    tiles(tree);
    assert.deepEqual(paneIds(tree), many(n), `${dir} reads in order`);
  }
}
near(pane(arranged(many(4), "line", user), "3").w, 0.25);
/** How many panes each line of the grid has. */
const lines = (n, stage) => {
  const tops = place(arranged(many(n), "cols", stage)).panes.map((p) => p.t.toFixed(3));
  return [...new Set(tops)].map((t) => tops.filter((x) => x === t).length).join(" ");
};
assert.deepEqual([2, 3, 4].map((n) => lines(n, user)), ["2", "2 1", "2 2"]);
const big = { w: 1800, h: 1000 };
assert.deepEqual([5, 6, 7, 9, 10, 12].map((n) => lines(n, big)), ["3 2", "3 3", "3 2 2", "3 3 3", "4 3 3", "4 4 4"]);
assert.deepEqual([5, 6, 8, 10].map((n) => lines(n, user)), ["2 2 1", "2 2 2", "2 2 2 2", "3 3 2 2"], "a narrow panel: two on a line while there is height");

// Two panes look as they always did.
const two = place(row("1", "2"));
assert.equal(boxStyle(two.panes[0]), "left:0%;right:calc(50% + 2px);top:0%;bottom:0%");
assert.equal(boxStyle(two.panes[1], 22), "left:calc(50% + 2px);right:0%;top:calc(0% + 22px);bottom:0%");
assert.equal(dividerStyle(two.dividers[0]), "left:calc(50% - 2px);top:0%;bottom:0%");

// Adding panes one by one, in the user's panel (845 x 760) and in others.
function grow(stage, n, first = row("1", "2")) {
  let tree = first;
  for (let i = 3; i <= n; i++) {
    const { id, side } = roomFor(tree, String(i - 1), stage);
    tree = inserted(tree, id, String(i), side);
    tiles(tree);
  }
  return tree;
}
assert.deepEqual(grow({ w: 845, h: 760 }, 4), row(col("1", "4"), col("2", "3")), "two by two");
assert.deepEqual(grow({ w: 2400, h: 260 }, 4), row(row("1", "4"), row("2", "3")), "a wide, low panel: four in a line");
assert.deepEqual(grow({ w: 480, h: 900 }, 3, col("1", "2")), col("1", col("2", "3")), "a narrow panel: stacked");
assert.deepEqual(grow({ w: 900, h: 240 }, 3), row("1", row("2", "3")), "too low to stack");
// There is no limit, and no pane is left much bigger than the others.
for (const stage of [user, big, { w: 2400, h: 260 }, { w: 480, h: 900 }]) {
  for (const n of [5, 8, 13, 16, 40]) {
    const sizes = place(grow(stage, n)).panes.map((p) => p.w * p.h);
    assert.equal(sizes.length, n);
    assert.ok(Math.max(...sizes) / Math.min(...sizes) < 2.001, `${n} panes on ${stage.w} x ${stage.h}`);
  }
}

const grid = row(col("1", "4"), col("2", "3"));
assert.deepEqual(paneIds(grid), ["1", "2", "4", "3"], "from the top, left to right");

// Each side has its own divider.
const dividers = place(grid).dividers;
assert.equal(dividers.length, 3);
let t = resized(grid, dividers.find((d) => d.path === "a"), 0.3);
near(pane(t, "1").h, 0.3);
near(pane(t, "2").h, 0.5);
tiles(t);
// It stops before a pane is gone, also with panes on the far side.
const line = arranged(many(4), "line", user);
near(resized(line, place(line).dividers[0], 0.99).at, 0.7);
near(resized(line, place(line).dividers[0], 0).at, 0.1);
near(resized(resized(line, place(line).dividers[0], 0.6), place(line).dividers[0], null).at, 0.25);
const low = place(resized(line, place(line).dividers[0], 0.99)).dividers[1];
near(low.box.w, 0.3);
tiles(resized(resized(line, place(line).dividers[0], 0.99), low, 0));

// With many on a line there is still something to move.
const long = arranged(many(12), "line", user);
near(resized(long, place(long).dividers[0], 0.3).at, 0.3);
near(resized(long, place(long).dividers[0], 0).at, 0.5 / 12);
tiles(resized(long, place(long).dividers[0], 0.99));

// Taking one out gives its room to its neighbour; the rest keeps its size.
assert.deepEqual(without(t, "4"), row("1", col("2", "3")));
assert.equal(without(row("1", "2"), "1"), "2");
assert.equal(without("1", "1"), null);
assert.deepEqual(swapped(grid, "1", "3"), row(col("3", "4"), col("2", "1")));
assert.deepEqual(swapped(grid, "1", "9"), row(col("9", "4"), col("2", "3")), "a session that was not on screen");

// Dropping.
const rim = { x: 0.02, y: 0.02 };
assert.deepEqual(dropAt(grid, 0.25, 0.25, rim), { id: "1", side: "center" });
assert.deepEqual(dropAt(grid, 0.05, 0.25, rim), { id: "1", side: "left" });
assert.deepEqual(dropAt(grid, 0.75, 0.47, rim), { id: "2", side: "bottom" });
assert.deepEqual(dropAt(grid, 0.01, 0.25, rim), { id: null, side: "left" });
assert.deepEqual(dropAt(grid, 0.6, 0.995, rim), { id: null, side: "bottom" });
assert.deepEqual(dropAt("1", 0.01, 0.5, rim), { id: "1", side: "left" }, "one pane: its side is the stage's");
assert.equal(dropAt(grid, 1.2, 0.5, rim), null);
assert.deepEqual(dropBox(grid, { id: "3", side: "right" }), { l: 0.75, t: 0.5, w: 0.25, h: 0.5 });
assert.deepEqual(dropBox(grid, { id: null, side: "bottom" }), { l: 0, t: 0.5, w: 1, h: 0.5 });
// One along the whole bottom, out of a two by two.
const moved = inserted(without(grid, "3"), null, "3", "bottom");
assert.deepEqual(moved, col(row(col("1", "4"), "2"), "3"));
assert.deepEqual([pane(moved, "3").w, pane(moved, "3").h], [1, 0.5]);

// The arrange button.
assert.deepEqual(["cols", "rows", "line"].map((d) => nextSplitDir(d, 2)), ["rows", "cols", "rows"]);
assert.deepEqual(["cols", "line", "rows"].map((d) => nextSplitDir(d, 4)), ["line", "rows", "cols"]);

console.log("termsplit ok");
