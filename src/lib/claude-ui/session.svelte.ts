// One chat-UI Claude session: drives the `claude` process (claude_session.rs)
// over stream-json and keeps its ChatModel up to date. Sessions are keyed by
// the terminal-list id of their row, so the terminal store stays the single
// list of sessions.

import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { untrack } from "svelte";
import { rowExtras, type RowExtras } from "./rowinfo";
import { ChatModel, type ToolRow } from "./model.svelte";
import { agentRunning, applyDisk, wfRunning, type WfAgent, type WfDisk, type WfStep } from "./workflow";
import {
  allowLine,
  controlLine,
  denyLine,
  requestId,
  unsupportedLine,
  userLine,
  type Json,
  type Line,
  type PermissionRequest,
} from "./protocol";
import { splitAttached, withFiles } from "./tools";
import { mayRest, ties } from "./idle";

/** How long to wait for Claude to take up a finished background agent (it starts in about 0.1 s). */
const WAKE_MS = 3000;

export type UiStatus = "idle" | "working" | "blocked" | "done";

/** A message written in the composer, not yet sent. */
export interface Draft {
  text: string;
  images: { mediaType: string; data: string; name: string }[];
  /** Full paths of attached files. */
  files: string[];
}

export interface SessionHooks {
  /** Status changed (drives the dot in the terminal list). */
  status: (s: UiStatus) => void;
  /** A title worth showing in the list (first prompt, or the history title). */
  title: (t: string) => void;
  /** What the row tells a phone besides its status: the first waiting request
   *  and the running workflow (rowinfo.ts). Called whenever either changes. */
  extras?: (x: RowExtras) => void;
}

export class ClaudeUiSession {
  readonly id: string;
  readonly cwd: string;
  readonly chat = new ChatModel();
  /** When Playdown opened this chat (ms since the epoch): a phone's "running
   *  for" (bridge `meta.t0`). A resumed chat counts from its opening here. */
  readonly openedAt = Date.now();
  /** Process is running. */
  running = $state(false);
  starting = $state(false);
  pending = $state<PermissionRequest[]>([]);
  error = $state<string | null>(null);
  /** History is being read. */
  loading = $state(false);
  /** Mode/model asked for before the process starts (become CLI flags). */
  wantMode = $state("default");
  wantModel = $state<string | null>(null);

  private resumeId: string | null;
  private unlisten: UnlistenFn[] = [];
  private hooks: SessionHooks;
  private titled = false;
  private disposed = false;
  /** Count of starts, and the last start whose process already exited. */
  private startSeq = 0;
  private exitedSeq = 0;
  private warmed = false;
  private pendingCtl = new Map<string, (r: Json) => void>();
  private pendingErr = new Map<string, (message: string) => void>();

  /** Text to put in the composer when the view opens (a forked message). */
  draft = $state("");
  /** Written while Claude worked: sent when the turn ends. `held`: it did not
   *  end well (stopped, failed), so the composer takes the message back. */
  queued = $state.raw<(Draft & { held?: boolean }) | null>(null);
  /** Attach files dropped on the chat (set by its view, called by App.svelte). */
  attach: ((paths: string[]) => void) | null = null;
  /** What Ctrl+C does (set by the chat's view, called by App.svelte's shortcuts). */
  ctrlC: (() => void) | null = null;
  /** A session forked from another: where it starts (nothing before `at` is kept out). */
  private fork: { id: string; at: string } | null;

  constructor(id: string, cwd: string, hooks: SessionHooks, resumeId?: string, fork?: { id: string; at: string }) {
    this.id = id;
    this.cwd = cwd;
    // Once closed, the row is gone or a terminal: nothing here is about it anymore.
    this.hooks = {
      status: (st) => void (this.disposed || hooks.status(st)),
      title: (t) => void (this.disposed || hooks.title(t)),
    };
    this.resumeId = resumeId ?? null;
    this.fork = fork ?? null;
    // Follows the waiting requests (reactive); stopped in dispose(). Workflow
    // progress is also pushed after every line from Claude (onLine), as it is
    // changed in place.
    this.extras = hooks.extras ?? null;
    if (this.extras) {
      this.stopExtras = $effect.root(() => {
        $effect(() => {
          const x = rowExtras(this.pending, this.chat.wfTools, this.cwd);
          untrack(() => this.tellExtras(x));
        });
      });
    }
  }

