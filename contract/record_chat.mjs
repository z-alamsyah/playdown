#!/usr/bin/env node
// Write down what Playdown makes of a chat: the answers in frozen/chat/.
//
//   git archive v0.41.1 src | tar -x -C /tmp/playdown && ln -s "$PWD/node_modules" /tmp/playdown/
//   node contract/record_chat.mjs /tmp/playdown contract/frozen/chat/plain.txt ...
//
// Runs that version's own chat code (session, model, remote.ts) on stand-ins
// for the desktop: no `claude`, no window, no file is read. What goes in is
// taken from the example; what comes out is written in its place. README.md
// ("Chats") has the lines. The time is made up, so every run writes the same.
import { spawnSync } from "node:child_process";
import { readFileSync, realpathSync, writeFileSync } from "node:fs";
import { createRequire, registerHooks, stripTypeScriptTypes } from "node:module";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const [root, ...files] = process.argv.slice(2).map((p) => resolve(p));
if (!files.length) {
  console.error("record_chat.mjs <folder of Playdown v0.41.1> <example> ...");
  process.exit(2);
}
// One example, one process: the code counts keys and requests from its start.
if (files.length > 1) {
  const bad = files.filter((f) => spawnSync(process.execPath, [fileURLToPath(import.meta.url), root, f], { stdio: "inherit" }).status !== 0);
  process.exit(bad.length ? 1 : 0);
}

// ---- time --------------------------------------------------------------------

const START = Date.parse("2026-01-05T09:00:00Z");
let now = START;
let timers = [];
let timerN = 0;
const later = setImmediate;
Date.now = () => now;
globalThis.setTimeout = (f, ms = 0) => (timers.push({ n: ++timerN, at: now + ms, f }), timerN);
globalThis.setInterval = (f, ms) => (timers.push({ n: ++timerN, at: now + ms, f, every: ms }), timerN);
globalThis.clearTimeout = globalThis.clearInterval = (n) => void (timers = timers.filter((t) => t.n !== n));
const settled = async () => {
  for (let i = 0; i < 30; i++) await new Promise((r) => later(r));
};
async function wait(ms) {
  const end = now + ms;
  for (;;) {
    const t = timers.filter((x) => x.at <= end).sort((a, b) => a.at - b.at || a.n - b.n)[0];
    if (!t) break;
    now = t.at;
    if (t.every) t.at += t.every;
    else timers = timers.filter((x) => x !== t);
    t.f();
    await settled();
  }
  now = end;
}

// ---- the example -------------------------------------------------------------

