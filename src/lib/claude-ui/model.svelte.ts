// Turns stream-json lines (live) and transcript rows (history) into what the
// chat shows: turns of a user prompt followed by rows (text, thinking, tool
// calls, notices). Tool results attach to their tool call by id; a subagent's
// own work nests under its Agent card via parent_tool_use_id.

import { resultText, type ContentBlock, type Json, type Line } from "./protocol";
import { isAgentTool } from "./tools";
import { readModelUsage } from "./usage";
import { agentRunning, applyProgress, applyToolCalls, newWorkflow, taskLine, type TaskLine, type WfState } from "./workflow";

export interface TextRow { kind: "text"; key: string; text: string; streaming: boolean }
export interface ThinkingRow { kind: "thinking"; key: string; text: string; streaming: boolean; startedAt: number; ms?: number }
export interface ModelInfo {
  value: string;
  displayName: string;
  description: string;
  resolvedModel?: string;
  supportedEffortLevels?: string[];
}
export interface NoticeRow { kind: "notice"; key: string; text: string; level: "info" | "warn" | "error" }
export interface CompactRow { kind: "compact"; key: string; summary?: string }
export interface ToolRow {
  kind: "tool";
  key: string;
  id: string;
  name: string;
  input: Json;
  /** Streaming input JSON, until the block completes. */
  partial: string;
  result?: string;
  isError?: boolean;
  /** The CLI's structured result (stdout/stderr, structuredPatch, …). */
  meta?: Json;
  done: boolean;
  startedAt: number;
  /** Rows of a subagent working under this tool call. */
  children: Row[];
  /** Subagent rows were fetched from its transcript (history). */
  childrenLoaded?: boolean;
  /** Launched in the background (an Agent call): its tool result is only the
   *  launch receipt, the outcome arrives later as a notification. */
  background?: boolean;
  /** Launched by this process, so "running" can be believed. One replayed from
   *  a transcript that never reported back is only "no result". */
  bgLive?: boolean;
  /** Id the CLI gave the background task (for TaskStop). */
  taskId?: string;
  /** Background task state (task_* system events, then the notification). */
  bg?: BgState;
  /** A Workflow call's run (phases, agents). */
  wf?: WfState;
}
/** A background task ended: one line (`Command "go test" finished`). */
export interface TaskLineRow extends TaskLine { kind: "taskline"; key: string }
export interface BgState {
  status: string;
  summary?: string;
  /** What the agent reported when it finished. */
  result?: string;
  tokens?: number;
  toolUses?: number;
  ms?: number;
}
/** Work that goes on apart from the turn: background agents, workflows and commands
 *  (and an agent the turn is waiting for). */
export interface Running {
  id: string;
  kind: "agent" | "workflow" | "command";
  name: string;
  startedAt: number;
  /** The tool call that started it. */
  toolId?: string;
  /** The turn waits for it: not on the CLI's list of background work. */
  waits?: boolean;
}
export type Row = TextRow | ThinkingRow | NoticeRow | CompactRow | ToolRow | TaskLineRow;

/** A picture on one of your messages (kept so it can be shown and opened). */
export interface Pic {
  mediaType: string;
  data: string; // base64
}
export const MAX_PICS = 8;

export interface Turn {
  key: string;
  /** `cid`: the id a phone gave the message it sent (chat sync v2); the turn
   *  showing up with it is the phone's confirmation. */
  user?: { text: string; images?: number; command?: string; pics?: Pic[]; cid?: string };
  rows: Row[];
  done: boolean;
  result?: { costUsd?: number; durationMs?: number; isError?: boolean };
  /** The CLI's id of the last reply line in this turn: a place to fork a session from. */
  lastUuid?: string;
  /** When the message was sent, and when the newest reply line of the turn was written (ms). */
  at?: number;
  endAt?: number;
}

/** A line's ISO `timestamp` as ms, or undefined. */
function stamp(v: unknown): number | undefined {
  const n = typeof v === "string" ? Date.parse(v) : NaN;
  return Number.isFinite(n) ? n : undefined;
}

const runningKind = (type: unknown): Running["kind"] => (type === "local_agent" ? "agent" : type === "local_workflow" ? "workflow" : "command");

let keySeq = 0;
const nextKey = () => `k${++keySeq}`;

