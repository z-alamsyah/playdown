import assert from "node:assert/strict";
import { IDLE_MS, mayRest, ties } from "../src/lib/claude-ui/idle.ts";
import { shownMeta } from "../src/lib/claude-ui/tools.ts";

const unused = { unused: IDLE_MS, running: true, idle: true, background: 0, queued: false, resumable: true, tied: false, ultracode: false };
assert.ok(mayRest(unused));
for (const [k, v] of Object.entries({ unused: IDLE_MS - 1, running: false, idle: false, background: 1, queued: true, resumable: false, tied: true, ultracode: true })) {
  assert.ok(!mayRest({ ...unused, [k]: v }), k);
}

const call = (name) => ({ type: "assistant", message: { content: [{ type: "text", text: "x" }, { type: "tool_use", name }] } });
assert.ok(ties(call("ScheduleWakeup")) && ties(call("CronCreate")) && ties(call("Monitor")));
assert.ok(!ties(call("Bash")) && !ties({ type: "result" }) && !ties({ type: "assistant", message: { content: "CronCreate" } }));

// Tool metadata: what is shown stays, the copies of whole files go.
const patch = [{ oldStart: 1, oldLines: 1, newStart: 1, newLines: 1, lines: ["-a", "+b"] }];
assert.deepEqual(shownMeta({ filePath: "/x", originalFile: "a".repeat(9), structuredPatch: patch }), { structuredPatch: patch });
assert.deepEqual(shownMeta({ type: "text", file: { content: "abc", numLines: 3 } }), { file: { numLines: 3 } });
assert.equal(shownMeta({ stdout: "hi\n", stderr: "" }, "hi"), undefined, "the result says the same");
assert.deepEqual(shownMeta({ stdout: "", stderr: "" }, "(no output)"), { stdout: "", stderr: "" }, "the note for Claude is not output");
assert.deepEqual(shownMeta({ stdout: "a", stderr: "b" }, "Exit code 1\na"), { stdout: "a", stderr: "b" });
console.log("idle: ok");