const lines = [];
for (const line of readFileSync(files[0], "utf8").replace(/\n$/, "").split("\n")) {
  const m = /^([a-z]+) (→|←) ?(.*)$/.exec(line);
  if (m) lines.push({ who: m[1], sent: m[2] === "→", text: m[3] });
  else if (line.startsWith("    ")) lines.at(-1).text += line.slice(4);
  else lines.push({ note: line });
}
const cwd = lines.map((l) => /^# folder: (.+)$/.exec(l.note ?? "")?.[1]).find(Boolean) ?? "/work/shop";

/** "${x*9000}" is 9000 times x. */
const long = (s) => s.replace(/\$\{(.)\*(\d+)\}/gu, (_, c, n) => c.repeat(+n));
const short = (v) =>
  typeof v === "string"
    ? v.replace(/([^\s])\1{99,}/gu, (all, c) => `\${${c}*${all.length}}`)
    : Array.isArray(v)
      ? v.map(short)
      : v && typeof v === "object"
        ? Object.fromEntries(Object.entries(v).filter(([, x]) => x !== undefined).map(([k, x]) => [k, short(x)]))
        : v;
/** Names that differ from run to run of the code, numbered as they appear. */
function names(prefix) {
  const real = [];
  return {
    of: (x) => `${prefix}${(real.includes(x) ? real.indexOf(x) : real.push(x) - 1) + 1}`,
    back: (x) => real[+String(x).slice(prefix.length) - 1] ?? x,
  };
}
const turns = names("t");
const requests = names("pd-");

/** JSON in lines of at most 140 characters. */
function pretty(v, ind = 0, lead = 0) {
  const line = JSON.stringify(v);
  if (line.length + lead <= 140 || typeof v !== "object" || !v || !Object.keys(v).length) return line;
  const pad = " ".repeat(ind + 2);
  const items = Array.isArray(v)
    ? v.map((x) => pretty(x, ind + 2, ind + 3))
    : Object.entries(v).map(([k, x]) => `${JSON.stringify(k)}: ${pretty(x, ind + 2, ind + k.length + 7)}`);
  const [a, b] = Array.isArray(v) ? "[]" : "{}";
  return `${a}\n${pad}${items.join(`,\n${pad}`)}\n${" ".repeat(ind)}${b}`;
}

const out = [];
function say(who, v, word = "") {
  const text = (word ? `${word} ` : "") + pretty(short(v), 0, who.length + 3 + word.length);
  out.push(`${who} ← ${text.replaceAll("\n", "\n    ")}`);
}

// ---- the desktop, as far as the chat code asks for it ------------------------

const heard = new Map();
/** What the files say, from the example: a conversation, a workflow's run. */
const disk = { rows: [], truncated: false, workflow: null, steps: null, title: null, refuse: null, uploads: 0, read: () => {} };
let look = null;
let running = null;

const ANSWERS = {
  claude_prepare: () => null,
  claude_open({ id, resume, forkAt, model, permissionMode }) {
    if (disk.refuse) {
      const why = disk.refuse;
      disk.refuse = null;
      throw why;
    }
    running = id;
    say("claude", { resume, forkAt, model, permissionMode }, "start");
  },
  claude_send({ line }) {
    const v = JSON.parse(line);
    if (v.type === "control_request") v.request_id = requests.of(v.request_id);
    say("claude", v);
  },
  claude_close: () => void out.push("claude ← end"),
  async claude_history_read() {
    await new Promise((r) => (disk.read = r)); // once the empty chat was looked at
    return { text: disk.rows.join("\n"), truncated: disk.truncated };
  },
  claude_session_title: () => disk.title,
  claude_workflow_read: () => disk.workflow ?? { journal: [], meta: {}, summary: null, steps: [] },
  claude_workflow_steps: () => disk.steps,
  bridge_save_upload: ({ name }) => `/work/uploads/playdown-uploads/${++disk.uploads}/${name}`,
  bridge_ui_state: (v) => void (look = v),
  bridge_ui_drop: () => null,
  bridge_ui_ack: ({ id, cid, ok, why }) => say("phone", { ev: "ui_ack", id, cid, ok, why }),
  bridge_ui_answer: ({ id, req, ok, why }) => say("phone", { ev: "ui_answer", id, req, ok, ...(why ? { why } : {}) }),
  bridge_ui_page: (v) => say("phone", { ev: "ui_page", ...v, turns: v.turns.map(turnOf) }),
  bridge_ui_pic: ({ id, k, n, mime, data }) => say("phone", { ev: "ui_pic", id, k: turns.of(k), n, mime, data }),
  bridge_ui_steps: (v) => say("phone", { ev: "ui_steps", ...v }),
};
const terminal = {
  sessions: [],
  setActive() {},
  createClaudeUi() {
    const id = `c${this.sessions.length + 1}`;
    this.sessions.push({ id, kind: "claude-ui", row: { status: "idle" } });
    return id;
  },
  displayName: (s) => s.row.title ?? "Claude",
  setClaudeStatus: (id, status) => void (rowOf(id).status = status),
  setTitle: (id, title) => void (rowOf(id).title = title),
  setExtras: (id, { pv, wf }) => void Object.assign(rowOf(id), { pv: pv ?? undefined, wf: wf ?? undefined }),
};
const rowOf = (id) => terminal.sessions.find((s) => s.id === id).row;

globalThis.desktop = {
  async invoke(cmd, args) {
    if (!(cmd in ANSWERS)) throw new Error(`no stand-in for ${cmd}`);
    return ANSWERS[cmd](args);
  },
  async listen(name, f) {
    heard.set(name, f);
    return () => heard.delete(name);
  },
  terminal,
  settings: { terminalOpen: true, agentCommand: "", async setTerminalOpen() {} },
  workspace: { root: cwd, host: null },
  ui: { notice: null, flash: (text) => say("desktop", { flash: text }) },
};
// A picture "redrawn" smaller: only that there is one can be written down.
globalThis.Image = class {
  naturalWidth = 640;
  naturalHeight = 480;
  set src(_) {
    queueMicrotask(() => this.onload());
  }
};
globalThis.document = {
  createElement: () => ({ getContext: () => ({ fillRect() {}, drawImage() {} }), toDataURL: () => "data:image/jpeg;base64,(small)" }),
};

const STAND_INS = {
  "@tauri-apps/api/core": "export const invoke = desktop.invoke;",
  "@tauri-apps/api/event": "export const listen = desktop.listen;",
  "@tauri-apps/api/path": 'export const homeDir = async () => "/home/demo";',
  "@tauri-apps/api/webviewWindow": 'export const getCurrentWebviewWindow = () => ({ label: "main" });',
  "../stores/terminal.svelte": "export const terminal = desktop.terminal;",
  "../stores/settings.svelte": "export const settings = desktop.settings;",
  "../stores/workspace.svelte": "export const workspace = desktop.workspace;",
  "../stores/ui.svelte": "export const ui = desktop.ui;",
  "./ClaudeView.svelte": "export {};",
};
const { compileModule } = createRequire(join(root, "package.json"))("svelte/compiler");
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
const chatCode = pathToFileURL(join(realpathSync(root), "src/lib/claude-ui/"));
const { uiRemote, handleUi } = await import(new URL("remote.ts", chatCode));
await import(new URL("session.svelte.ts", chatCode));

// ---- what is written down ----------------------------------------------------

/** Without `ix` and `h`, which say nothing new. */
function turnOf({ ix, h, k, ...t }) {
  return { k: turns.of(k), ...t };
}

const seen = new Map();
/** What changed in the chat a phone has since the last time (`gone`: fields of
 *  `meta` that are not there anymore), or `all` of it. */
function chatNow(id, all) {
  if (all) uiRemote.forget(id);
  look = null;
  uiRemote.attach(id);
  uiRemote.detach(id);
  if (!look) return {};
  const was = (!all && seen.get(id)) || { meta: {}, pending: "[]", n: 0, offset: 0 };
  const meta = Object.fromEntries(Object.entries(look.meta).filter(([k, v]) => JSON.stringify(v) !== was.meta[k]));
  const gone = Object.keys(was.meta).filter((k) => !(k in look.meta));
  const pending = JSON.stringify(look.pending);
  const v = {};
  if (Object.keys(meta).length) v.meta = meta;
  if (gone.length) v.gone = gone;
  if (pending !== was.pending) v.pending = look.pending;
  if (look.cmds?.length) v.cmds = look.cmds;
  if (look.offset !== was.offset) v.offset = look.offset;
  if (look.n !== was.n) v.n = look.n;
  if (look.turns.length) Object.assign(v, { from: look.from, turns: look.turns.map(turnOf) });
  seen.set(id, { meta: Object.fromEntries(Object.entries(look.meta).map(([k, x]) => [k, JSON.stringify(x)])), pending, n: look.n, offset: look.offset });
  return v;
}

const newest = () => terminal.sessions.at(-1).id;
function fire(name, payload) {
  const f = heard.get(`${name}://${running}`);
  if (!f) throw new Error(`${files[0]}: claude does not run`);
  f({ payload });
}
const TAKES = {
  async phone(text) {
    const m = JSON.parse(text);
    if (m.op === "ui_open" && m.fork?.k) m.fork.k = turns.back(m.fork.k);
    if (m.op === "ui_pic") m.k = turns.back(m.k);
    const had = terminal.sessions.length;
    void handleUi(m);
    if (m.op !== "ui_open") return;
    await settled();
    if (terminal.sessions.length === had) return;
    // A new chat is as new.txt says: only what differs is written down.
    chatNow(newest());
    delete seen.get(newest()).meta.sid;
    disk.read();
  },
  claude(text) {
    if (text.startsWith("exit ")) return fire("claude-exit", JSON.parse(text.slice(5)));
    if (!text.startsWith("{")) return fire("claude", text);
    const v = JSON.parse(text);
    if (v.type === "control_response") v.response.request_id = requests.back(v.response.request_id);
    fire("claude", JSON.stringify(v));
  },
  clock: (text) => wait(+text),
  disk: (text) => void (text === "truncated" ? (disk.truncated = true) : disk.rows.push(text)),
  title: (text) => void (disk.title = JSON.parse(text)),
  workflow: (text) => void (disk.workflow = JSON.parse(text)),
  steps: (text) => void (disk.steps = JSON.parse(text)),
  start: (text) => void (disk.refuse = JSON.parse(text)),
};

for (const l of lines) {
  if ("note" in l) {
    out.push(l.note);
  } else if (l.sent) {
    out.push(`${l.who} → ${l.text}`);
    await TAKES[l.who](long(l.text));
    await settled();
  } else if (l.who === "chat") {
    say("chat", chatNow(newest(), l.text.startsWith("all")), l.text.startsWith("all") ? "all" : "");
    await settled();
  } else if (l.who === "row") {
    say("row", rowOf(newest()));
  }
}
writeFileSync(files[0], out.join("\n") + "\n");
process.exit(0);
