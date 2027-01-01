// A chat nobody uses gives its `claude` process back (session.svelte.ts
// `restIfUnused`, idle.ts): the real session, on stand-ins for the desktop calls.
import assert from "node:assert/strict";
import { registerHooks, stripTypeScriptTypes } from "node:module";
import { readFileSync } from "node:fs";
import { compileModule } from "svelte/compiler";

const calls = (globalThis.calls = []);
const events = (globalThis.events = new Map());
/** What ending the process does (awaited by `claude_close`). */
globalThis.closing = async () => {};
const STAND_INS = {
  "@tauri-apps/api/core": `export const invoke = async (cmd, args) => { calls.push([cmd, args]); if (cmd === "claude_close") await closing(); return null; };`,
  "@tauri-apps/api/event": `export const listen = async (name, cb) => { events.set(name, cb); return () => events.delete(name); };`,
};
registerHooks({
  resolve(spec, ctx, next) {
    if (ctx.parentURL?.includes("/src/") && spec in STAND_INS) return { url: `standin:${spec}`, shortCircuit: true };
    try {
      return next(spec, ctx);
    } catch (e) {
      if (spec.startsWith(".") && !spec.endsWith(".ts")) return next(`${spec}.ts`, ctx);
      throw e;
    }
  },
  load(url, ctx, next) {
    if (url.startsWith("standin:")) return { format: "module", source: STAND_INS[url.slice(8)], shortCircuit: true };
    if (!url.endsWith(".svelte.ts")) return next(url, ctx);
    const js = stripTypeScriptTypes(readFileSync(new URL(url), "utf8"));
    return { format: "module", source: compileModule(js, { filename: url, generate: "client" }).js.code, shortCircuit: true };
  },
});

// Minutes pass when the test says so.
let ahead = 0;
const clock = Date.now;
Date.now = () => clock() + ahead;
const minutely = new Map();
const realInterval = globalThis.setInterval;
globalThis.setInterval = (f, ms) => {
  if (ms !== 60_000) return realInterval(f, ms);
  const key = {};
  minutely.set(key, f);
  return key;
};
const realClear = globalThis.clearInterval;
globalThis.clearInterval = (k) => void (minutely.delete(k) || realClear(k));
const settled = () => new Promise((r) => setTimeout(r, 5));
async function pass(minutes) {
  ahead += minutes * 60_000;
  for (const f of [...minutely.values()]) f();
  await settled();
}

const { ClaudeUiSession } = await import("../src/lib/claude-ui/session.svelte.ts");
const SID = "de9012c2-dbee-439e-b96c-52bf6e7efaf6";
const DONE = { type: "result", subtype: "success", is_error: false, session_id: SID };
const count = (cmd) => calls.filter(([c]) => c === cmd).length;
const opened = () => calls.filter(([c]) => c === "claude_open").at(-1)[1];

let n = 0;
/** A chat with one finished turn. */
async function chat() {
  calls.length = 0;
  const id = `r${++n}`;
  const seen = [];
  const s = new ClaudeUiSession(id, "/w", { status: (x) => seen.push(x), title: () => {} });
  const says = (line) => events.get(`claude://${id}`)({ payload: JSON.stringify(line) });
  await s.send("one");
  says({ type: "system", subtype: "init", session_id: SID, permissionMode: "default", model: "m" });
  says(DONE);
  await settled();
  return { s, seen, says };
}
const uses = (name) => ({ type: "assistant", session_id: SID, message: { id: "m1", role: "assistant", content: [{ type: "tool_use", id: "t1", name, input: {} }] } });

// Unused for half an hour: ended without a word, and started again as it was.
{
  const { s, seen } = await chat();
  await s.setMode("acceptEdits");
  s.wantModel = "opus";
  s.chat.effort = "high";
  await pass(29);
  assert.equal(count("claude_close"), 0, "not yet");
  const before = seen.length;
  await pass(2);
  assert.equal(count("claude_close"), 1);
  assert.equal(s.running, false);
  assert.deepEqual([seen.length, s.status, s.error], [before, "idle", null], "nothing to see");
  await s.send("two");
  const { resume, model, effort, permissionMode } = opened();
  assert.deepEqual({ resume, model, effort, permissionMode }, { resume: SID, model: "opus", effort: "high", permissionMode: "acceptEdits" });
  await s.dispose();
}

// A message written while the process is ending waits for it to be gone.
{
  const { s } = await chat();
  let gone;
  globalThis.closing = () => new Promise((r) => (gone = r));
  await pass(31);
  const sending = s.send("two");
  await settled();
  assert.equal(count("claude_open"), 1, "the old one still has the session file");
  globalThis.closing = async () => {};
  gone();
  await sending;
  assert.equal(count("claude_open"), 2);
  assert.equal(s.running, true);
  await s.dispose();
}

// What a new process would not have keeps the old one: a schedule, a browser
// that an MCP server drives.
for (const tool of ["CronCreate", "mcp__playwright__browser_navigate", "mcp__chrome-devtools__click"]) {
  const { s, says } = await chat();
  says(uses(tool));
  says(DONE);
  await pass(45);
  assert.equal(count("claude_close"), 0, tool);
  await s.dispose();
}
// Other MCP servers start again with the process.
{
  const { s, says } = await chat();
  says(uses("mcp__context7__query-docs"));
  says(DONE);
  await pass(45);
  assert.equal(count("claude_close"), 1);
  await s.dispose();
}
console.log("rest: ok");
