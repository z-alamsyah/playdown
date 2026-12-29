// How a tool call reads in the chat: its title line and, for edits, its diff.

import type { Json } from "./protocol";
import type { ModelInfo, ToolRow, Turn } from "./model.svelte";

/** Path shown relative to the session folder when it is inside it. */
export function relPath(p: unknown, cwd: string): string {
  const s = typeof p === "string" ? p : "";
  if (!s) return "";
  const base = cwd.endsWith("/") ? cwd : cwd + "/";
  // macOS reports /tmp, /var… as /private/tmp, /private/var… in tool input.
  for (const b of [base, "/private" + base]) if (s.startsWith(b)) return s.slice(b.length);
  return s;
}

export function isAgentTool(name: string): boolean {
  return name === "Task" || name === "Agent";
}

/** Tools never shown as cards (plumbing, not work). */
export function hiddenTool(name: string): boolean {
  return name === "ToolSearch";
}

const VERBS: Record<string, string> = {
  Bash: "Bash",
  BashOutput: "Bash output",
  KillShell: "Stop shell",
  Read: "Read",
  Write: "Write",
  Edit: "Edit",
  MultiEdit: "Edit",
  NotebookEdit: "Edit notebook",
  Grep: "Search",
  Glob: "Find files",
  WebFetch: "Fetch",
  WebSearch: "Web search",
  TodoWrite: "Update todos",
  Task: "Agent",
  Agent: "Agent",
  Skill: "Skill",
  ExitPlanMode: "Plan",
  AskUserQuestion: "Question",
  Workflow: "Workflow",
};

/** "Edit" + "src/app.ts" style title, from the tool name and its input. */
export function toolTitle(t: Pick<ToolRow, "name" | "input">, cwd: string): { verb: string; detail: string } {
  const i: Json = t.input ?? {};
  const name = t.name;
  if (name.startsWith("mcp__")) {
    const [, server = "", tool = ""] = name.split("__");
    return { verb: tool.replace(/_/g, " ") || name, detail: server };
  }
  const verb = VERBS[name] ?? name;
  let detail = "";
  switch (name) {
    case "Bash":
      detail = i.description || i.command || "";
      break;
    case "Read":
    case "Write":
    case "Edit":
    case "MultiEdit":
      detail = relPath(i.file_path, cwd);
      break;
    case "NotebookEdit":
      detail = relPath(i.notebook_path, cwd);
      break;
    case "Grep":
      detail = `${i.pattern ?? ""}${i.path ? `  in ${relPath(i.path, cwd)}` : ""}`;
      break;
    case "Glob":
      detail = i.pattern ?? "";
      break;
    case "WebFetch":
      detail = i.url ?? "";
      break;
    case "WebSearch":
      detail = i.query ?? "";
      break;
    case "TodoWrite":
      detail = Array.isArray(i.todos) ? `${i.todos.length} item${i.todos.length === 1 ? "" : "s"}` : "";
      break;
    case "Task":
    case "Agent":
      detail = [i.subagent_type, i.description].filter(Boolean).join(" · ");
      break;
    case "Skill":
      detail = i.skill ?? i.command ?? "";
      break;
    default: {
      const first = Object.values(i).find((v) => typeof v === "string");
      detail = typeof first === "string" ? first : "";
    }
  }
  return { verb, detail: String(detail).split("\n")[0] };
}

export interface DiffLine {
  kind: "add" | "del" | "ctx" | "hunk";
  text: string;
}

/** What the chat shows of a tool's structured result. The rest is dropped: an
 *  Edit carries the whole file as it was, a Read the whole file once more. */
export function shownMeta(m: Json, result = ""): Json | undefined {
  const out: Json = {};
  if (Array.isArray(m.structuredPatch) && m.structuredPatch.length) out.structuredPatch = m.structuredPatch;
  if (typeof m.file?.numLines === "number") out.file = { numLines: m.file.numLines };
  // Mostly the same text as the result: kept once.
  if (typeof m.stdout === "string" || typeof m.stderr === "string") {
    const text = [m.stdout, m.stderr].filter(Boolean).join("\n");
    if (text.trimEnd() !== result.trimEnd()) {
      out.stdout = m.stdout;
      out.stderr = m.stderr;
    }
  }
  return Object.keys(out).length ? out : undefined;
}