/** Text blocks of a user message, joined. */
function userText(content: unknown): string {
  if (typeof content === "string") return content;
  if (!Array.isArray(content)) return "";
  return content
    .filter((b: any) => b?.type === "text")
    .map((b: any) => b.text ?? "")
    .join("\n");
}

function tag(text: string, name: string): string | undefined {
  const m = text.match(new RegExp(`<${name}>([\\s\\S]*?)</${name}>`));
  return m ? m[1].trim() : undefined;
}

export class ChatModel {
  turns = $state<Turn[]>([]);
  sessionId = $state<string | null>(null);
  model = $state<string | null>(null);
  permissionMode = $state<string>("default");
  commands = $state<{ name: string; description?: string; argumentHint?: string }[]>([]);
  /** Models the CLI offers (from its initialize reply). */
  models = $state<ModelInfo[]>([]);
  /** Effort level / Ultracode as last set from the picker (null = the model's default). */
  effort = $state<string | null>(null);
  ultracode = $state(false);
  /** The user pressed stop: the turn's "error" result is expected, not a failure. */
  stopRequested = false;
  /** A turn is in progress (prompt sent, no result yet). */
  busy = $state(false);
  /** Tokens in context after the last top-level reply. */
  contextTokens = $state(0);
  costUsd = $state(0);
  /** Context window of `contextFor` (tokens), from the latest result's
   *  `modelUsage` (usage.ts); 0 until a turn of this process has ended. */
  contextWindow = $state(0);
  contextFor = $state<string | null>(null);
  /** Input (cache included) and output tokens of every model, running totals
   *  of the Claude process as its latest result states them. */
  tokensIn = $state(0);
  tokensOut = $state(0);
  /** The transcript started before what was loaded. */
  truncated = $state(false);

  /** Workflow calls of this chat (for the bar above the composer). */
  wfTools = $state<ToolRow[]>([]);
  /** What runs right now apart from the turn itself. */
  running = $state<Running[]>([]);

  private tools = new Map<string, ToolRow>();
  private byTaskId = new Map<string, ToolRow>();
  /** Tasks already shown as ended (live event and transcript line say it twice). */
  private endedTasks = new Set<string>();
  private stream = new Map<string, Row>();
  private finalized = new Map<string, number>();
  private streamMsg: string | null = null;
  private loadingHistory = false;

  // ---- helpers -------------------------------------------------------------

  private push<T extends Row>(list: Row[], row: T): T {
    list.push(row);
    return list[list.length - 1] as T;
  }

  private lastTurn(): Turn {
    if (!this.turns.length) this.turns.push({ key: nextKey(), rows: [], done: false });
    return this.turns[this.turns.length - 1];
  }

  /** Where Claude's own activity goes, with no prompt of yours to answer: a turn of its
   *  own, so the one that ended keeps its duration and cost. */
  private ownTurn(): Turn {
    const last = this.turns[this.turns.length - 1];
    if (last && (!last.done || (!last.user && !last.result))) return last;
    this.turns.push({ key: nextKey(), rows: [], done: true });
    return this.turns[this.turns.length - 1];
  }

  /** Claude started working without a prompt: a background task reported back. */
  private wake() {
    if (this.busy) return;
    this.busy = true;
    this.stopRequested = false;
    this.ownTurn().done = false;
  }

  /** Agents or workflows are at work. Commands do not count: a dev server runs for days. */
  get agentsRunning(): boolean {
    return this.running.some((r) => r.kind !== "command");
  }

  toolRow(id: string | undefined): ToolRow | undefined {
    return id ? this.tools.get(id) : undefined;
  }

  /** The CLI's full list of background work, sent on every change. */
  private listRunning(list: Json[]) {
    const had = new Map(this.running.map((r) => [r.id, r]));
    const waits = this.running.filter((r) => r.waits && !list.some((x) => x.task_id === r.id));
    this.running = [
      ...waits,
      ...list.map((x): Running => ({
        id: String(x.task_id),
        kind: runningKind(x.task_type),
        name: String(x.description ?? ""),
        startedAt: had.get(x.task_id)?.startedAt ?? (typeof x.start_time === "number" ? x.start_time : Date.now()),
        toolId: had.get(x.task_id)?.toolId,
      })),
    ];
  }

