// Where the panes of a split terminal go. Plain arithmetic, no DOM: the panes
// stay mounted in one stage (moving one would restart its shell), so a split
// is only a position for each. The layout is a tree: every split has two
// sides, each a pane or another split, so each can be sized on its own.

import type { Direction, DropEdge } from "./types";

/** A session id, or two sides with a divider between them. "row": side by
 *  side. `at`: the first side's share (0 - 1). Never changed in place. */
export type PaneTree = string | PaneSplit;
export interface PaneSplit {
  dir: Direction;
  at: number;
  a: PaneTree;
  b: PaneTree;
}

const split = (dir: Direction, a: PaneTree, b: PaneTree, at = 0.5): PaneSplit => ({ dir, at, a, b });

// ---- positions -------------------------------------------------------------

/** Shares (0 - 1) of the stage. */
export interface Rect {
  l: number;
  t: number;
  w: number;
  h: number;
}
export interface Pane extends Rect {
  id: string;
}
export interface Divider {
  /** The way to its split from the top of the tree: "", "a", "ab"… */
  path: string;
  dir: Direction;
  /** The box of its split. */
  box: Rect;
  at: number;
}

export function place(tree: PaneTree): { panes: Pane[]; dividers: Divider[] } {
  const panes: Pane[] = [];
  const dividers: Divider[] = [];
  const walk = (n: PaneTree, box: Rect, path: string) => {
    if (typeof n === "string") {
      panes.push({ id: n, ...box });
      return;
    }
    dividers.push({ path, dir: n.dir, box, at: n.at });
    const row = n.dir === "row";
    const first = row ? { ...box, w: box.w * n.at } : { ...box, h: box.h * n.at };
    walk(n.a, first, path + "a");
    walk(n.b, row ? { ...box, l: box.l + first.w, w: box.w - first.w } : { ...box, t: box.t + first.h, h: box.h - first.h }, path + "b");
  };
  walk(tree, { l: 0, t: 0, w: 1, h: 1 }, "");
  return { panes, dividers };
}

/** The sessions on screen, as you read: from the top, left to right. */
export function paneIds(tree: PaneTree): string[] {
  const near = (a: number, b: number) => Math.abs(a - b) < 0.001;
  return place(tree)
    .panes.sort((p, q) => (near(p.t, q.t) ? p.l - q.l : p.t - q.t))
    .map((p) => p.id);
}

const pct = (share: number) => `${+(share * 100).toFixed(3)}%`;
/** Dividers are 4px wide: 2px off each side that touches one. */
const edge = (name: string, share: number, extra = 0) => {
  const px = (share > 0.0001 ? 2 : 0) + extra;
  return `${name}:${px ? `calc(${pct(share)} + ${px}px)` : pct(share)}`;
};

/** Inline position of a box, leaving `top` pixels free above it. */
export function boxStyle({ l, t, w, h }: Rect, top = 0): string {
  return [edge("left", l), edge("right", 1 - l - w), edge("top", t, top), edge("bottom", 1 - t - h)].join(";");
}

export function dividerStyle({ dir, box, at }: Divider): string {
  return dir === "row"
    ? `left:calc(${pct(box.l + box.w * at)} - 2px);${edge("top", box.t)};${edge("bottom", 1 - box.t - box.h)}`
    : `top:calc(${pct(box.t + box.h * at)} - 2px);${edge("left", box.l)};${edge("right", 1 - box.l - box.w)}`;
}

/** The size from which a terminal reads well, in px: about 50 columns, and 9
 *  rows under a pane's header. */
const WIDE = 400;
const TALL = 170;
interface Size {
  w: number;
  h: number;
}

// ---- changes ---------------------------------------------------------------

/** Every pane passed through `fn`: another session, a split, or null to take
 *  it out (its neighbour gets the room). */
function mapPanes(tree: PaneTree, fn: (id: string) => PaneTree | null): PaneTree | null {
  if (typeof tree === "string") return fn(tree);
  const a = mapPanes(tree.a, fn);
  const b = mapPanes(tree.b, fn);
  if (a === null || b === null) return a ?? b;
  return a === tree.a && b === tree.b ? tree : { ...tree, a, b };
}

export const without = (tree: PaneTree, id: string) => mapPanes(tree, (x) => (x === id ? null : x));

/** Session `to` in the place of `from`; when both are on screen they swap. */
export const swapped = (tree: PaneTree, from: string, to: string) =>
  mapPanes(tree, (x) => (x === from ? to : x === to ? from : x))!;

function beside(target: PaneTree, id: string, side: Exclude<DropEdge, "center">): PaneSplit {
  const dir = side === "left" || side === "right" ? "row" : "column";
  return side === "left" || side === "top" ? split(dir, id, target) : split(dir, target, id);
}

/** `id` next to a pane, or along a whole side of the stage (`target` null). */
export function inserted(tree: PaneTree, target: string | null, id: string, side: Exclude<DropEdge, "center">): PaneTree {
  return target === null ? beside(tree, id, side) : mapPanes(tree, (x) => (x === target ? beside(x, id, side) : x))!;
}

/** Where one more pane goes: in the roomiest one (the focused one when they
 *  are alike), on the side that leaves both halves the easiest to read. */
export function roomFor(tree: PaneTree, focused: string, stage: Size): { id: string; side: "right" | "bottom" } {
  const size = (p: Pane) => p.w * p.h * (p.id === focused ? 1.05 : 1);
  const p = place(tree).panes.reduce((best, x) => (size(x) > size(best) ? x : best));
  const w = p.w * stage.w;
  const h = p.h * stage.h;
  const wide = w / 2 >= WIDE;
  const tall = h / 2 >= TALL;
  return { id: p.id, side: wide || (!tall && w > h) ? "right" : "bottom" };
}

