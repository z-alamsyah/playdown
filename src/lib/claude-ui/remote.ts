// Phone view of chat-UI sessions (playdown-remote, bridge capability
// "claude-ui"; see BRIDGE_PROTOCOL.md). The chat is parsed once, here: a phone
// gets a small, flat description of it (not raw stream-json) and sends back
// plain requests (send, allow, deny, stop, mode, model). Nothing is built
// while no phone is watching a session.

import { invoke } from "@tauri-apps/api/core";
import { homeDir } from "@tauri-apps/api/path";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { settings } from "../stores/settings.svelte";
import { terminal } from "../stores/terminal.svelte";
import { workspace } from "../stores/workspace.svelte";
import { claudeUi } from "./store.svelte";
import type { ClaudeUiSession } from "./session.svelte";
import type { Pic, Row, ToolRow, Turn } from "./model.svelte";
import type { Json, PermissionRequest } from "./protocol";
import { MODE_INFO } from "./protocol";
import { agentFailed, agentLine, agentRunning, phaseView, wfRunning, type WfState } from "./workflow";
import { CidLog, cidOf, firstChanged, haveOf, pageRange, slicePage, stamp, windowHashes } from "./sync";
import { sameModel } from "./usage";
import { BG_LABEL, EFFORT_LEVELS, agentStep, alwaysLabel, bgPhase, hiddenTool, isAgentTool, localReply, modelChoices, prettyModel, splitAttached, toolDiff, toolTitle } from "./tools";

/** Only the recent turns go to a phone with every update; older ones it asks
 *  for a page at a time (`ui_page`). */
export const MAX_TURNS = 50;
const POLL_MS = 250;
const MAX_NESTED_ROWS = 30;

const clip = (s: unknown, n: number): string => {
  const t = typeof s === "string" ? s : s == null ? "" : String(s);
  return t.length > n ? `${t.slice(0, n)}…` : t;
};


// ---- pictures on your messages ------------------------------------------------
// A phone gets a small thumbnail inside the chat, and the full picture only
// when it asks for it (`ui_pic`).

const thumbs = new Map<string, string>(); // "<session>:<turn>:<n>" -> data URL ("" = could not make one)
const making = new Map<string, Promise<void>>();

/** `p` redrawn to fit `side` pixels, as a JPEG data URL. */
function jpegOf(p: Pic, side: number, quality: number): Promise<string> {
  return new Promise((resolve, reject) => {
    const img = new Image();
    img.onload = () => {
      const k = Math.min(1, side / Math.max(img.naturalWidth, img.naturalHeight));
      const cv = document.createElement("canvas");
      cv.width = Math.max(1, Math.round(img.naturalWidth * k));
      cv.height = Math.max(1, Math.round(img.naturalHeight * k));
      const cx = cv.getContext("2d");
      if (!cx) return reject(new Error("no canvas"));
      cx.fillStyle = "#fff"; // a transparent PNG would turn black as JPEG
      cx.fillRect(0, 0, cv.width, cv.height);
      cx.drawImage(img, 0, 0, cv.width, cv.height);
      resolve(cv.toDataURL("image/jpeg", quality));
    };
    img.onerror = () => reject(new Error("not an image"));
    img.src = `data:${p.mediaType};base64,${p.data}`;
  });
}

/** The thumbnail if it is ready; otherwise starts making it (a later poll picks it up). */
function thumbOf(key: string, p: Pic): string {
  const have = thumbs.get(key);
  if (have !== undefined) return have;
  thumbWait(key, p);
  return "";
}

/** Resolves once the thumbnail is made (or could not be). */
function thumbWait(key: string, p: Pic): Promise<void> {
  if (thumbs.has(key)) return Promise.resolve();
  let w = making.get(key);
  if (!w) {
    w = jpegOf(p, 144, 0.7).then(
      (u) => void thumbs.set(key, u),
      () => void thumbs.set(key, ""),
    );
    making.set(key, w);
  }
  return w;
}