  /** task_* events: what the list does not say (the tool call, an agent the turn waits
   *  for), and all of it for a CLI too old to send the list. */
  private trackRunning(line: Line, st: string) {
    const at = this.running.findIndex((r) => r.id === line.task_id);
    if (st === "task_notification") {
      if (at >= 0) this.running.splice(at, 1);
    } else if (st === "task_started" && typeof line.task_id === "string") {
      const kind = runningKind(line.task_type);
      const waits = line.is_backgrounded === false;
      if (at >= 0) this.running[at].toolId = line.tool_use_id;
      else if (!line.owned_by_subagent && !(waits && kind === "command")) {
        this.running.push({ id: line.task_id, kind, name: String(line.description ?? ""), startedAt: Date.now(), toolId: line.tool_use_id, waits });
      }
    }
  }

  /** Where rows of this line go: under a parent tool call, or the turn. */
  private target(parent?: string | null): Row[] {
    if (parent) {
      const t = this.tools.get(parent);
      if (t) return t.children;
    }
    return this.lastTurn().rows;
  }

  private notice(text: string, level: NoticeRow["level"] = "info", parent?: string | null) {
    if (!text.trim()) return;
    this.push(this.target(parent), { kind: "notice", key: nextKey(), text, level });
  }

  /** A task ended: one line, once per task. */
  private taskEnded(summary: unknown, status: string | undefined, taskId: string | undefined, parent?: string | null) {
    if (typeof summary !== "string" || !summary.trim()) return;
    if (taskId) {
      if (this.endedTasks.has(taskId)) return;
      this.endedTasks.add(taskId);
    }
    const rows = parent || this.busy || this.loadingHistory ? this.target(parent) : this.ownTurn().rows;
    this.push(rows, { kind: "taskline", key: nextKey(), ...taskLine(summary, status) });
  }

  /** An agent's report belongs in its card; the chat only says that it ended. */
  private endText(t: ToolRow | undefined, status: string | undefined, summary: unknown): unknown {
    if (!t?.background) return summary;
    const how = !status || status === "completed" ? "finished" : status === "failed" ? "failed" : "was stopped";
    return `Agent "${t.input?.description || "Agent"}" ${how}`;
  }

  /** The run of a Workflow call, made on first need. */
  private workflowOf(t: ToolRow, live: boolean): WfState {
    if (!t.wf) {
      t.wf = newWorkflow(live ? "running" : "unknown");
      t.wf.live = live;
      this.wfTools.push(t);
    }
    return t.wf!;
  }

  /** task_* events of a Workflow call. */
  private workflowEvent(t: ToolRow, line: Line, st: string) {
    const wf = this.workflowOf(t, true);
    if (typeof line.task_id === "string") wf.taskId = line.task_id;
    if (typeof line.workflow_name === "string") wf.name = line.workflow_name;
    if (st === "task_started") {
      wf.status = "running";
      if (typeof line.description === "string") wf.description = line.description;
      wf.startedAt ??= Date.now();
    }
    if (Array.isArray(line.workflow_progress)) applyProgress(wf, line.workflow_progress);
    if (Array.isArray(line.workflow_agent_tool_calls)) applyToolCalls(wf, line.workflow_agent_tool_calls);
    if (line.usage && typeof line.usage === "object") {
      if (typeof line.usage.total_tokens === "number") wf.tokens = line.usage.total_tokens;
      if (typeof line.usage.tool_uses === "number") wf.toolUses = line.usage.tool_uses;
    }
    if (st === "task_updated" && typeof line.patch?.status === "string") {
      wf.status = line.patch.status;
      if (wf.status !== "running") wf.endedAt ??= Date.now();
    }
    if (st === "task_notification") {
      wf.status = typeof line.status === "string" ? line.status : "completed";
      wf.endedAt ??= Date.now();
      this.taskEnded(line.summary, line.status, wf.taskId);
    }
  }

  private newTool(b: ContentBlock, list: Row[], streaming: boolean): ToolRow {
    const row = this.push(list, {
      kind: "tool",
      key: nextKey(),
      id: b.id ?? nextKey(),
      name: b.name ?? "Tool",
      input: (b.input as Json) ?? {},
      partial: "",
      done: false,
      startedAt: Date.now(),
      children: [],
    } satisfies ToolRow);
    if (!streaming) row.partial = "";
    this.tools.set(row.id, row);
    return row;
  }

