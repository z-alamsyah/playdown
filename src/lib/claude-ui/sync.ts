// Chat sync v2 (BRIDGE_PROTOCOL.md, "Chat sync v2"): the parts of remote.ts
// that are plain data, kept apart so they can be tested without Tauri or a
// chat. Every turn a phone gets has `ix` (its place in the whole chat, 0 =
// first) and `h` (a hash of the turn), so a phone can keep its own copy, tell
// which turns it lacks, and page back through older ones.

/** 32-bit FNV-1a of `s` (over its UTF-16 code units), in base 36. Phones never
 *  recompute it: they only compare it, so it just has to be cheap and stable. */
export function turnHash(s: string): string {
  let h = 0x811c9dc5;
  for (let i = 0; i < s.length; i++) {
    h ^= s.charCodeAt(i);
    h = Math.imul(h, 0x01000193);
  }
  return (h >>> 0).toString(36);
}

/** The first turn that has to go to the hub again. Turns are compared as the
 *  JSON strings they are sent as; when the window moved, everything goes. */
export function firstChanged(prev: { offset: number; turns: string[] } | undefined, offset: number, turns: string[]): number {
  if (!prev || prev.offset !== offset) return 0;
  let from = 0;
  while (from < turns.length && from < prev.turns.length && turns[from] === prev.turns[from]) from++;
  return from;
}

/** Hashes of the window's turns. Those before `from` did not change since the
 *  last push, so their hashes are reused: the poll runs four times a second
 *  and should not hash 50 turns each time. */
export function windowHashes(prevHashes: string[] | undefined, from: number, turns: string[]): string[] {
  const hs = from > 0 && prevHashes ? prevHashes.slice(0, from) : [];
  for (let i = hs.length; i < turns.length; i++) hs.push(turnHash(turns[i]));
  return hs;
}

/** Number and hash the turns of a window that starts at turn `offset`. */
export function stamp<T extends Record<string, unknown>>(turns: T[], offset: number, hashes: string[]): T[] {
  turns.forEach((t, i) => Object.assign(t, { ix: offset + i, h: hashes[i] }));
  return turns;
}

/** `[[ix, h], …]` from a phone, as a map. Anything malformed is left out. */
export function haveOf(v: unknown, max = 100): Map<number, string> {
  const out = new Map<number, string>();
  if (!Array.isArray(v)) return out;
  for (const p of v.slice(0, max)) {
    if (Array.isArray(p) && Number.isInteger(p[0]) && p[0] >= 0 && typeof p[1] === "string" && p[1].length <= 16) out.set(p[0], p[1]);
  }
  return out;
}

export const PAGE_MAX = 100;
/** A page stops growing past this many bytes of JSON (at least one turn always goes). */
export const PAGE_BYTES = 2_000_000;

/** The turns a page may hold: `lo` up to (not including) `hi`, at most 100. */
export function pageRange(total: number, before: number, n: number): { lo: number; hi: number } {
  const hi = Math.max(0, Math.min(before, total));
  return { lo: Math.max(0, hi - Math.max(1, Math.min(PAGE_MAX, n))), hi };
}

/**
 * The turns just before `before`, newest first in the search, oldest first in
 * the answer. `make(ix)` builds a turn and its JSON (without `ix`/`h`); a turn
 * the phone already has (`have`, same hash) is left out. `from` is the lowest
 * index the page covers: the phone asks for `before = from` next. `before` 0
 * gives an empty page: the top of the chat was reached.
 */
export function slicePage<T extends Record<string, unknown>>(
  total: number,
  before: number,
  n: number,
  have: Map<number, string>,
  make: (ix: number) => { o: T; s: string },
  budget = PAGE_BYTES,
): { from: number; turns: T[] } {
  const { lo, hi } = pageRange(total, before, n);
  const turns: T[] = [];
  let bytes = 0;
  let from = hi;
  for (let ix = hi - 1; ix >= lo; ix--) {
    if (turns.length && bytes >= budget) break;
    const { o, s } = make(ix);
    const h = turnHash(s);
    from = ix;
    if (have.get(ix) === h) continue;
    bytes += s.length;
    turns.push(Object.assign(o, { ix, h }));
  }
  return { from, turns: turns.reverse() };
}

/** What a `cid` may look like: up to 64 letters, digits and `. _ : -` (a
 *  UUID fits). It comes back on the turn and in `ui_ack`, so it stays plain. */
const CID = /^[A-Za-z0-9._:-]{1,64}$/;

/**
 * The `cid` of a `ui_send`: `undefined` when there is none (older phones),
 * `null` when there is one but it is not a valid id. A message with a bad
 * `cid` is not sent at all: without an id it could be sent twice on a retry,
 * and it cannot be answered with one either.
 */
export function cidOf(v: unknown): string | undefined | null {
  if (v === undefined || v === null) return undefined;
  return typeof v === "string" && CID.test(v) ? v : null;
}

/** Client ids (`cid`) of messages a phone sent, the newest 200 per chat: a
 *  retry after a lost connection carries the same `cid` and must not send the
 *  message twice. */
export class CidLog {
  max: number;
  byChat = new Map<string, string[]>();
  constructor(max = 200) {
    this.max = max;
  }
  has(chat: string, cid: string): boolean {
    return this.byChat.get(chat)?.includes(cid) ?? false;
  }
  add(chat: string, cid: string) {
    const l = this.byChat.get(chat) ?? [];
    if (l.includes(cid)) return;
    l.push(cid);
    if (l.length > this.max) l.splice(0, l.length - this.max);
    this.byChat.set(chat, l);
  }
  /** The message was not sent after all: a retry with this `cid` must go through. */
  drop(chat: string, cid: string) {
    const l = this.byChat.get(chat);
    const i = l ? l.indexOf(cid) : -1;
    if (l && i >= 0) l.splice(i, 1);
  }
  forget(chat: string) {
    this.byChat.delete(chat);
  }
}