function dropThumbs(id: string) {
  for (const k of [...thumbs.keys()]) if (k.startsWith(`${id}:`)) thumbs.delete(k);
  for (const k of [...making.keys()]) if (k.startsWith(`${id}:`)) making.delete(k);
}

function simpleRow(r: Row, cwd: string, depth: number): Json | null {
  switch (r.kind) {
    case "text":
      return { t: "text", x: clip(r.text, 8000) };
    case "thinking":
      return { t: "think", on: r.streaming, ms: r.ms ?? 0 };
    case "notice":
      return { t: "note", l: r.level, x: clip(r.text, 2000) };
    case "compact":
      return { t: "compact" };
    case "taskline":
      return { t: "tl", w: r.what, n: clip(r.name, 300), ok: r.ok, e: r.end };
    case "tool":
      return hiddenTool(r.name) ? null : simpleTool(r, cwd, depth);
  }
}

function simpleTool(t: ToolRow, cwd: string, depth: number): Json {
  const title = toolTitle(t, cwd);
  const i: Json = t.input ?? {};
  const out: Json = {
    t: "tool",
    n: t.name,
    v: title.verb,
    d: clip(title.detail, 300),
    s: !t.done ? "run" : t.isError ? "err" : "ok",
  };
  if (t.bg || isAgentTool(t.name)) out.id = t.id; // the background list jumps to it
  const phase = t.background ? bgPhase(t) : null;
  if (phase) {
    out.s = phase === "running" ? "run" : phase === "failed" ? "err" : phase === "done" ? "ok" : "off";
    out.bg = BG_LABEL[phase];
  } else if (t.bg) out.bg = t.bg.status;
  if (t.name === "Workflow" && t.wf) {
    // (A Workflow call that failed has no run: it goes the generic way below, with its error.)
    out.id = t.id;
    out.wf = simpleWf(t.wf);
    if (wfRunning(t.wf)) out.s = "run";
  } else if (t.name === "Bash") {
    out.cmd = clip(i.command, 1200);
    const m = t.meta;
    const text = m && (typeof m.stdout === "string" || typeof m.stderr === "string") ? [m.stdout, m.stderr].filter(Boolean).join("\n") : (t.result ?? "");
    if (text) out.out = clip(String(text).replace(/\n+$/, ""), 2500);
  } else if (t.name === "TodoWrite" && Array.isArray(i.todos)) {
    out.todos = i.todos.slice(0, 40).map((x: Json) => [x.status, clip(x.status === "in_progress" ? x.activeForm || x.content : x.content, 200)]);
  } else if (t.name === "ExitPlanMode") {
    out.plan = clip(i.plan, 6000);
  } else if (isAgentTool(t.name)) {
    if (out.s === "run") out.now = clip(agentStep(t, cwd), 200);
    else if (t.bg?.ms) out.ms = t.bg.ms;
    const report = t.bg?.result ?? t.result;
    if (report) out.res = clip(report, 3000);
    if (depth < 2) {
      const kids = t.children.slice(-MAX_NESTED_ROWS).map((c) => simpleRow(c, cwd, depth + 1)).filter(Boolean);
      if (kids.length) out.kids = kids;
    }
  } else {
    const d = toolDiff(t);
    if (d && d.length) out.diff = d.slice(0, 60).map((l) => [l.kind === "add" ? "+" : l.kind === "del" ? "-" : l.kind === "hunk" ? "@" : " ", clip(l.text, 300)]);
    else if (t.result && !["Read", "Grep", "Glob"].includes(t.name)) out.out = clip(t.result, 1500);
    else if (t.isError && t.result) out.out = clip(t.result, 1500);
  }
  return out;
}

const MAX_WF_AGENTS = 40;

/** How long ago `t` was, in whole 5 s steps. A phone has its own clock, so it gets
 *  an elapsed time (not a timestamp); rounding keeps a quiet snapshot unchanged
 *  between pushes. */