  private extras: ((x: RowExtras) => void) | null = null;
  private stopExtras: () => void = () => {};

  /** The row's extras to the list (it ignores what did not change). */
  private tellExtras(x?: RowExtras) {
    if (this.extras && !this.disposed) this.extras(x ?? rowExtras(this.pending, this.chat.wfTools, this.cwd));
  }

  get sessionId(): string | null {
    return this.chat.sessionId ?? this.resumeId;
  }

  get status(): UiStatus {
    if (this.pending.length) return "blocked";
    if (this.chat.busy || this.starting || this.chat.agentsRunning || this.waking) return "working";
    return "idle";
  }

  /** Busy sessions can't move to a terminal (it would cut off the turn). */
  get canHandOff(): boolean {
    return !!this.sessionId && !this.fork && this.status === "idle";
  }

  /** Claude takes up a finished background task by itself, a moment later. Until it does
   *  (or does not), the session is not done: no "finished" in between. */
  private waking = $state(false);
  private wakeTimer: ReturnType<typeof setTimeout> | undefined;

  private awaitWake(on: boolean) {
    clearTimeout(this.wakeTimer);
    this.waking = on && !this.disposed;
    if (!this.waking) return;
    this.wakeTimer = setTimeout(() => {
      this.waking = false;
      if (!this.flush()) this.emitStatus();
    }, WAKE_MS);
  }
  /** A background agent ended while the turn was still going. */
  private endedMidTurn = false;

  private emitStatus() {
    this.hooks.status(this.status);
  }

  /** Show a past session's transcript (the process starts on first send). `title` stands
   *  until Claude Code has one of its own; only a rename by hand stays for good. */
  async loadHistory(title?: string) {
    if (title) {
      this.titled = true;
      this.hooks.title(title);
    }
    const from = this.fork?.id ?? this.resumeId;
    if (!from) return;
    this.loading = true;
    try {
      const t = await invoke<{ text: string; truncated: boolean }>("claude_history_read", {
        cwd: this.cwd,
        id: from,
      });
      this.chat.loadTranscript(t.text, t.truncated);
      if (this.fork) {
        // A fork keeps the conversation only up to its start, and is a new session.
        this.chat.cutAfter(this.fork.at);
        this.chat.sessionId = null;
      } else this.chat.sessionId = this.resumeId;
    } catch (e) {
      this.error = String(e);
    } finally {
      this.loading = false;
    }
  }

  /** Start the process ahead of the first message (e.g. to list slash
   *  commands). Costs no tokens: nothing is sent to the model. */
  warm() {
    // Once per session: if claude cannot start, typing must not retry (and
    // spawn a login shell) on every keystroke. Sending still starts it.
    if (this.disposed || this.warmed) return;
    this.warmed = true;
    void this.start().catch(() => {});
  }

  private startP: Promise<void> | null = null;

  /** Start the process once; concurrent callers wait for the same start. */
  private start(): Promise<void> {
    if (this.disposed) return Promise.reject(new Error("This session was closed."));
    if (this.running) return Promise.resolve();
    this.startP ??= this.doStart().finally(() => (this.startP = null));
    return this.startP;
  }

  private async doStart() {
    const seq = ++this.startSeq;
    this.starting = true;
    this.error = null;
    this.emitStatus();
    try {
      await this.resting; // the one before it must be gone: they share the session file
      this.unlisten.push(
        await listen<string>(`claude://${this.id}`, (e) => this.onLine(e.payload)),
        await listen<{ code: number | null; stderr: string }>(`claude-exit://${this.id}`, (e) => this.onExit(e.payload)),
      );
      // What a terminal's shell sets up (PATH, tokens): an app opened from the Dock
      // does not have it. Without it claude_open still tries.
      await invoke("claude_prepare").catch(() => {});
      if (this.disposed) return;
      await invoke("claude_open", {
        id: this.id,
        cwd: this.cwd,
        resume: this.fork?.id ?? this.sessionId,
        forkAt: this.fork?.at ?? null,
        model: this.wantModel,
        effort: this.chat.effort,
        permissionMode: this.wantMode !== "default" ? this.wantMode : null,
      });
      if (this.disposed) {
        // The row was closed while the process was starting: end it now.
        await invoke("claude_close", { id: this.id }).catch(() => {});
        return;
      }
      // The exit event can overtake this reply (claude died at once): do not
      // mark a dead process as running.
      if (this.exitedSeq === seq) throw new Error("Claude Code stopped before it was ready.");
      this.fork = null; // the new session exists now; a restart resumes it by its own id
      this.running = true;
      this.used();
      this.restTimer ??= setInterval(() => void this.restIfUnused(), 60_000);
      const init = requestId();
      this.pendingCtl.set(init, (r) => {
        if (Array.isArray(r.commands)) this.chat.commands = r.commands;
        if (Array.isArray(r.models)) this.chat.models = r.models;
      });
      await this.write(controlLine(init, { subtype: "initialize" }));
    } catch (e) {
      this.running = false;
      this.error = String(e);
      this.holdQueued();
      this.dropListeners();
      throw e;
    } finally {
      this.starting = false;
      // Written while Claude was starting up: nothing else sends it, as Claude
      // says nothing more until it gets a message.
      if (!this.flush()) this.emitStatus();
    }
  }

