// A message written while Claude works or starts (session.svelte.ts `queued`):
// the real session and chat model, on stand-ins for the desktop calls.
import assert from "node:assert/strict";
import { registerHooks, stripTypeScriptTypes } from "node:module";
import { readFileSync } from "node:fs";
import { compileModule } from "svelte/compiler";

const calls = (globalThis.calls = []);
const events = (globalThis.events = new Map());
/** What starting the process does (awaited by `claude_open`). */
globalThis.opening = async () => {};
const STAND_INS = {
  "@tauri-apps/api/core": `export const invoke = async (cmd, args) => { calls.push([cmd, args]); if (cmd === "claude_open") await opening(); return null; };`,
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
    const js = stripTypeScriptTypes(readFileSync(new URL(url), "utf8"), { mode: "transform" });
    return { format: "module", source: compileModule(js, { filename: url, generate: "client" }).js.code, shortCircuit: true };
  },
});
const { ClaudeUiSession } = await import("../src/lib/claude-ui/session.svelte.ts");

const settled = () => new Promise((r) => setTimeout(r, 5));
const draft = (text, files = []) => ({ text, images: [], files });
/** The messages that went to Claude. */
const sent = () =>
  calls
    .filter(([cmd]) => cmd === "claude_send")
    .map(([, a]) => JSON.parse(a.line))
    .filter((l) => l.type === "user")
    .map((l) => l.message.content);
const DONE = { type: "result", subtype: "success", is_error: false };
const STOPPED = { type: "result", subtype: "error_during_execution", is_error: true };

let n = 0;
function chat() {
  calls.length = 0;
  const id = `c${++n}`;
  const seen = { status: "", title: "" };
  const s = new ClaudeUiSession(id, "/w", { status: (x) => (seen.status = x), title: (x) => (seen.title = x) });
  const fire = (name, payload) => events.get(`${name}://${id}`)({ payload });
  return { s, seen, says: (line) => fire("claude", JSON.stringify(line)), exits: () => fire("claude-exit", { code: 1, stderr: "" }) };
}

// During a turn: sent when it ends, with its files named.
{
  const { s, seen, says } = chat();
  await s.send("one");
  s.queued = draft("two", ["/x/y.pdf"]);
  assert.deepEqual(sent(), ["one"]);
  says(DONE);
  await settled();
  assert.deepEqual(sent(), ["one", "two\n\nAttached file: /x/y.pdf"]);
  assert.equal(s.queued, null);
  assert.equal(seen.status, "working", "no 'finished' in between");
  await s.dispose();
}

// While the process starts ahead of the first message (typing "/"): Claude says
// nothing more after that, so the end of the start has to send it.
{
  const { s, seen } = chat();
  let ready;
  globalThis.opening = () => new Promise((r) => (ready = r));
  s.warm();
  await settled();
  assert.equal(s.starting, true);
  s.queued = draft("/compact");
  ready();
  await settled();
  assert.deepEqual(sent(), ["/compact"]);
  assert.equal(s.queued, null);
  assert.equal(seen.status, "working");
  await s.dispose();
}

// The process does not start: back in the box.
{
  const { s } = chat();
  let fail;
  globalThis.opening = () => new Promise((_, r) => (fail = r));
  s.warm();
  await settled();
  s.queued = draft("two");
  fail(new Error("no claude"));
  await settled();
  assert.equal(s.queued.held, true);
  assert.deepEqual(sent(), []);
  globalThis.opening = async () => {};
}

// A stop puts back what was waiting; what is written after it is sent.
{
  const { s, says } = chat();
  await s.send("one");
  s.queued = draft("two");
  await s.interrupt();
  assert.equal(s.queued.held, true);
  s.queued = null; // the box took it back
  s.queued = draft("do this instead");
  says(STOPPED);
  await settled();
  assert.deepEqual(sent(), ["one", "do this instead"]);
  await s.dispose();
}

// The same end of a turn without a stop is a failure; so are an error and an exit.
for (const end of [(c) => c.says(STOPPED), (c) => c.says({ ...DONE, is_error: true }), (c) => c.exits()]) {
  const c = chat();
  await c.s.send("one");
  c.s.queued = draft("two");
  end(c);
  await settled();
  assert.equal(c.s.queued.held, true);
  assert.deepEqual(sent(), ["one"]);
  await c.s.dispose();
}

// A closed tab sends nothing anymore.
{
  const { s, says } = chat();
  await s.send("one");
  s.queued = draft("two");
  const closed = s.dispose();
  says(DONE);
  await closed;
  assert.deepEqual(sent(), ["one"]);
}

// The first message names the tab: a message with only files by their names.
for (const [text, title] of [
  ["Fix it\nplease\n\nAttached file: /a/b.pdf", "Fix it"],
  ["Attached files: /a/b.pdf, /a/c.csv", "b.pdf, c.csv"],
  ["Attached file: see below", "Attached file: see below"],
]) {
  const { s, seen } = chat();
  await s.send(text);
  assert.equal(seen.title, title);
  await s.dispose();
}
process.exit(0); // the titles are asked for on timers