const sinceMs = (t: number | undefined): number => (t ? Math.floor(Math.max(0, Date.now() - t) / 5000) * 5000 : 0);
const MAX_PHONE_STEPS = 400;

/** A workflow card: phases, agents (newest last) and their latest steps. */
function simpleWf(wf: WfState): Json {
  const v = phaseView(wf);
  const agentState = (a: WfState["agents"][number]) =>
    agentRunning(a) ? (wfRunning(wf) ? "run" : "stop") : agentFailed(a) ? "err" : a.state === "stopped" || a.state === "killed" ? "stop" : "ok";
  return {
    st: wf.status,
    nm: clip(wf.name ?? "", 120),
    tid: wf.taskId ?? "",
    ph: v.phases.map((p) => [clip(p.title, 80), p.state]),
    cur: v.current,
    nx: v.next ? clip(v.next, 80) : "",
    more: Math.max(0, wf.agents.length - MAX_WF_AGENTS),
    ag: wf.agents.slice(-MAX_WF_AGENTS).map((a) => ({
      aid: a.agentId ?? "",
      l: clip(a.label, 120),
      ty: clip(a.type ?? "", 60),
      s: agentState(a),
      ln: clip(agentLine(a), 300),
      st: (a.steps ?? []).slice(-3).map((x) => clip(x.text, 200)),
      tc: a.toolCalls ?? 0,
      tk: a.tokens ?? 0,
      ms: agentRunning(a) ? 0 : (a.ms ?? 0),
      el: agentRunning(a) ? sinceMs(a.startedAt) : 0,
    })),
    tk: wf.tokens ?? 0,
    tu: wf.toolUses ?? 0,
    ms: wf.ms ?? (wf.startedAt && wf.endedAt ? wf.endedAt - wf.startedAt : 0),
    el: wfRunning(wf) ? sinceMs(wf.startedAt) : 0,
  };
}

function simpleTurn(t: Turn, cwd: string, sid: string): Json {
  const lr = localReply(t);
  const out: Json = { k: t.key, d: t.done };
  if (t.at) out.ts = t.at;
  if (t.endAt) out.te = t.endAt;
  if (t.user) {
    const att = splitAttached(t.user.text);
    out.u = clip(att.body, 6000);
    if (att.files.length) out.fl = att.files.map((f) => f.name);
    if (t.user.images) out.i = t.user.images;
    if (t.user.pics?.length) out.ims = t.user.pics.map((p, n) => thumbOf(`${sid}:${t.key}:${n}`, p));
    if (t.user.command) out.c = t.user.command;
    if (t.user.cid) out.cid = t.user.cid;
  }
  if (lr) {
    out.div = lr.label ?? lr.text; // a divider on the phone too
  } else {
    out.rows = t.rows.map((r) => simpleRow(r, cwd, 0)).filter(Boolean);
  }
  if (t.done && t.result?.durationMs && !lr) out.ms = t.result.durationMs;
  if (t.done && t.result?.durationMs && t.result.costUsd && !lr) out.cost = t.result.costUsd;
  return out;
}

function simplePending(p: PermissionRequest, cwd: string): Json {
  const i: Json = p.input ?? {};
  const out: Json = { r: p.requestId, n: p.toolName };
  if (p.toolName === "AskUserQuestion" && Array.isArray(i.questions)) {
    out.q = i.questions.slice(0, 4).map((q: Json) => ({
      q: clip(q.question, 500),
      h: clip(q.header, 40),
      m: !!q.multiSelect,
      o: (Array.isArray(q.options) ? q.options : []).slice(0, 8).map((o: Json) => ({ l: clip(o.label, 120), d: clip(o.description, 300) })),
    }));
  } else if (p.toolName === "ExitPlanMode") {
    out.plan = clip(i.plan, 6000);
  } else {
    const title = toolTitle({ name: p.toolName, input: i }, cwd);
    out.v = title.verb;
    out.d = clip(title.detail, 300);
    if (p.toolName === "Bash") out.cmd = clip(i.command, 1200);
    const d = toolDiff({ kind: "tool", key: "", id: "", name: p.toolName, input: i, partial: "", done: false, startedAt: 0, children: [] });
    if (d && d.length) out.diff = d.slice(0, 60).map((l) => [l.kind === "add" ? "+" : l.kind === "del" ? "-" : l.kind === "hunk" ? "@" : " ", clip(l.text, 300)]);
    const al = alwaysLabel(p.suggestions, cwd);
    if (al) out.always = al;
  }
  return out;
}