  // ---- an unused process -----------------------------------------------------

  private usedAt = Date.now();
  private used() {
    this.usedAt = Date.now();
  }
  private restTimer: ReturnType<typeof setInterval> | null = null;
  /** Ending the process of an unused chat, until it is gone. */
  private resting: Promise<void> | null = null;
  /** This process holds something a new one would not have (idle.ts). */
  private tied = false;
  /** A turn has ended: Claude Code has the conversation on disk. */
  private talked = false;

  /** End the process of a chat nobody used for a while (idle.ts). Nothing changes
   *  on screen, and the next message starts it again where it was. */
  private async restIfUnused() {
    const may = mayRest({
      unused: Date.now() - this.usedAt,
      running: this.running,
      idle: this.status === "idle",
      background: this.chat.running.length + this.chat.wfTools.filter((t) => wfRunning(t.wf)).length,
      queued: !!this.queued,
      resumable: !!this.sessionId && !this.fork && this.talked,
      tied: this.tied,
      ultracode: this.chat.ultracode,
    });
    if (!may) return;
    this.stopRestTimer();
    this.wantMode = this.chat.permissionMode; // plan mode, for one, is also left by Claude
    this.running = false;
    this.warmed = false;
    this.pendingCtl.clear();
    this.pendingErr.clear();
    this.dropListeners(); // its exit is no news
    this.resting = invoke<void>("claude_close", { id: this.id }).catch(() => {});
    await this.resting;
    this.resting = null;
  }
  private stopRestTimer() {
    if (this.restTimer) clearInterval(this.restTimer);
    this.restTimer = null;
  }

  private async write(line: string) {
    this.used();
    await invoke("claude_send", { id: this.id, line });
  }

  /** `cid`: a phone's id for the message (remote.ts), kept on the turn. */
  async send(text: string, images: { mediaType: string; data: string }[] = [], cid?: string) {
    const t = text.trim();
    if (!t && !images.length) return;
    if (!this.titled && !t.startsWith("/")) {
      this.titled = true;
      // Only files: their names, not the paths Claude gets.
      const { body, files } = splitAttached(t);
      this.hooks.title((body.trim() ? t.split("\n")[0] : files.map((f) => f.name).join(", ")).slice(0, 60));
    }
    this.trackCommand(t);
    this.chat.addUser(t, images, cid);
    this.emitStatus();
    try {
      await this.start();
      if (this.disposed) return; // closed while it was starting
      await this.write(userLine(t, images));
    } catch (e) {
      this.chat.ended(`Could not send: ${e}`);
      this.emitStatus();
    }
  }

  /** Send the queued message, if nothing is running anymore. */
  private flush(): boolean {
    const q = this.queued;
    if (!q || q.held || this.disposed || this.chat.busy || this.starting || this.waking) return false;
    this.queued = null;
    void this.send(withFiles(q.text, q.files), q.images.map(({ mediaType, data }) => ({ mediaType, data })));
    return true;
  }

  private holdQueued() {
    if (this.queued) this.queued = { ...this.queued, held: true };
  }

