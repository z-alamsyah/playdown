import assert from "node:assert/strict";
import { readModelUsage, sameModel } from "../src/lib/claude-ui/usage.ts";

// A result line's `modelUsage` (Agent SDK ModelUsage): running totals per model.
const opus = { inputTokens: 1200, outputTokens: 800, cacheReadInputTokens: 50_000, cacheCreationInputTokens: 3000, webSearchRequests: 0, costUSD: 0.4, contextWindow: 1_000_000, maxOutputTokens: 64_000 };
const haiku = { inputTokens: 300, outputTokens: 20, cacheReadInputTokens: 0, cacheCreationInputTokens: 0, webSearchRequests: 0, costUSD: 0.001, contextWindow: 200_000, maxOutputTokens: 8192 };

// The chat's own model wins; the totals add every model, cache included.
let u = readModelUsage({ "claude-opus-4-6[1m]": opus, "claude-haiku-4-5": haiku }, "claude-opus-4-6");
assert.deepEqual(u, { ctx: 1_000_000, ctxModel: "claude-opus-4-6", tin: 1200 + 50_000 + 3000 + 300, tout: 820 });
u = readModelUsage({ "claude-opus-4-6": opus, "claude-haiku-4-5": haiku }, "claude-haiku-4-5");
assert.equal(u.ctx, 200_000, "the model the chat is on now");
// By canonical model too.
u = readModelUsage({ "us.anthropic.opus-alias": { ...opus, canonicalModel: "claude-opus-4-6" } }, "claude-opus-4-6");
assert.equal(u.ctx, 1_000_000);

// Several models and none is the chat's: no window rather than a guess.
u = readModelUsage({ "a-model": opus, "b-model": haiku }, "claude-other");
assert.equal(u.ctx, null);
assert.equal(u.ctxModel, null);
assert.equal(u.tout, 820, "the totals still count");
// One model only: that one, even before the chat knows its model.
u = readModelUsage({ "claude-sonnet-5": opus }, null);
assert.equal(u.ctx, 1_000_000);
assert.equal(u.ctxModel, "claude-sonnet-5");

// Nothing usable: keep what was known.
for (const bad of [undefined, null, 5, "x", [], {}, { m: null }, { m: { inputTokens: 0, outputTokens: 0 } }]) {
  assert.equal(readModelUsage(bad, "m"), null, JSON.stringify(bad));
}
// Junk numbers count as nothing.
u = readModelUsage({ m: { inputTokens: -5, outputTokens: 7.9, cacheReadInputTokens: "9", contextWindow: NaN } }, "m");
assert.deepEqual(u, { ctx: null, ctxModel: null, tin: 0, tout: 7 });

// Showing a window measured for one model.
assert.ok(sameModel("claude-opus-4-6", "claude-opus-4-6"));
assert.ok(sameModel("claude-opus-4-6[1m]", "claude-opus-4-6"));
assert.ok(sameModel("claude-opus-4-6", null), "model not known yet");
assert.ok(!sameModel("claude-opus-4-6", "claude-sonnet-5"), "after a switch: hidden until the next result");
assert.ok(!sameModel(null, "claude-opus-4-6"));

console.log("usage ok");
