/** Subsequence fuzzy match: every character of `q` must appear in `text` in
 *  order. Lower score = better match, -1 = no match. Both are expected in the
 *  same case (callers lower-case them). */
export function fuzzyScore(q: string, text: string): number {
  let ti = 0;
  let score = 0;
  let last = -1;
  for (const ch of q) {
    const found = text.indexOf(ch, ti);
    if (found === -1) return -1;
    score += found - last - 1; // gaps penalty
    last = found;
    ti = found + 1;
  }
  return score + (text.length - q.length) * 0.05;
}