function simpleMeta(s: ClaudeUiSession): Json {
  const c = s.chat;
  return {
    st: s.status,
    busy: c.busy,
    starting: s.starting,
    mode: c.permissionMode,
    model: s.wantModel ?? c.model ?? "",
    modelName: prettyModel(c.model),
    effort: c.effort,
    ultra: c.ultracode,
    tok: c.contextTokens || 0,
    cost: c.costUsd || 0,
    cwd: s.cwd,
    err: s.error,
    // A phone keeps its copy of the chat under this (the row id changes when Playdown restarts).
    ...(s.sessionId ? { sid: s.sessionId } : {}),
    // Session meters: when the chat was opened, the model's context window
    // (for "context used %" with `tok`), and the run's token totals (usage.ts).
    t0: s.openedAt,
    ...(c.contextWindow && sameModel(c.contextFor, c.model) ? { ctx: c.contextWindow } : {}),
    ...(c.tokensIn || c.tokensOut ? { in: c.tokensIn, out: c.tokensOut } : {}),
    models: modelChoices(c.models).map((m) => ({ v: m.value, t: m.title, s: m.sub, e: m.earlier })),
    levels: EFFORT_LEVELS.map((l) => [l.v, l.label]),
    modes: MODE_INFO.map((m) => [m.mode, m.label, m.hint, !!m.danger]),
    ultraOk: c.commands.some((x) => x.name === "effort" && !!x.argumentHint?.includes("ultracode")),
    // Agents and commands in the background, for the bar above the composer.
    bg: c.running
      .filter((r) => r.kind !== "workflow")
      .map((r) => ({
        id: r.toolId ?? "",
        k: r.kind === "agent" ? "agent" : "cmd",
        nm: clip(r.name, 120),
        ty: r.kind === "agent" ? clip(String(c.toolRow(r.toolId)?.input?.subagent_type ?? ""), 60) : "",
        ln: r.kind === "agent" ? clip(agentStep(c.toolRow(r.toolId), s.cwd), 200) : "",
        el: sinceMs(r.startedAt),
      })),
    // Running workflows, for the same bar.
    wfs: c.wfTools
      .filter((t) => wfRunning(t.wf))
      .map((t) => ({
        id: t.id,
        nm: clip(t.wf!.name ?? "Workflow", 120),
        ag: t.wf!.agents.filter(agentRunning).map((a) => [clip(a.label, 120), clip(agentLine(a), 200)]),
      })),
  };
}

type Commands = ClaudeUiSession["chat"]["commands"];

/** Slash commands for the phone's "/" list: [name, hint]. */
const simpleCommands = (list: Commands) =>
  list.slice(0, 200).map((x) => [clip(x.name, 80), clip(x.argumentHint || x.description || "", 100)]);

class UiRemote {
  private watching = new Set<string>();
  /** What the hub holds of each chat (the last push). Kept while no phone
   *  watches, so the next phone to attach costs a diff, not the whole window;
   *  dropped with the chat (`forget`), which drops the hub's copy too. */
  private cache = new Map<string, { offset: number; turns: string[]; hs: string[]; meta: string; pending: string; cmds: Commands; quiet: number }>();
  private timer: ReturnType<typeof setInterval> | null = null;
  private tickN = 0;

  /** A phone started watching `id`. The hub answered it from its copy; this
   *  brings that copy up to date (only what changed since the last push). */
  attach(id: string) {
    this.watching.add(id);
    const c = this.cache.get(id);
    if (c) c.quiet = 0;
    this.push(id);
    this.timer ??= setInterval(() => this.tick(), POLL_MS);
  }