  /** A full content block arrived (live or history): add or finish its row. */
  private block(b: ContentBlock, list: Row[], existing?: Row, extra?: Json) {
    if (b.type === "text") {
      if (existing?.kind === "text") {
        existing.text = b.text ?? existing.text;
        existing.streaming = false;
      } else if ((b.text ?? "").trim()) {
        this.push(list, { kind: "text", key: nextKey(), text: b.text ?? "", streaming: false });
      }
    } else if (b.type === "thinking" || b.type === "redacted_thinking") {
      if (existing?.kind === "thinking") {
        if (b.thinking) existing.text = b.thinking;
        existing.streaming = false;
        existing.ms ??= Date.now() - existing.startedAt;
      } else {
        this.push(list, {
          kind: "thinking",
          key: nextKey(),
          text: b.thinking ?? "",
          streaming: false,
          startedAt: 0,
          ms: typeof extra?.thinkingDurationMs === "number" ? extra.thinkingDurationMs : undefined,
        });
      }
    } else if (b.type === "tool_use" || b.type === "server_tool_use" || b.type === "mcp_tool_use") {
      if (existing?.kind === "tool") {
        existing.input = (b.input as Json) ?? existing.input;
        existing.partial = "";
      } else {
        this.newTool(b, list, false);
      }
    }
  }

  private attachResult(b: ContentBlock, meta?: Json) {
    const t = b.tool_use_id ? this.tools.get(b.tool_use_id) : undefined;
    if (!t) return;
    t.result = resultText(b.content);
    t.isError = !!b.is_error;
    if (meta && typeof meta === "object") t.meta = meta;
    t.done = true;
    // An Agent launched in the background returns a receipt, not a result.
    if (isAgentTool(t.name) && /^Async agent launched/.test(t.result ?? "")) {
      t.background = true;
      t.bgLive = !this.loadingHistory;
      t.bg ??= { status: "running" };
      const id = /agentId: (\w+)/.exec(t.result ?? "")?.[1];
      if (id) {
        t.taskId = id;
        this.byTaskId.set(id, t);
      }
      t.result = undefined;
    }
    // TaskStop ended a background task that never reported back.
    if (t.name === "TaskStop" && !t.isError) {
      const target = this.byTaskId.get(String(t.input?.task_id ?? ""));
      if (target && (!target.bg || /^(running|started|progress|updated)$/i.test(target.bg.status))) {
        target.bg = { ...target.bg, status: "stopped" };
      }
    }
    // A Workflow call returns at once ("launched in background") with its run's ids.
    if (t.name === "Workflow" && meta && typeof meta.runId === "string") {
      const wf = this.workflowOf(t, meta.status === "async_launched" && !this.loadingHistory);
      wf.runId = meta.runId;
      if (typeof meta.taskId === "string") wf.taskId = meta.taskId;
      if (typeof meta.workflowName === "string") wf.name ??= meta.workflowName;
      if (typeof meta.summary === "string") wf.description ??= meta.summary;
    }
  }

  /** End the turn: anything still marked running was cut off. */
  private settle() {
    for (const t of this.tools.values()) if (!t.done) t.done = true;
    for (const r of this.stream.values()) {
      if (r.kind === "text" || r.kind === "thinking") r.streaming = false;
    }
    this.stream.clear();
  }

  // ---- live ----------------------------------------------------------------

  addUser(text: string, pics: Pic[] = [], cid?: string) {
    // "/model x" is a command, not a message: it must not look like one of ours.
    const name = /^\/([\w:-]+)(\s|$)/.exec(text)?.[1];
    const command = name && (!this.commands.length || this.commands.some((c) => c.name === name)) ? `/${name}` : undefined;
    this.stopRequested = false;
    const user: Turn["user"] = { text, images: pics.length, command, pics: pics.slice(0, MAX_PICS) };
    if (cid) user.cid = cid;
    this.turns.push({ key: nextKey(), user, rows: [], done: false, at: Date.now() });
    this.busy = true;
  }

  ingest(line: Line) {
    switch (line.type) {
      case "system": return this.system(line);
      case "stream_event": return this.streamEvent(line);
      case "assistant": return this.assistant(line, true);
      case "user": return this.user(line, true);
      case "result": return this.result(line);
    }
  }