  /** Keep the model pill in step with /model and /effort, however they were sent. */
  private trackCommand(t: string) {
    if (/^\/(add-dir|mcp)\b/.test(t)) this.tied = true; // holds for this process only
    let m: RegExpExecArray | null;
    if ((m = /^\/model\s+(\S+)/.exec(t))) this.wantModel = m[1] === "default" ? null : m[1];
    else if ((m = /^\/effort\s+ultracode(?:\s+(on|off))?\s*$/.exec(t))) this.chat.ultracode = m[1] !== "off";
    else if ((m = /^\/effort\s+(low|medium|high|xhigh|max|auto)\s*$/.exec(t))) this.chat.effort = m[1] === "auto" ? null : m[1];
  }

  async interrupt() {
    if (!this.running) return;
    this.chat.stopRequested = true;
    this.holdQueued();
    // Pending prompts are moot once the turn stops.
    for (const p of this.pending) void this.write(denyLine(p, "Interrupted by the user.", true)).catch(() => {});
    this.pending = [];
    await this.write(controlLine(requestId(), { subtype: "interrupt" })).catch(() => {});
    this.emitStatus();
  }

  async setMode(mode: string) {
    const prev = this.chat.permissionMode;
    this.wantMode = mode;
    this.chat.permissionMode = mode;
    if (!this.running) return;
    const id = requestId();
    // The CLI can refuse (e.g. bypass disabled by policy): put the old mode back.
    this.pendingErr.set(id, (why) => {
      this.wantMode = prev;
      this.chat.permissionMode = prev;
      this.error = `Could not switch mode: ${why}`;
    });
    await this.write(controlLine(id, { subtype: "set_permission_mode", mode })).catch(() => {});
  }

  /** Switch model. Idle: `/model x`, so the chat shows "Switched to X" like
   *  Claude Code. Mid-turn a slash command would queue, so use the control call. */
  async setModel(model: string | null) {
    this.wantModel = model;
    if (!this.running) return; // becomes --model when the process starts
    if (this.chat.busy) {
      await this.write(controlLine(requestId(), { subtype: "set_model", model: model ?? "default" })).catch(() => {});
    } else {
      await this.send(`/model ${model ?? "default"}`);
    }
  }

  /** Effort level (null = auto). Zero cost: the CLI answers `/effort` itself. */
  async setEffort(level: string | null) {
    if (this.chat.busy) return;
    await this.send(`/effort ${level ?? "auto"}`);
  }

  async setUltracode(on: boolean) {
    if (this.chat.busy) return;
    await this.send(`/effort ultracode ${on ? "on" : "off"}`);
  }

  // ---- permissions ---------------------------------------------------------

  private take(req: PermissionRequest) {
    this.pending = this.pending.filter((p) => p.requestId !== req.requestId);
    this.emitStatus();
  }

  async allow(req: PermissionRequest, opts: { always?: boolean; updatedInput?: Json; setMode?: string } = {}) {
    this.take(req);
    const perms: Json[] = [];
    if (opts.always && req.suggestions?.length) {
      perms.push(...req.suggestions);
      if (req.suggestions.some((s: Json) => s?.destination === "session")) this.tied = true;
    }
    if (opts.setMode) {
      perms.push({ type: "setMode", mode: opts.setMode, destination: "session" });
      this.chat.permissionMode = opts.setMode;
      this.wantMode = opts.setMode;
    }
    await this.write(allowLine(req, opts.updatedInput, perms)).catch((e) => (this.error = String(e)));
  }

  async deny(req: PermissionRequest, message: string) {
    this.take(req);
    await this.write(denyLine(req, message)).catch((e) => (this.error = String(e)));
  }

  // ---- incoming ------------------------------------------------------------