  detach(id: string) {
    this.watching.delete(id);
    if (!this.watching.size && this.timer) {
      clearInterval(this.timer);
      this.timer = null;
    }
  }

  /** The session ended: the hub forgets it too. */
  forget(id: string) {
    this.detach(id);
    this.cache.delete(id);
    dropThumbs(id);
    sentCids.forget(id);
    void invoke("bridge_ui_drop", { id }).catch(() => {});
  }

  private tick() {
    this.tickN++;
    for (const id of [...this.watching]) {
      if (!claudeUi.get(id)) {
        this.detach(id);
        continue;
      }
      const c = this.cache.get(id);
      // A long-quiet session is looked at less often (late subagent loads are the only thing that changes then).
      if (c && c.quiet > 8 && this.tickN % 8) continue;
      this.push(id);
    }
  }

  private push(id: string) {
    const s = claudeUi.get(id);
    if (!s) return;
    const all = s.chat.turns;
    const offset = Math.max(0, all.length - MAX_TURNS);
    const objs = all.slice(offset).map((t) => simpleTurn(t, s.cwd, id));
    // The JSON without ix/h: compared with the last push, and what `h` is the hash of.
    const turns = objs.map((o) => JSON.stringify(o));
    const metaO = simpleMeta(s);
    const pendO = s.pending.map((p) => simplePending(p, s.cwd));
    const meta = JSON.stringify(metaO);
    const pending = JSON.stringify(pendO);
    const cmds = s.chat.commands;
    const c = this.cache.get(id);
    const from = firstChanged(c, offset, turns);
    if (c && from === turns.length && from === c.turns.length && meta === c.meta && pending === c.pending && cmds === c.cmds) {
      c.quiet++;
      return;
    }
    const hs = windowHashes(c?.hs, from, turns);
    this.cache.set(id, { offset, turns, hs, meta, pending, cmds, quiet: 0 });
    // The command list is several KB and hardly ever changes: not with every update.
    const newCmds = c?.cmds === cmds ? null : simpleCommands(cmds);
    const tail = stamp(objs.slice(from), offset + from, hs.slice(from));
    void invoke("bridge_ui_state", { id, meta: metaO, pending: pendO, cmds: newCmds, offset, from, n: all.length, turns: tail }).catch(() => {});
  }
}

export const uiRemote = new UiRemote();

// ---- requests from a phone -----------------------------------------------------

export type Req = { op: string; id?: string; [k: string]: unknown };
const isStr = (v: unknown, max: number): v is string => typeof v === "string" && v.length <= max;

function answersOf(v: unknown): Record<string, string> | undefined {
  if (!v || typeof v !== "object") return undefined;
  const out: Record<string, string> = {};
  for (const [k, a] of Object.entries(v as Record<string, unknown>)) if (isStr(k, 500) && isStr(a, 2000)) out[k] = a;
  return Object.keys(out).length ? out : undefined;
}

const IMAGE_TYPES = ["image/jpeg", "image/png", "image/gif", "image/webp"];
const MAX_FILES = 6;
const B64 = /^[A-Za-z0-9+/]+={0,2}$/;

type Attached = { name: string; mime: string; data: string };

/** Files a phone put on a message (checked: they come over the network). */
function attachedOf(v: unknown): Attached[] {
  if (!Array.isArray(v)) return [];
  const out: Attached[] = [];
  for (const f of v.slice(0, MAX_FILES) as Record<string, unknown>[]) {
    if (f && isStr(f.name, 200) && isStr(f.mime, 100) && isStr(f.data, 8_000_000) && f.data && B64.test(f.data)) {
      out.push({ name: f.name, mime: f.mime, data: f.data });
    }
  }
  return out;
}

/** The desktop composer will not send mid-turn; neither does a phone. A message
 *  sent while Claude is working would join the running turn and corrupt its
 *  rows and cost. The phone sees `busy` / `starting` in `meta` and holds its
 *  send button; a request that arrives anyway is dropped. */