  private system(line: Line) {
    const st = line.subtype;
    if (st === "init") {
      this.sessionId = line.session_id ?? this.sessionId;
      this.model = line.model ?? this.model;
      if (typeof line.permissionMode === "string") this.permissionMode = line.permissionMode;
      return;
    }
    if (st === "compact_boundary") {
      this.push(this.lastTurn().rows, { kind: "compact", key: nextKey() });
      return;
    }
    if (st === "status") {
      if (line.status === "requesting") this.wake();
      return;
    }
    if (st === "background_tasks_changed") {
      if (Array.isArray(line.tasks)) this.listRunning(line.tasks);
      return;
    }
    if (st === "task_started" || st === "task_progress" || st === "task_updated" || st === "task_notification") {
      this.trackRunning(line, st);
      const tid = line.tool_use_id ?? line.toolUseId;
      const t = tid ? this.tools.get(tid) : undefined;
      // A subagent's own commands (a workflow's agents run many) are not rows of this
      // chat; only one that belongs to a row we show (a Bash of an Agent card) keeps its status.
      if (line.owned_by_subagent && !t) return;
      if (t && !line.owned_by_subagent && (t.wf || t.name === "Workflow" || line.task_type === "local_workflow")) return this.workflowEvent(t, line, st);
      const summary = line.summary ?? line.description ?? line.message;
      if (t) {
        t.bg = { ...t.bg, status: line.status ?? st.replace("task_", ""), summary: typeof summary === "string" ? summary : t.bg?.summary };
        // A background agent's finish: its summary is the report, usage is its totals.
        if (st === "task_notification" && t.background && !line.owned_by_subagent) {
          const u = line.usage ?? {};
          const n = (v: unknown) => (typeof v === "number" && v > 0 ? v : undefined);
          t.bg.result = line.summary_is_report && typeof line.summary === "string" ? line.summary : t.bg.result;
          t.bg.tokens = n(u.total_tokens) ?? t.bg.tokens;
          t.bg.toolUses = n(u.tool_uses) ?? t.bg.toolUses;
          t.bg.ms = n(u.duration_ms) ?? n(line.duration_ms) ?? t.bg.ms;
        }
      }
      if (st === "task_notification" && !line.owned_by_subagent) this.taskEnded(this.endText(t, line.status, line.summary ?? summary), line.status, line.task_id);
      return;
    }
    if (st === "informational") {
      if (line.tag === "hook_no_verdict") return;
      const lvl = line.level === "error" ? "error" : line.level === "warning" ? "warn" : "info";
      // "[ede_diagnostic] ..." is the CLI's own debug line (shown after a stop); not for people.
      if (typeof line.content === "string" && !line.content.startsWith("[ede_diagnostic]")) {
        this.notice(line.content, lvl, line.parent_tool_use_id);
      }
      return;
    }
    if (st === "api_error" || st === "api_retry") {
      const msg = line.error?.message ?? line.message ?? line.content ?? "API error";
      this.notice(typeof msg === "string" ? msg : "API error", st === "api_retry" ? "warn" : "error");
      return;
    }
    if (st === "permission_denied" && typeof line.content === "string") {
      this.notice(line.content, "warn", line.parent_tool_use_id);
    }
  }