  private onLine(raw: string) {
    let line: Line;
    try {
      line = JSON.parse(raw);
    } catch {
      return; // e.g. a login shell's greeting
    }
    if (line.type === "control_request") return this.onControl(line);
    if (line.type === "control_response") {
      const r = line.response ?? {};
      const cb = this.pendingCtl.get(r.request_id);
      const eb = this.pendingErr.get(r.request_id);
      this.pendingCtl.delete(r.request_id);
      this.pendingErr.delete(r.request_id);
      if (r.subtype === "success") cb?.(r.response ?? {});
      else eb?.(String(r.error ?? "The request was refused."));
      return;
    }
    this.used();
    if (ties(line)) this.tied = true;
    if (line.type === "result") this.talked = true;
    const before = this.status;
    const agents = this.chat.running.filter((r) => r.kind !== "command" && !r.waits).length;
    this.chat.ingest(line);
    const ended = this.chat.running.filter((r) => r.kind !== "command" && !r.waits).length < agents;
    if (line.type === "system" && typeof line.subtype === "string" && line.subtype.startsWith("task_") && !line.owned_by_subagent) this.watchWorkflows();
    if (this.chat.busy) {
      if (this.waking) this.awaitWake(false);
      if (ended) this.endedMidTurn = true;
    } else if (ended || (line.type === "result" && this.endedMidTurn)) {
      this.endedMidTurn = false;
      this.awaitWake(!this.chat.stopRequested); // stopped by you: nothing follows
    }
    if (line.type === "result") {
      // A stop held what was waiting then; what was written since goes now.
      const stopped = this.chat.stopRequested && line.subtype === "error_during_execution";
      if (!stopped && (line.is_error || (line.subtype && line.subtype !== "success"))) this.holdQueued();
      // With a message waiting there is no "finished" in between.
      if (!this.flush()) this.hooks.status(this.status === "idle" ? "done" : this.status);
      void this.refreshTitle();
    } else if (!this.flush() && this.status !== before) this.emitStatus();
    if (this.chat.wfTools.length) untrack(() => this.tellExtras());
  }

  private titling = false;
  /** The last summary title shown in the list. */
  private summary = "";

  /** Show the title Claude Code gives the session, in place of the first prompt.
   *  The CLI writes it to the transcript a moment after a turn ends, so ask a few
   *  times until it is there; a later turn may bring a newer one. */
  private async refreshTitle() {
    const id = this.sessionId;
    if (this.titling || !id) return;
    this.titling = true;
    try {
      for (const wait of this.summary ? [3000] : [1500, 4000, 9000, 15000]) {
        await new Promise((r) => setTimeout(r, wait));
        if (this.disposed) return;
        const t = await invoke<string | null>("claude_session_title", { cwd: this.cwd, id }).catch(() => null);
        if (t) {
          if (t !== this.summary) {
            this.summary = t;
            this.hooks.title(t);
          }
          return;
        }
      }
    } finally {
      this.titling = false;
    }
  }

  private onControl(line: Line) {
    const req = line.request ?? {};
    const id: string = line.request_id;
    if (req.subtype === "can_use_tool") {
      this.pending = [
        ...this.pending,
        {
          requestId: id,
          toolName: req.tool_name ?? "Tool",
          displayName: req.display_name,
          input: req.input ?? {},
          description: req.description,
          toolUseId: req.tool_use_id,
          suggestions: Array.isArray(req.permission_suggestions) ? req.permission_suggestions : [],
          blockedPath: req.blocked_path,
        },
      ];
      this.emitStatus();
      return;
    }
    void this.write(unsupportedLine(id, String(req.subtype))).catch(() => {});
  }

  private onExit(p: { code: number | null; stderr: string }) {
    this.stopRestTimer();
    this.tied = false;
    this.running = false;
    this.exitedSeq = this.startSeq;
    this.pending = [];
    this.awaitWake(false);
    this.holdQueued();
    this.dropListeners();
    if (this.disposed) return;
    const bad = p.code !== 0 && p.code !== null;
    // The shell's own words, in zsh and in bash or sh.
    if (p.code === 127 && /not found: claude|claude: (command )?not found/.test(p.stderr)) {
      this.chat.ended("Claude Code was not found. Check that `claude` starts in a terminal, then send your message again (↑ brings it back).");
      this.emitStatus();
      return;
    }
    const tail = p.stderr.trim().split("\n").filter((l) => !l.includes("connectors are disabled")).slice(-6).join("\n");
    this.chat.ended(bad || (this.chat.busy && tail) ? `Claude Code stopped${p.code != null ? ` (exit ${p.code})` : ""}.${tail ? `\n${tail}` : ""}` : undefined);
    this.emitStatus();
  }

  // ---- subagents (history) -------------------------------------------------