const canSend = (s: ClaudeUiSession) => !s.chat.busy && !s.starting;
const notNow = (s: ClaudeUiSession) => (s.starting ? "starting" : "busy");

const sentCids = new CidLog();

/** A message from a phone was not sent: say so, so it can offer a retry
 *  (only to a phone that gave its message a `cid`). */
function notSent(id: string, cid: string | undefined, why: "busy" | "starting" | "empty" | "gone") {
  if (!cid) return;
  sentCids.drop(id, cid);
  void invoke("bridge_ui_ack", { id, cid, ok: false, why }).catch(() => {});
}

/** Photos go to Claude as images; any other file is saved on this computer and
 *  its path is added to the message, which Claude can read. */
async function sendWithFiles(s: ClaudeUiSession, text: string, files: Attached[], cid?: string) {
  if (!canSend(s)) return notSent(s.id, cid, notNow(s));
  // Taken now, not after the files are saved: a retry that arrives meanwhile is a repeat too.
  if (cid) sentCids.add(s.id, cid);
  const images = files.filter((f) => IMAGE_TYPES.includes(f.mime)).map((f) => ({ mediaType: f.mime, data: f.data }));
  const paths: string[] = [];
  for (const f of files) {
    if (IMAGE_TYPES.includes(f.mime)) continue;
    try {
      paths.push(await invoke<string>("bridge_save_upload", { name: f.name, data: f.data }));
    } catch {
      /* too large or unwritable: that one is left out */
    }
  }
  const body = paths.length ? `${text}${text ? "\n\n" : ""}Attached file${paths.length > 1 ? "s" : ""}: ${paths.join(", ")}` : text;
  // Saving files takes time: the turn may have started meanwhile.
  if (!body.trim() && !images.length) return notSent(s.id, cid, "empty");
  if (!canSend(s)) return notSent(s.id, cid, notNow(s));
  void s.send(body, images, cid);
}

/** Older turns for a phone scrolling up (`ui_page`), from the whole chat. */
async function sendPage(s: ClaudeUiSession, m: Req) {
  const before = typeof m.before === "number" && Number.isInteger(m.before) && m.before >= 0 ? m.before : -1;
  if (before < 0) return;
  const n = typeof m.n === "number" && Number.isInteger(m.n) ? m.n : 50;
  const all = s.chat.turns;
  const { lo, hi } = pageRange(all.length, before, n);
  // Thumbnails first: a page is sent once, it is not polled like the window.
  const waits: Promise<void>[] = [];
  for (let i = lo; i < hi; i++) all[i].user?.pics?.forEach((p, k) => waits.push(thumbWait(`${s.id}:${all[i].key}:${k}`, p)));
  await Promise.all(waits);
  const page = slicePage(all.length, before, n, haveOf(m.have), (ix) => {
    const o = simpleTurn(all[ix], s.cwd, s.id);
    return { o, s: JSON.stringify(o) };
  });
  void invoke("bridge_ui_page", { id: s.id, before, from: page.from, n: all.length, turns: page.turns }).catch(() => {});
}

/** A phone's request id (`q` on `ui_history`), echoed so it can tell its answer. */
const requestIdOf = (v: unknown): string | number | undefined =>
  isStr(v, 64) ? v : typeof v === "number" && Number.isFinite(v) ? v : undefined;

const isWholeNumber = (v: unknown): v is number => typeof v === "number" && Number.isInteger(v) && v >= 0;

/** A folder a phone named: a full path (on this computer). */
const folderOf = (v: unknown): string | undefined => (isStr(v, 4096) && (v.startsWith("/") || /^[A-Za-z]:[\\/]/.test(v)) ? v : undefined);

/** Past Claude sessions for a phone's "Resume" list: of this window's folder,
 *  or of the folder it named (`cwd`, a folder no window has; a look-only
 *  device was stopped at the bridge unless it is open). A page at a time
 *  (`limit`, after `before` / `bid`), searched for `find`. Answers go to every
 *  phone: `q` and `ws` are echoed so each takes its own. */