/** Diff of an Edit/Write/MultiEdit call: the CLI's structuredPatch when the
 *  result has one, else old → new from the input. */
export function toolDiff(t: ToolRow): DiffLine[] | null {
  const patch = t.meta?.structuredPatch;
  if (Array.isArray(patch) && patch.length) {
    const out: DiffLine[] = [];
    for (const h of patch) {
      out.push({ kind: "hunk", text: `@@ -${h.oldStart},${h.oldLines} +${h.newStart},${h.newLines} @@` });
      for (const l of (h.lines ?? []) as string[]) {
        const c = l[0];
        out.push({ kind: c === "+" ? "add" : c === "-" ? "del" : "ctx", text: l.slice(1) });
      }
    }
    return out;
  }
  const i = t.input ?? {};
  const pair = (a: string, b: string): DiffLine[] => [
    ...(a ? a.split("\n").map((text) => ({ kind: "del" as const, text })) : []),
    ...(b ? b.split("\n").map((text) => ({ kind: "add" as const, text })) : []),
  ];
  if (t.name === "Edit" && (typeof i.old_string === "string" || typeof i.new_string === "string")) {
    return pair(i.old_string ?? "", i.new_string ?? "");
  }
  if (t.name === "MultiEdit" && Array.isArray(i.edits)) {
    return i.edits.flatMap((e: Json, n: number) => [
      ...(n ? [{ kind: "hunk" as const, text: "…" }] : []),
      ...pair(e.old_string ?? "", e.new_string ?? ""),
    ]);
  }
  if (t.name === "Write" && typeof i.content === "string") return pair("", i.content);
  return null;
}

/** "claude-sonnet-5-5" -> "Sonnet 5.5". */
export function prettyModel(m: string | null | undefined): string {
  if (!m) return "Default model";
  const x = /claude-(\w+)-(\d+)-(\d+)/.exec(m);
  return x ? `${x[1][0].toUpperCase()}${x[1].slice(1)} ${x[2]}.${x[3]}` : m;
}

export function fmtTokens(n: number): string {
  if (n >= 1000) return `${(n / 1000).toFixed(n >= 100_000 ? 0 : 1)}k`;
  return String(n);
}

export function fmtDuration(ms: number): string {
  const s = Math.round(ms / 1000);
  if (s < 60) return `${s}s`;
  return `${Math.floor(s / 60)}m ${s % 60}s`;
}

export function ago(ms: number): string {
  const d = (Date.now() - ms) / 1000;
  if (d < 60) return "just now";
  if (d < 3600) return `${Math.floor(d / 60)}m ago`;
  if (d < 86400) return `${Math.floor(d / 3600)}h ago`;
  if (d < 86400 * 30) return `${Math.floor(d / 86400)}d ago`;
  return new Date(ms).toLocaleDateString();
}

/** "don't ask again" label for a permission request, from the CLI's suggestion. */
export function alwaysLabel(s: Json[] | undefined, cwd: string): string | null {
  if (!s?.length) return null;
  const mode = s.find((x) => x.type === "setMode");
  if (mode?.mode === "acceptEdits") return "Yes, allow all edits this session";
  const rules = s.flatMap((x) => (Array.isArray(x.rules) ? x.rules : []));
  const dirs = s.flatMap((x) => (Array.isArray(x.directories) ? x.directories : []));
  if (rules.length) {
    const r = rules.map((r: Json) => (r.ruleContent ? `${r.toolName}(${r.ruleContent})` : r.toolName)).join(", ");
    return `Yes, and don't ask again for ${r}`;
  }
  if (dirs.length) return `Yes, and allow access to ${dirs.map((d: string) => relPath(d, cwd) || d).join(", ")}`;
  return "Yes, and don't ask again";
}

/** The CLI answers some commands itself, at no cost: "/model x", "/effort x".
 *  Those read as a divider ("Switched to X") instead of text, so they can't
 *  be mistaken for a message from Claude or from the user. `label` is null
 *  for a plain reply with nothing to summarise. */
