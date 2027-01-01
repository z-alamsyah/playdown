// Which part of a chat is drawn. A long session has thousands of rows; only
// its end is on the page, and earlier rows come in as you scroll up to them.
// Counted in rows, not turns: one turn of an agent can have hundreds.

/** Rows drawn to begin with. It is cut back to this when twice as many are there. */
export const WINDOW = 80;

/** Where the drawn part starts: a turn, and the first of its rows that is drawn.
 *  With `row` above 0 the turn's own message is not drawn either. */
export interface Start {
  turn: number;
  row: number;
}
type HasRows = { rows: readonly unknown[] };

export const TOP: Start = { turn: 0, row: 0 };
export const atTop = (s: Start) => !s.turn && !s.row;

/** A start `budget` rows before `from` (a turn's message counts as one). */
export function earlier(turns: readonly HasRows[], from: Start, budget = WINDOW): Start {
  let { turn, row } = from;
  let left = budget;
  for (;;) {
    // Not a cut that leaves only a few rows out.
    if (row > left + 8) return { turn, row: row - left };
    left -= row + 1;
    if (left <= 0 || turn <= 0) return { turn: Math.max(0, turn), row: 0 };
    turn--;
    row = turns[turn].rows.length;
  }
}

/** The start that draws the newest `budget` rows. */
export function latest(turns: readonly HasRows[], budget = WINDOW): Start {
  const n = turns.length - 1;
  return n < 0 ? TOP : earlier(turns, { turn: n, row: turns[n].rows.length }, budget);
}

/** How many rows are drawn from `start` on; -1 when it is no place in this chat. */
export function drawn(turns: readonly HasRows[], start: Start): number {
  if (!turns.length) return atTop(start) ? 0 : -1;
  if (start.turn >= turns.length || start.row > turns[start.turn].rows.length) return -1;
  let n = -start.row;
  for (let i = start.turn; i < turns.length; i++) n += turns[i].rows.length + 1;
  return n;
}