  private streamEvent(line: Line) {
    if (line.parent_tool_use_id) return; // subagents show their final messages
    const ev = line.event ?? {};
    if (ev.type === "message_start") this.wake(); // first: it may open the turn these rows go to
    const list = this.lastTurn().rows;
    switch (ev.type) {
      case "message_start":
        this.streamMsg = ev.message?.id ?? null;
        return;
      case "content_block_start": {
        if (!this.streamMsg) return;
        const key = `${this.streamMsg}:${ev.index}`;
        const b = ev.content_block ?? {};
        let row: Row | undefined;
        if (b.type === "text") {
          row = this.push(list, { kind: "text", key: nextKey(), text: b.text ?? "", streaming: true });
        } else if (b.type === "thinking" || b.type === "redacted_thinking") {
          row = this.push(list, { kind: "thinking", key: nextKey(), text: "", streaming: true, startedAt: Date.now() });
        } else if (b.type === "tool_use" || b.type === "server_tool_use" || b.type === "mcp_tool_use") {
          row = this.newTool({ ...b, input: {} }, list, true);
        }
        if (row) this.stream.set(key, row);
        return;
      }
      case "content_block_delta": {
        const row = this.streamMsg ? this.stream.get(`${this.streamMsg}:${ev.index}`) : undefined;
        const d = ev.delta ?? {};
        if (!row) return;
        if (d.type === "text_delta" && row.kind === "text") row.text += d.text ?? "";
        else if (d.type === "thinking_delta" && row.kind === "thinking") row.text += d.thinking ?? "";
        else if (d.type === "input_json_delta" && row.kind === "tool") row.partial += d.partial_json ?? "";
        return;
      }
      case "content_block_stop": {
        const row = this.streamMsg ? this.stream.get(`${this.streamMsg}:${ev.index}`) : undefined;
        if (row?.kind === "thinking") {
          row.streaming = false;
          row.ms = Date.now() - row.startedAt;
        } else if (row?.kind === "text") {
          row.streaming = false;
        } else if (row?.kind === "tool" && row.partial) {
          try {
            row.input = JSON.parse(row.partial);
            row.partial = "";
          } catch {
            /* the final assistant message brings the input */
          }
        }
        return;
      }
    }
  }

  private assistant(line: Line, live: boolean) {
    const msg = line.message ?? {};
    const parent = line.parent_tool_use_id ?? null;
    const list = this.target(parent);
    const blocks = Array.isArray(msg.content) ? msg.content : [];
    if (!parent) {
      const turn = this.lastTurn();
      if (line.uuid) turn.lastUuid = line.uuid;
      turn.endAt = stamp(line.timestamp) ?? (live ? Date.now() : turn.endAt);
    }
    for (const b of blocks) {
      let existing: Row | undefined;
      if (live && !parent && msg.id) {
        const n = this.finalized.get(msg.id) ?? 0;
        this.finalized.set(msg.id, n + 1);
        existing = this.stream.get(`${msg.id}:${n}`);
        // A text block can arrive after a thinking block that never streamed:
        // only reuse a streamed row of the same kind.
        const want = b.type === "text" ? "text" : b.type?.includes("thinking") ? "thinking" : "tool";
        if (existing && existing.kind !== want) existing = undefined;
      }
      this.block(b, list, existing, line);
    }
    if (!parent && msg.usage) {
      const u = msg.usage;
      const ctx = (u.input_tokens ?? 0) + (u.cache_read_input_tokens ?? 0) + (u.cache_creation_input_tokens ?? 0) + (u.output_tokens ?? 0);
      if (ctx > 0) this.contextTokens = ctx;
    }
    if (!parent && msg.model && msg.model !== "<synthetic>") this.model = msg.model; // <synthetic>: a reply the CLI made itself
  }