export function localReply(t: Turn): { label: string | null; text: string } | null {
  if (!t.user?.command || !t.done || (t.result?.durationMs ?? 0) >= 1000) return null; // answered by the CLI itself, no model call
  // Only plain replies (a model change sent mid-turn adds a second one).
  const replies = t.rows.filter((r) => r.kind === "text" || r.kind === "notice");
  if (!replies.length || replies.length !== t.rows.length) return null;
  const first = replies[0];
  if (first.kind !== "text" && first.kind !== "notice") return null;
  const text = first.text.replace(/`/g, "").trim();
  let label: string | null = null;
  const cap = (w: string) => w[0].toUpperCase() + w.slice(1);
  let m: RegExpExecArray | null;
  if ((m = /^Set model to (.+?)(?: for this session| \(|$)/.exec(text))) label = `Switched to ${prettyModel(m[1])}`;
  else if ((m = /^(?:Set effort level to|Effort level set to) (\w+)/.exec(text))) label = `Effort: ${cap(m[1])}`;
  else if ((m = /^Ultracode (on|off)/.exec(text))) label = `Ultracode ${m[1]}`;
  return { label, text };
}

/** What you sent in this chat, oldest first, to bring back in the message box.
 *  The same text twice in a row counts once; the model and effort commands are
 *  left out, since the menus under the box send them too. */
export function sentTexts(turns: Turn[]): string[] {
  const out: string[] = [];
  for (const { user } of turns) {
    const text = user?.text.trim();
    if (!text || text === out.at(-1) || user?.command === "/model" || user?.command === "/effort") continue;
    out.push(text);
  }
  return out;
}

// ---- model + effort choices (desktop menu and phone view) --------------------

// Shown until the CLI's own list arrives (same wording the CLI uses).
const MODELS_FALLBACK: ModelInfo[] = [
  { value: "default", displayName: "Default (recommended)", description: "Use the default model" },
  { value: "opus", displayName: "Opus", description: "Opus 5.5 · For complex work and everyday tasks" },
  { value: "fable", displayName: "Fable", description: "Fable 5.2 · For your toughest challenges" },
  { value: "sonnet", displayName: "Sonnet", description: "Sonnet 5.5 · Most efficient for simpler tasks" },
  { value: "haiku", displayName: "Haiku", description: "Haiku 5.5 · Fastest for quick answers" },
];
// Pinned versions the CLI accepts by full name but its own list omits.
const MODELS_EARLIER: ModelInfo[] = [
  { value: "claude-opus-4-8", displayName: "Opus 4.8", description: "Opus 4.8 · Earlier version" },
  { value: "claude-sonnet-4-6", displayName: "Sonnet 4.6", description: "Sonnet 4.6 · Earlier version" },
  { value: "claude-haiku-4-5", displayName: "Haiku 4.5", description: "Haiku 4.5 · Earlier version" },
];
export const EFFORT_LEVELS = [
  { v: "low", label: "Low" },
  { v: "medium", label: "Medium" },
  { v: "high", label: "High" },
  { v: "xhigh", label: "Extra high" },
  { v: "max", label: "Max" },
] as const;

export interface ModelChoice {
  value: string;
  title: string;
  sub: string;
  earlier: boolean;
  /** The full model name the alias currently means (from the CLI). */
  resolved?: string;
}

/** "Opus 5.5 · blurb · price" → title "Opus 5.5", sub "blurb · price". */
function modelParts(m: ModelInfo): { title: string; sub: string } {
  if (m.value === "default") return { title: m.displayName, sub: m.description };
  const [first, ...rest] = m.description.split(" · ");
  return rest.length ? { title: first, sub: rest.join(" · ") } : { title: m.displayName, sub: m.description };
}

/** The models to offer: the CLI's list (or the fallback) then the pinned earlier ones. */
export function modelChoices(fromCli: ModelInfo[]): ModelChoice[] {
  const main = (fromCli.length ? fromCli : MODELS_FALLBACK).map((m) => ({ value: m.value, ...modelParts(m), earlier: false, resolved: m.resolvedModel }));
  const old = MODELS_EARLIER.map((m) => ({ value: m.value, title: m.displayName, sub: "Pinned version", earlier: true }));
  return [...main, ...old];
}

/** Files a phone attached were saved on this computer and named at the end of
 *  the message ("Attached file: /…/playdown-uploads/…/a.txt"). Splits that
 *  line off, so the message shows its text and the files as chips. */
export function splitAttached(text: string): { body: string; files: { name: string; path: string }[] } {
  const m = /\n*Attached files?: (\S[^\n]*)$/.exec(text);
  if (!m) return { body: text, files: [] };
  const all = m[1].split(", ");
  // A phone's uploads, or files attached on this computer (every one a full path).
  const full = all.every((p) => /^(\/|[A-Za-z]:[\\/])/.test(p));
  const paths = full ? all : all.filter((p) => p.includes("/playdown-uploads/"));
  if (!paths.length) return { body: text, files: [] };
  return { body: text.slice(0, m.index), files: paths.map((path) => ({ path, name: fileName(path) })) };
}

export const fileName = (path: string) => path.slice(Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\")) + 1);

/** A message with files of this computer: Claude reads them by their path. */
export function withFiles(text: string, files: string[]): string {
  if (!files.length) return text;
  const line = `Attached file${files.length > 1 ? "s" : ""}: ${files.join(", ")}`;
  return text.trim() ? `${text.trim()}\n\n${line}` : line;
}

/** What an agent is doing: its newest tool call. */
export function agentStep(t: ToolRow | undefined, cwd: string): string {
  if (!t) return "";
  for (let i = t.children.length - 1; i >= 0; i--) {
    const c = t.children[i];
    if (c.kind !== "tool" || hiddenTool(c.name)) continue;
    const { verb, detail } = toolTitle(c, cwd);
    return detail ? `${verb}: ${detail}` : verb;
  }
  return "Starting…";
}

export type BgPhase = "running" | "done" | "failed" | "stopped" | "unknown";

/** Where a background Agent call stands. Replayed from a transcript, a task that
 *  never reported back is "unknown", not "running". */
export function bgPhase(t: Pick<ToolRow, "bg" | "bgLive">): BgPhase {
  const s = (t.bg?.status ?? "").toLowerCase();
  if (/^(completed|done|success)/.test(s)) return "done";
  if (/^(failed|error)/.test(s)) return "failed";
  if (/^(stopped|killed|cancel)/.test(s)) return "stopped";
  return t.bgLive ? "running" : "unknown";
}

export const BG_LABEL: Record<BgPhase, string> = { running: "running", done: "done", failed: "failed", stopped: "stopped", unknown: "no result" };

// ---- time of a message -----------------------------------------------------------

/** "09:15" (or "9:15 AM"): the clock as the system is set to show it. */
export const fmtClock = (ms: number) => new Date(ms).toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" });

/** The full date and time, with seconds, for a tooltip. */
export const fmtFull = (ms: number) => new Date(ms).toLocaleString(undefined, { dateStyle: "full", timeStyle: "medium" });

const dayStart = (ms: number) => new Date(new Date(ms).toDateString()).getTime();

/** The divider to show before a message sent at `ms`, when it falls on another day than the one
 *  before it (`prev`; none for the first message, which only gets one if it is not today). */
export function dayBreak(prev: number | undefined, ms: number | undefined): string | null {
  if (ms === undefined) return null;
  const today = dayStart(Date.now());
  const day = dayStart(ms);
  if (prev === undefined ? day === today : dayStart(prev) === day) return null;
  if (day === today) return "Today";
  const y = new Date(today);
  y.setDate(y.getDate() - 1); // calendar yesterday (a day is not always 24 h)
  if (day === y.getTime()) return "Yesterday";
  return new Date(ms).toLocaleDateString(undefined, { weekday: "short", day: "numeric", month: "short", ...(new Date(ms).getFullYear() !== new Date().getFullYear() ? { year: "numeric" } : {}) });
}