  async loadSubagent(tool: ToolRow) {
    if (tool.childrenLoaded || tool.children.length || !this.sessionId) return;
    try {
      const list = await invoke<{ agentId: string; toolUseId?: string }[]>("claude_subagents", {
        cwd: this.cwd,
        id: this.sessionId,
      });
      const hit = list.find((a) => a.toolUseId === tool.id);
      if (!hit) {
        tool.childrenLoaded = true;
        return;
      }
      const t = await invoke<{ text: string }>("claude_subagent_read", {
        cwd: this.cwd,
        id: this.sessionId,
        agentId: hit.agentId,
      });
      this.chat.loadSubagent(tool, t.text);
    } catch {
      tool.childrenLoaded = true;
    }
  }

  // ---- workflows -----------------------------------------------------------
  // What a running workflow's agents are doing is read from their transcripts
  // every few seconds (the stream only says when an agent starts or ends).

  private wfTimer: ReturnType<typeof setInterval> | null = null;
  private wfBusy = false;
  private wfTurn = 0;

  private watchWorkflows() {
    if (this.wfTimer || this.disposed) return;
    this.wfTimer = setInterval(() => void this.pollWorkflows(), 3000);
  }

  private stopWatching() {
    if (this.wfTimer) clearInterval(this.wfTimer);
    this.wfTimer = null;
  }

  private async pollWorkflows() {
    if (this.wfBusy) return;
    const live = this.chat.wfTools.filter((t) => wfRunning(t.wf));
    if (!live.length) {
      this.stopWatching();
      return;
    }
    this.wfBusy = true;
    this.wfTurn++;
    try {
      for (const t of live) {
        const all = t.wf!.agents.filter((a) => a.agentId && agentRunning(a)).map((a) => a.agentId!);
        // One read covers at most 16 agents: a wider fan-out is read in turns.
        const ids = all.length > 16 ? [...all, ...all].slice((this.wfTurn * 16) % all.length, ((this.wfTurn * 16) % all.length) + 16) : all;
        if (ids.length) await this.readWorkflow(t, ids, false);
      }
    } finally {
      this.wfBusy = false;
    }
  }

  private async readWorkflow(t: ToolRow, agents: string[], rebuild: boolean) {
    const wf = t.wf;
    if (!wf?.runId || !this.sessionId) return;
    try {
      const d = await invoke<WfDisk>("claude_workflow_read", { cwd: this.cwd, id: this.sessionId, runId: wf.runId, agents, last: 3 });
      applyDisk(wf, d, rebuild);
    } catch {
      wf.loaded = true; // files gone: show what the events said
    }
  }

  /** A run seen in a resumed chat: its agents and how it ended, from its files. */
  async loadWorkflow(t: ToolRow) {
    const wf = t.wf;
    if (!wf || wf.loaded) return;
    wf.loaded = true;
    // A run seen live keeps what its events said (the end summary can be missing a
    // moment after it ends); only a run read back from history is rebuilt from its files.
    await this.readWorkflow(t, [], !wf.live && !wfRunning(wf));
  }

  /** The newest steps of one agent (opened row), or every step ("Show all"). */
  async loadAgentSteps(t: ToolRow, a: WfAgent, all: boolean): Promise<{ count: number; steps: WfStep[] } | null> {
    const wf = t.wf;
    if (!wf?.runId || !a.agentId || !this.sessionId) return null;
    try {
      if (!all) {
        await this.readWorkflow(t, [a.agentId], false);
        return null;
      }
      const r = await invoke<{ count: number; steps: WfStep[]; truncated: boolean }>("claude_workflow_steps", {
        cwd: this.cwd,
        id: this.sessionId,
        runId: wf.runId,
        agentId: a.agentId,
      });
      a.allSteps = r.steps;
      a.allTruncated = r.truncated;
      a.allError = false;
      return r;
    } catch {
      if (all) a.allError = true;
      return null;
    }
  }

  // ---- lifecycle -----------------------------------------------------------

  private dropListeners() {
    for (const u of this.unlisten) u();
    this.unlisten = [];
  }

  /** Stop the process (tab closed, or handed off to a terminal). */
  async dispose() {
    this.disposed = true;
    this.stopExtras();
    this.awaitWake(false);
    this.stopWatching();
    this.stopRestTimer();
    // A start in flight may already have a process that `running` does not
    // show yet: let it finish (it ends the process itself once it sees
    // `disposed`), then close. Resolves when the process is gone.
    await this.startP?.catch(() => {});
    await this.resting;
    this.dropListeners();
    if (this.running) await invoke("claude_close", { id: this.id }).catch(() => {});
    this.running = false;
  }
}