  private user(line: Line, live: boolean) {
    const content = line.message?.content;
    const meta = line.tool_use_result ?? line.toolUseResult;
    if (Array.isArray(content) && content.some((b: any) => b?.type === "tool_result")) {
      for (const b of content as ContentBlock[]) if (b.type === "tool_result") this.attachResult(b, meta);
      return;
    }
    const text = userText(content);
    if (line.isCompactSummary) {
      const rows = this.lastTurn().rows;
      const last = rows[rows.length - 1];
      if (last?.kind === "compact") last.summary = text;
      else this.push(rows, { kind: "compact", key: nextKey(), summary: text });
      return;
    }
    const out = tag(text, "local-command-stdout") ?? tag(text, "local-command-stderr");
    if (out !== undefined) {
      this.notice(out || "(no output)", "info", line.parent_tool_use_id);
      return;
    }
    if (text.includes("<local-command-caveat>")) return;
    if (line.origin?.kind === "task-notification" || text.startsWith("<task-notification>")) {
      const summary = tag(text, "summary") ?? tag(text, "result") ?? "";
      const tid = tag(text, "tool-use-id");
      const status = tag(text, "status");
      const t = tid ? this.tools.get(tid) : undefined;
      if (t && (t.wf || t.name === "Workflow")) {
        const wf = this.workflowOf(t, false);
        if (status) wf.status = status;
      } else if (t) {
        const num = (k: string) => {
          const v = Number(tag(text, k));
          return Number.isFinite(v) && v > 0 ? v : undefined;
        };
        t.bg = {
          status: status ?? "completed",
          summary,
          result: tag(text, "result"),
          tokens: num("subagent_tokens") ?? num("total_tokens"),
          toolUses: num("tool_uses"),
          ms: num("duration_ms"),
        };
      }
      this.taskEnded(this.endText(t, status, summary), status, tag(text, "task-id"), line.parent_tool_use_id);
      return;
    }
    if (live) return; // our own prompts are added by addUser
    if (line.parent_tool_use_id) return; // a subagent's prompt
    // Claude Code's own note in the transcript, not something you sent.
    if (/^\[Request interrupted by user( for tool use)?\]$/.test(text.trim())) {
      this.notice("Stopped.");
      return;
    }
    const cmd = tag(text, "command-name");
    const blocks = Array.isArray(content) ? content.filter((b: any) => b?.type === "image") : [];
    const images = blocks.length;
    const pics: Pic[] = blocks
      .filter((b: any) => b.source?.type === "base64" && typeof b.source.data === "string" && typeof b.source.media_type === "string")
      .slice(0, MAX_PICS)
      .map((b: any) => ({ mediaType: b.source.media_type, data: b.source.data }));
    if (cmd) {
      const args = tag(text, "command-args") ?? "";
      this.turns.push({ key: nextKey(), user: { text: `${cmd} ${args}`.trim(), command: cmd }, rows: [], done: true, at: stamp(line.timestamp) });
      return;
    }
    if (!text.trim() && !images) return;
    this.turns.push({ key: nextKey(), user: { text, images, pics }, rows: [], done: true, at: stamp(line.timestamp) });
  }

  private result(line: Line) {
    this.busy = false;
    this.settle();
    this.running = this.running.filter((r) => !r.waits);
    const t = this.lastTurn();
    t.done = true;
    t.result = { costUsd: line.total_cost_usd, durationMs: line.duration_ms, isError: !!line.is_error };
    if (typeof line.total_cost_usd === "number") this.costUsd = line.total_cost_usd;
    const mu = readModelUsage(line.modelUsage, this.model);
    if (mu) {
      this.tokensIn = mu.tin;
      this.tokensOut = mu.tout;
      if (mu.ctx) {
        this.contextWindow = mu.ctx;
        this.contextFor = mu.ctxModel;
      }
    }
    if (line.subtype && line.subtype !== "success") {
      // "[ede_diagnostic] ..." lines are the CLI's own debug output, not for people.
      const errs = Array.isArray(line.errors) ? line.errors.filter((e: unknown) => !String(e).startsWith("[ede_diagnostic]")).join("\n") : "";
      if (this.stopRequested && line.subtype === "error_during_execution") {
        this.notice("Stopped.", "info");
      } else {
        const why = line.subtype === "error_max_turns" ? "Stopped: turn limit reached." : errs || line.result || "The turn ended with an error.";
        this.notice(String(why), "error");
      }
    }
  }

  /** The process ended (crash, kill, or close). Its background runs end with it. */
  ended(message?: string) {
    this.busy = false;
    this.settle();
    this.running = [];
    for (const t of this.wfTools) {
      const wf = t.wf;
      if (wf?.status !== "running") continue;
      wf.status = "stopped";
      wf.endedAt ??= Date.now();
      for (const a of wf.agents) if (agentRunning(a)) a.state = "stopped";
    }
    // A background agent dies with the process too.
    for (const t of this.tools.values()) {
      if (t.background && t.bgLive && (!t.bg || /^(running|started|progress|updated)$/i.test(t.bg.status))) {
        t.bg = { ...t.bg, status: "stopped" };
      }
    }
    if (message) this.notice(message, "error");
  }

  // ---- history -------------------------------------------------------------

  /** Where a session forked from this message would start: the last reply before it
   *  (`at`; none when this is the first message). Null if that reply is not loaded. */
  forkPoint(turnKey: string): { at?: string } | null {
    const i = this.turns.findIndex((t) => t.key === turnKey);
    if (i < 0) return null;
    for (let j = i - 1; j >= 0; j--) {
      const u = this.turns[j].lastUuid;
      if (u) return { at: u };
    }
    return this.truncated ? null : {};
  }

