import assert from "node:assert/strict";
import { registerHooks } from "node:module";

// The app's modules import each other without the `.ts` (the bundler adds it).
registerHooks({
  resolve(spec, ctx, next) {
    try {
      return next(spec, ctx);
    } catch (e) {
      if (spec.startsWith(".") && !spec.endsWith(".ts")) return next(`${spec}.ts`, ctx);
      throw e;
    }
  },
});
const { previewOf, rowExtras, workflowOf } = await import("../src/lib/claude-ui/rowinfo.ts");
const { isAgentCommand } = await import("../src/lib/stores/agentcmd.ts");

// A simple request: what a phone needs to show it and answer it.
const bash = { requestId: "p1", toolName: "Bash", input: { command: "pnpm test", description: "Run the tests" } };
const pv = previewOf(bash, "/p");
assert.equal(pv.r, "p1");
assert.equal(pv.n, "Bash");
assert.equal(pv.cmd, "pnpm test");
assert.equal(typeof pv.v, "string");
assert.equal(typeof pv.d, "string");
assert.equal(pv.q, undefined);
assert.equal(pv.plan, undefined);
assert.ok(previewOf({ requestId: "p", toolName: "Bash", input: { command: "x".repeat(2000) } }, "/p").cmd.length <= 301, "short");

// A question: only the first one, no verb (the card opens the chat).
const ask = {
  requestId: "p2",
  toolName: "AskUserQuestion",
  input: {
    questions: [
      { question: "Which database?", header: "DB", multiSelect: false, options: [{ label: "Postgres", description: "SQL" }, { label: "Mongo" }] },
      { question: "Second?", header: "Two", options: [] },
    ],
  },
};
const q = previewOf(ask, "/p");
assert.deepEqual(q, { r: "p2", n: "AskUserQuestion", q: [{ q: "Which database?", h: "DB", m: false, o: [{ l: "Postgres", d: "SQL" }, { l: "Mongo", d: "" }] }] });

// A plan: just the flag.
assert.deepEqual(previewOf({ requestId: "p3", toolName: "ExitPlanMode", input: { plan: "long…" } }, "/p"), { r: "p3", n: "ExitPlanMode", plan: true });

// The running workflow: the newest that runs; phase index and count; its start.
const wf = (status, name, startedAt, phases, agents) => ({ wf: { status, name, startedAt, phases, agents } });
const running = wf("running", "Release", 1000, [{ index: 0, title: "Build" }, { index: 1, title: "Test" }, { index: 2, title: "Ship" }], [
  { phaseIndex: 0, state: "completed" },
  { phaseIndex: 1, state: "running" },
]);
const done = wf("completed", "Old", 5, [{ index: 0, title: "A" }], [{ phaseIndex: 0, state: "completed" }]);
assert.deepEqual(workflowOf([running, done]), { nm: "Release", cur: 2, of: 3, t0: 1000 });
assert.equal(workflowOf([done]), null);
assert.equal(workflowOf([]), null);
assert.deepEqual(workflowOf([wf("running", "", undefined, [], [])]), { nm: "Workflow", cur: 0, of: 0 });

// Both, for a row.
assert.deepEqual(rowExtras([], [], "/p"), { pv: null, wf: null });
assert.equal(rowExtras([bash, ask], [running], "/p").pv.r, "p1", "the first waiting request");

// Agent terminals.
assert.ok(isAgentCommand("claude", "claude"));
assert.ok(isAgentCommand("claude --resume 0b1f", ""));
assert.ok(isAgentCommand("/opt/bin/claude --dangerously-skip-permissions", "claude"));
assert.ok(isAgentCommand("codex", "codex --full-auto"));
assert.ok(!isAgentCommand(undefined, "claude"));
assert.ok(!isAgentCommand("", "claude"));
assert.ok(!isAgentCommand("htop", "claude"));
assert.ok(!isAgentCommand("claudette", "claude"));

console.log("rowinfo ok");
