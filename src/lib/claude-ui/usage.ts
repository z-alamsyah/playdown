// What a chat's `result` lines say about the run as a whole, for a phone's
// session meters (bridge `meta.ctx`, `meta.in`, `meta.out`; BRIDGE_PROTOCOL.md).
//
// Claude Code puts `modelUsage` on every result: per model (keyed by the model
// string it asked for, e.g. "claude-opus-4-6[1m]"), running totals of the
// process so far (plus what a resumed session restored), and the model's
// context window. Read the latest result; never add results up.

export interface RunUsage {
  /** Context window of the model the chat runs on, tokens; null when no entry is for it. */
  ctx: number | null;
  /** The model `ctx` belongs to (the chat's model as given). */
  ctxModel: string | null;
  /** Input tokens of every model so far, cache reads and writes included. */
  tin: number;
  /** Output tokens of every model so far. */
  tout: number;
}

const num = (v: unknown): number => (typeof v === "number" && Number.isFinite(v) && v > 0 ? Math.floor(v) : 0);

/** "claude-opus-4-6[1m]" and "claude-opus-4-6" are one model here. */
const bare = (m: string) => m.replace(/\[[^\]]*\]$/, "");

/** `modelUsage` of a result line, read for the chat's `model` (the model of its
 *  latest reply). null when the line has none, or only zeros (a crashed run's
 *  result): keep what was known before. */
export function readModelUsage(mu: unknown, model: string | null): RunUsage | null {
  if (!mu || typeof mu !== "object" || Array.isArray(mu)) return null;
  const entries = Object.entries(mu as Record<string, unknown>).filter(
    (e): e is [string, Record<string, unknown>] => !!e[1] && typeof e[1] === "object",
  );
  let tin = 0;
  let tout = 0;
  for (const [, u] of entries) {
    tin += num(u.inputTokens) + num(u.cacheReadInputTokens) + num(u.cacheCreationInputTokens);
    tout += num(u.outputTokens);
  }
  if (!tin && !tout) return null;
  // The chat's own model; with one model only, that one. Never a guess among several.
  const mine = model
    ? entries.find(([k, u]) => k === model || bare(k) === bare(model) || u.canonicalModel === bare(model))
    : undefined;
  const pick = mine ?? (entries.length === 1 ? entries[0] : undefined);
  const ctx = pick ? num(pick[1].contextWindow) || null : null;
  return { ctx, ctxModel: ctx ? (model ?? pick![0]) : null, tin, tout };
}

/** May a context window measured for `measured` be shown for a chat now on
 *  `now`? Not after a switch to another model (until its first result). */
export function sameModel(measured: string | null, now: string | null): boolean {
  return !!measured && (!now || bare(measured) === bare(now));
}