async function sendHistory(m: Req) {
  const q = requestIdOf(m.q);
  const named = m.cwd != null;
  const asked = folderOf(m.cwd);
  const ws = named ? undefined : getCurrentWebviewWindow().label;
  const find = isStr(m.find, 200) && m.find.trim() ? m.find.trim() : undefined;
  const answer = (cwd: string, sessions: unknown[], extra: { more?: boolean; next?: unknown; error?: string } = {}) =>
    void invoke("bridge_ui_history", { cwd, sessions, ws, q, find, more: extra.more ?? null, next: extra.next ?? null, error: extra.error ?? null }).catch(() => {});
  if (named && !asked) return answer(isStr(m.cwd, 4096) ? m.cwd : "", [], { error: "the folder must be a full path" });
  if (!asked && !workspace.root && workspace.host) return answer("", [], { error: "Claude UI sessions run on this computer. Use a terminal for server folders." });
  const cwd = asked ?? workspace.root ?? (await homeDir().catch(() => null));
  if (!cwd) return answer("", [], { error: "no folder" });
  interface Row { id: string; title: string; lastPrompt?: string; modified: number; size: number; firstPrompt?: string | null; count?: number; branch?: string | null }
  interface Page { rows: Row[]; more: boolean; next: { m: number; id: string } | null }
  let page: Page;
  try {
    page = await invoke<Page>("claude_history_page", {
      cwd,
      find: find ?? null,
      before: isWholeNumber(m.before) ? m.before : null,
      bid: isStr(m.bid, 64) ? m.bid : null,
      limit: isWholeNumber(m.limit) && m.limit > 0 ? Math.min(m.limit, 200) : null,
    });
  } catch (e) {
    return answer(cwd, [], { error: String(e) });
  }
  // Rows already open as a chat, by Claude session id: the phone jumps to them.
  const open = new Map<string, string>();
  for (const r of terminal.sessions) {
    const sid = r.kind === "claude-ui" ? claudeUi.get(r.id)?.sessionId : undefined;
    if (sid) open.set(sid, r.id);
  }
  const sessions = page.rows.map((h) => {
    const row: Json = {
      id: h.id,
      t: clip(h.title, 120),
      p: clip(h.lastPrompt ?? "", 160),
      m: h.modified,
      sz: h.size,
      rid: open.get(h.id) ?? null,
      c: h.count ?? 0,
    };
    if (h.firstPrompt) row.f = clip(h.firstPrompt, 160);
    if (h.branch) row.br = clip(h.branch, 120);
    return row;
  });
  answer(cwd, sessions, { more: page.more, next: page.more ? page.next : null });
}

/** What became of a phone's Allow / Deny (`ui_answer`): to every phone, as the
 *  one that answered from its session list is not watching the chat. */
function answered(id: string, req: unknown, ok: boolean, why?: "stale") {
  if (!isStr(req, 128)) return;
  void invoke("bridge_ui_answer", { id, req, ok, why: why ?? null }).catch(() => {});
}

