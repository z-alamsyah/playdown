const kept = new WeakMap<object, object>();

/** State of a card (open, "show more") that outlives the card: rows leave the
 *  page when they are far off screen or their chat is not shown. */
export function keptState<T extends object>(row: object, init: () => T): T {
  const had = kept.get(row);
  if (had) return had as T;
  const s = $state(init());
  kept.set(row, s);
  return s;
}