// ---- sizes -----------------------------------------------------------------

/** Panes next to each other in direction `dir`. */
const across = (n: PaneTree, dir: Direction): number =>
  typeof n === "string" ? 1 : n.dir === dir ? across(n.a, dir) + across(n.b, dir) : Math.max(across(n.a, dir), across(n.b, dir));

function atPath(tree: PaneTree, path: string, fn: (n: PaneSplit) => PaneSplit): PaneTree {
  if (typeof tree === "string") return tree;
  if (!path) return fn(tree);
  const side = path[0] as "a" | "b";
  return { ...tree, [side]: atPath(tree[side], path.slice(1), fn) };
}

/** The least of the stage a pane keeps in direction `dir`: a tenth, or half an
 *  even share when there are many, so that their dividers can still move. */
const least = (tree: PaneTree, dir: Direction) => Math.min(0.1, 0.5 / across(tree, dir));

/** Put a divider at `to` (a share of the stage), or in the middle (null). No
 *  pane is pushed away by it. */
export function resized(tree: PaneTree, d: Divider, to: number | null): PaneTree {
  const [start, length] = d.dir === "row" ? [d.box.l, d.box.w] : [d.box.t, d.box.h];
  return atPath(tree, d.path, (n) => {
    const a = across(n.a, d.dir);
    const b = across(n.b, d.dir);
    if (to === null) return { ...n, at: a / (a + b) };
    const min = Math.min(least(tree, d.dir) / length, 1 / (a + b));
    return { ...n, at: Math.max(min * a, Math.min(1 - min * b, (to - start) / length)) };
  });
}

// ---- drag and drop ---------------------------------------------------------

export interface Drop {
  /** The pane it lands on; null = along a whole side of the stage. */
  id: string | null;
  side: DropEdge;
}

/** What a point (shares of the stage) stands for. `rim`: how much of the stage
 *  along each side means that whole side. */
export function dropAt(tree: PaneTree, x: number, y: number, rim: { x: number; y: number }): Drop | null {
  if (x < 0 || y < 0 || x > 1 || y > 1) return null;
  if (typeof tree !== "string") {
    if (x < rim.x) return { id: null, side: "left" };
    if (x > 1 - rim.x) return { id: null, side: "right" };
    if (y < rim.y) return { id: null, side: "top" };
    if (y > 1 - rim.y) return { id: null, side: "bottom" };
  }
  const p = place(tree).panes.find((p) => x <= p.l + p.w && y <= p.t + p.h && x >= p.l && y >= p.t);
  if (!p) return null;
  // The nearest side, unless the point is in the middle of the pane.
  const near = { left: (x - p.l) / p.w, right: (p.l + p.w - x) / p.w, top: (y - p.t) / p.h, bottom: (p.t + p.h - y) / p.h };
  const [side, far] = Object.entries(near).reduce((m, e) => (e[1] < m[1] ? e : m));
  return { id: p.id, side: far < 0.28 ? (side as DropEdge) : "center" };
}

/** The box that lights up for a drop: half of where it lands, or all of it. */
export function dropBox(tree: PaneTree, { id, side }: Drop): Rect {
  const box = place(tree).panes.find((p) => p.id === id) ?? { l: 0, t: 0, w: 1, h: 1 };
  const { l, t, w, h } = box;
  if (side === "left") return { l, t, w: w / 2, h };
  if (side === "right") return { l: l + w / 2, t, w: w / 2, h };
  if (side === "top") return { l, t, w, h: h / 2 };
  if (side === "bottom") return { l, t: t + h / 2, w, h: h / 2 };
  return { l, t, w, h };
}

// ---- ready-made layouts ----------------------------------------------------

/** "cols": side by side, in a grid when there are more than two. "line": all of
 *  them on one line. "rows": on top of each other. */
export type SplitDir = "cols" | "line" | "rows";

export const isSplitDir = (v: unknown): v is SplitDir => v === "cols" || v === "line" || v === "rows";

/** The next layout for the arrange button, leaving out the one that would look
 *  the same. */
export function nextSplitDir(dir: SplitDir, panes: number): SplitDir {
  if (dir === "rows") return "cols";
  return dir === "cols" && panes > 2 ? "line" : "rows";
}

/** What a layout is called, for the button and the palette entry that go to it. */
export function splitDirLabel(dir: SplitDir, panes: number): string {
  if (dir === "rows") return "Stack terminal panes (top / bottom)";
  if (dir === "line") return "Terminal panes on one line";
  return panes > 2 ? "Terminal panes in a grid" : "Terminal panes side by side";
}

/** Next to each other in direction `dir`, all of the same size. */
function evenly(dir: Direction, [first, ...rest]: PaneTree[]): PaneTree {
  return rest.length ? split(dir, first, evenly(dir, rest), 1 / (rest.length + 1)) : first;
}

export function arranged(ids: string[], dir: SplitDir, stage: Size): PaneTree {
  if (dir !== "cols") return evenly(dir === "rows" ? "column" : "row", ids);
  // As square as it gets, but fewer on a line while they would be too narrow
  // and there is height for one more line.
  let across = Math.ceil(Math.sqrt(ids.length));
  while (across > 2 && stage.w / across < WIDE && stage.h / Math.ceil(ids.length / (across - 1)) >= TALL) across--;
  const lines: PaneTree[] = [];
  let left = ids;
  for (let n = Math.ceil(ids.length / across); n > 0; n--) {
    const some = Math.ceil(left.length / n);
    lines.push(evenly("row", left.slice(0, some)));
    left = left.slice(some);
  }
  return evenly("column", lines);
}