export async function handleUi(m: Req) {
  if (m.op === "ui_history") {
    await sendHistory(m);
    return;
  }
  if (m.op === "ui_open") {
    await settings.setTerminalOpen(true);
    // Resume a past session (as a chat, or in a terminal), or start a new chat.
    const resume = typeof m.resume === "string" && /^[0-9a-f-]{36}$/i.test(m.resume) ? m.resume : undefined;
    const title = isStr(m.title, 120) ? m.title : undefined;
    if (resume && m.terminal === true) claudeUi.openInTerminal(resume, title);
    else await claudeUi.open(resume ? { resume, title } : {});
    return;
  }
  const s = isStr(m.id, 64) ? claudeUi.get(m.id) : undefined;
  const cid = m.op === "ui_send" ? cidOf(m.cid) : undefined;
  if (cid === null) return; // a message with a bad id: see cidOf
  if (!s) {
    if (isStr(m.id, 64)) notSent(m.id, cid, "gone");
    return;
  }
  const pending = (): PermissionRequest | undefined => s.pending.find((p) => p.requestId === m.req);
  switch (m.op) {
    case "ui_send": {
      // The same message again (a retry after the connection dropped): sent already.
      if (cid && sentCids.has(s.id, cid)) break;
      const text = isStr(m.text, 64_000) ? m.text.trim() : "";
      const files = attachedOf(m.files);
      if (text || files.length) void sendWithFiles(s, text, files, cid);
      else notSent(s.id, cid, "empty");
      break;
    }
    case "ui_page":
      await sendPage(s, m);
      break;
    case "ui_allow": {
      const req = pending();
      // Answered already (here or on another device), or never asked: nothing waits under it.
      if (!req) {
        answered(s.id, m.req, false, "stale");
        break;
      }
      const answers = answersOf(m.answers);
      const mode = typeof m.mode === "string" && MODE_INFO.some((x) => x.mode === m.mode) ? m.mode : undefined;
      void s.allow(req, {
        always: m.always === true,
        setMode: mode,
        updatedInput: answers ? { ...req.input, answers } : undefined,
      });
      answered(s.id, m.req, true);
      break;
    }
    case "ui_deny": {
      const req = pending();
      if (!req) {
        answered(s.id, m.req, false, "stale");
        break;
      }
      const why = isStr(m.message, 2000) ? m.message.trim() : "";
      void s.deny(req, why ? `The user said: ${why}` : "The user declined this action.");
      answered(s.id, m.req, true);
      break;
    }
    case "ui_pic": {
      const turn = isStr(m.k, 40) ? s.chat.turns.find((t) => t.key === m.k) : undefined;
      const n = typeof m.n === "number" && Number.isInteger(m.n) ? m.n : -1;
      const pic = turn?.user?.pics?.[n];
      if (!turn || !pic) break;
      // Phones get at most a screen-sized copy.
      let mime = pic.mediaType;
      let data = pic.data;
      if (data.length > 1_200_000) {
        try {
          const u = await jpegOf(pic, 1600, 0.85);
          mime = "image/jpeg";
          data = u.slice(u.indexOf(",") + 1);
        } catch {
          break;
        }
      }
      void invoke("bridge_ui_pic", { id: s.id, k: turn.key, n, mime, data }).catch(() => {});
      break;
    }
    case "ui_steps": {
      // Every step of one workflow agent ("Show all N steps").
      const tool = isStr(m.tool, 128) ? s.chat.wfTools.find((t) => t.id === m.tool) : undefined;
      const a = isStr(m.agent, 64) ? tool?.wf?.agents.find((x) => x.agentId === m.agent) : undefined;
      if (!tool || !a) break;
      const r = await s.loadAgentSteps(tool, a, true);
      if (!r) break;
      const steps = r.steps.slice(-MAX_PHONE_STEPS).map((x) => clip(x.text, 200));
      void invoke("bridge_ui_steps", { id: s.id, tool: tool.id, agent: a.agentId, count: r.count, steps }).catch(() => {});
      break;
    }
    case "ui_interrupt":
      void s.interrupt();
      break;
    case "ui_mode":
      // Not "default"-only: Bypass is allowed too, the phone asks for confirmation itself.
      if (typeof m.mode === "string" && MODE_INFO.some((x) => x.mode === m.mode)) void s.setMode(m.mode);
      break;
    case "ui_model":
      if (typeof m.model === "string" && /^[\w.[\]-]{1,64}$/.test(m.model)) void s.setModel(m.model === "default" ? null : m.model);
      break;
    case "ui_effort":
      if (m.level === "ultracode") void s.setUltracode(m.on === true);
      else if (typeof m.level === "string" && (m.level === "auto" || EFFORT_LEVELS.some((l) => l.v === m.level))) void s.setEffort(m.level === "auto" ? null : m.level);
      break;
  }
}