  /** Keep the conversation up to the reply `uuid` (a fork starts there). */
  cutAfter(uuid: string) {
    const i = this.turns.findIndex((t) => t.lastUuid === uuid);
    if (i >= 0) this.turns = this.turns.slice(0, i + 1);
  }

  /** Load a transcript (JSON lines from Claude Code's session file). */
  loadTranscript(text: string, truncated: boolean) {
    const entries: Line[] = [];
    for (const l of text.split("\n")) {
      if (!l.trim()) continue;
      try {
        entries.push(JSON.parse(l));
      } catch {
        /* partial or foreign line */
      }
    }
    this.truncated = truncated;
    this.loadingHistory = true;
    for (const e of orderEntries(entries)) {
      if (e.type === "assistant") this.assistant(e, false);
      else if (e.type === "user" && !e.isMeta) this.user(e, false);
      else if (e.type === "system" && e.subtype === "compact_boundary") {
        this.push(this.lastTurn().rows, { kind: "compact", key: nextKey() });
      }
      if (e.sessionId && !this.sessionId) this.sessionId = e.sessionId;
      if (e.type === "assistant" && e.message?.usage) {
        const u = e.message.usage;
        this.contextTokens = (u.input_tokens ?? 0) + (u.cache_read_input_tokens ?? 0) + (u.cache_creation_input_tokens ?? 0) + (u.output_tokens ?? 0);
      }
    }
    for (const t of this.turns) t.done = true;
    for (const t of this.tools.values()) t.done = true;
    this.loadingHistory = false;
  }

  /** Fill an Agent card from its subagent transcript. */
  loadSubagent(tool: ToolRow, text: string) {
    this.forget(tool.children);
    tool.children.length = 0;
    // A transcript read back is history: a Workflow in it is not running now.
    this.loadingHistory = true;
    try {
      this.readSubagent(tool, text);
    } finally {
      this.loadingHistory = false;
    }
  }

  /** Drop rows that are about to be replaced (and their workflows) from the lookups. */
  private forget(rows: Row[]) {
    for (const r of rows) {
      if (r.kind !== "tool") continue;
      this.tools.delete(r.id);
      const n = this.wfTools.indexOf(r);
      if (n >= 0) this.wfTools.splice(n, 1);
      this.forget(r.children);
    }
  }

  private readSubagent(tool: ToolRow, text: string) {
    for (const l of text.split("\n")) {
      if (!l.trim()) continue;
      let e: Line;
      try {
        e = JSON.parse(l);
      } catch {
        continue;
      }
      if (e.type === "assistant") {
        const blocks = Array.isArray(e.message?.content) ? e.message!.content : [];
        for (const b of blocks as ContentBlock[]) {
          if (b.type === "tool_use") {
            const row = this.newTool(b, tool.children, false);
            row.done = true;
          } else this.block(b, tool.children, undefined, e);
        }
      } else if (e.type === "user") {
        const c = e.message?.content;
        if (Array.isArray(c)) for (const b of c as ContentBlock[]) if (b.type === "tool_result") this.attachResult(b, e.toolUseResult);
      }
    }
    tool.childrenLoaded = true;
  }
}

/** Follow the parentUuid chain back from the newest row, so rewound branches
 *  drop out (same as Claude Code's own resume). Falls back to file order when
 *  the chain is broken (e.g. the file was read from the middle). */
export function orderEntries(entries: Line[]): Line[] {
  const isMsg = (e: Line) => e.type === "user" || e.type === "assistant" || e.type === "system";
  const chain = entries.filter((e) => e.uuid && isMsg(e));
  if (!chain.length) return entries;
  // Every row with a uuid links the chain (attachments sit between messages).
  const byId = new Map<string, Line>();
  for (const e of entries) if (e.uuid) byId.set(e.uuid, e);
  const out: Line[] = [];
  const seen = new Set<string>();
  let cur: Line | undefined = chain[chain.length - 1];
  while (cur && !seen.has(cur.uuid!)) {
    seen.add(cur.uuid!);
    if (isMsg(cur)) out.push(cur);
    const p: string | undefined = cur.parentUuid ?? cur.logicalParentUuid;
    cur = p ? byId.get(p) : undefined;
  }
  out.reverse();
  // A chain far shorter than the file means it broke: keep file order.
  return out.length < chain.length * 0.5 ? chain : out;
}
