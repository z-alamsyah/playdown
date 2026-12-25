/** Agent-at-a-glance status, derived from primary PTY signals:
 *  output flow = working, BEL = blocked (agents ring the bell when they need
 *  input), silence after work in a background tab = done. */
export type TermStatus = "idle" | "working" | "blocked" | "done";

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { settings } from "./settings.svelte";
import { workspace } from "./workspace.svelte";
import { notifyNative } from "../tauri/notify";
import { isAgentCommand } from "./agentcmd";

export interface TermSession {
  id: string;
  /** display label, e.g. "zsh" */
  label: string;
  /** Title set by the running program (OSC), e.g. Claude Code's task title. */
  title?: string;
  /** User-given name (double-click the tab) — wins over title/label. */
  custom?: string;
  /** Command auto-run once the PTY opens ("New agent terminal"). */
  initialCommand?: string;
  status: TermStatus;
  lastOutput: number;
  lastInput: number;
  /** Output bytes since the last 1s tick (rate-based status detection). */
  burstBytes: number;
  /** Consecutive near-silent ticks while "working" (demotion hysteresis). */
  quietTicks: number;
  /** The agent said it's waiting on subagents ("Waiting for … to finish") —
   *  hold "working" through the silence until real output resumes. */
  waitHold: boolean;
  /** Runs on this server (ssh host) instead of this computer. */
  server?: string;
  /** Folder it starts in: a server folder, or (local) one that is not the
   *  open folder, such as a worktree. Filled in when a local shell opens. */
  cwd?: string;
  /** Already running on the server: attach instead of starting a shell. */
  adopt?: boolean;
  /** When the running shell command started (shell integration). */
  cmdStart?: number;
  /** Exit code of the last command, cleared when the next one starts. */
  lastExit?: number;
  /** Shown as the Claude chat UI instead of a terminal (src/lib/claude-ui).
   *  Its status comes from the Claude process, not from PTY output. */
  kind?: "claude-ui";
  /** Chat rows, for phones (bridge `sessions`): the first waiting request and
   *  the running workflow (claude-ui/rowinfo.ts). */
  pv?: Record<string, unknown>;
  wf?: Record<string, unknown>;
}

function uid(): string {
  return crypto.randomUUID();
}

/** Multi-session terminal manager (VSCode-style). PTYs live in Rust;
 *  each session's <TerminalView> owns its xterm + lifecycle. */
class TerminalStore {
  sessions = $state<TermSession[]>([]);
  activeId = $state<string | null>(null);
  shellName = $state("shell");
  /** Bumped to ask the active <TerminalView> to grab keyboard focus. */
  focusSeq = $state(0);

  requestFocus() {
    this.focusSeq++;
  }

  /** Ask the active <TerminalView> to paste text (bracketed paste via xterm,
   *  so multi-line prompts don't auto-execute in the shell). */
  pasteReq = $state<{ seq: number; text: string } | null>(null);
  /** Terminals a remote device (playdown-remote) has sized to its screen:
   *  the window covers them until taken back. */
  remoteHeld = $state<Record<string, boolean>>({});

  requestPaste(text: string) {
    this.pasteReq = { seq: (this.pasteReq?.seq ?? 0) + 1, text };
  }

  /** Called by the session that handled the paste, so no other session
   *  replays the request later (e.g. when it becomes active). */
  consumePaste() {
    this.pasteReq = null;
  }

  get active(): TermSession | null {
    return this.sessions.find((s) => s.id === this.activeId) ?? null;
  }

  // ---- shared glyph atlas ------------------------------------------------
  /** xterm's WebGL renderers share ONE glyph atlas between terminals with the
   *  same font and colours. Clearing it for one view leaves every other view
   *  drawing glyphs that are gone (garbled text in the other split pane), so
   *  a clear is done for every visible view at once. */
  private painters = new Set<() => void>();

  onRepaint(fn: () => void): () => void {
    this.painters.add(fn);
    return () => this.painters.delete(fn);
  }

  repaintAll() {
    for (const fn of this.painters) fn();
  }

  // ---- split view --------------------------------------------------------
  /** Two sessions shown side by side, or null for a single pane. When split,
   *  `activeId` is whichever of the two has keyboard focus. */
  splitIds = $state<string[] | null>(null);
  /** Share of the panel the first pane takes (0.2 - 0.8). */
  splitRatio = $state(0.5);

  /** Is this session on screen right now (either pane when split)? */
  isVisible(id: string): boolean {
    return this.splitIds ? this.splitIds.includes(id) : id === this.activeId;
  }

  /** Move keyboard focus to the other half of a split. False if not split. */
  focusOtherPane(): boolean {
    if (!this.splitIds) return false;
    const other = this.splitIds.find((x) => x !== this.activeId) ?? this.splitIds[0];
    this.activeId = other;
    this.requestFocus();
    return true;
  }

  /** Focus one half of a split: 0 = left/top, 1 = right/bottom. */
  focusPane(index: 0 | 1): boolean {
    if (!this.splitIds) return false;
    this.activeId = this.splitIds[index];
    this.requestFocus();
    return true;
  }

  /** Toggle the split. Splitting shows the focused session next to another
   *  tab (the one after it; a terminal or a chat-UI session), or a fresh
   *  shell when it is the only tab; the new pane takes focus. Unsplitting
   *  keeps the focused session. */
  toggleSplit() {
    if (this.splitIds) {
      this.splitIds = null;
      return;
    }
    const cur = this.activeId ?? this.sessions[0]?.id;
    if (!cur) return;
    const i = this.sessions.findIndex((s) => s.id === cur);
    const other = this.sessions.length > 1 ? this.sessions[(i + 1) % this.sessions.length].id : this.create();
    this.splitIds = [cur, other];
    this.activeId = other;
  }

  /** Where new terminals open while this window is connected to a server
   *  (set by the servers store); null = this computer. */
  defaultServer = $state<{ host: string; cwd: string; shell: string } | null>(null);
  /** New terminal: on the connected server, unless `local`. `opts.cwd` starts
   *  a local shell in that folder (a worktree) instead of the open one;
   *  `opts.custom` names the tab. */
  create(initialCommand?: string, local = false, opts?: { cwd?: string; custom?: string }): string {
    const id = uid();
    const srv = local ? null : this.defaultServer;
    this.sessions.push({
      id,
      label: srv ? srv.shell : this.shellName,
      initialCommand,
      custom: opts?.custom,
      status: "idle",
      lastOutput: 0,
      lastInput: 0,
      burstBytes: 0,
      quietTicks: 0,
      waitHold: false,
      server: srv?.host,
      cwd: srv ? srv.cwd : opts?.cwd,
    });
    this.setActive(id);
    this.ensureTicker();
    this.syncBridge();
    return id;
  }

  /** A Claude chat-UI session row (claude-ui/store.svelte.ts starts its
   *  process). Always on this computer. */
  createClaudeUi(): string {
    const id = uid();
    this.sessions.push({
      id,
      label: "Claude",
      kind: "claude-ui",
      status: "idle",
      lastOutput: 0,
      lastInput: 0,
      burstBytes: 0,
      quietTicks: 0,
      waitHold: false,
    });
    this.setActive(id);
    this.requestFocus();
    this.syncBridge(); // a phone sees the new chat
    return id;
  }

  isClaudeUi(id: string): boolean {
    return this.sessions.some((s) => s.id === id && s.kind === "claude-ui");
  }

  /** Status reported by a chat-UI session. "idle" after work in a tab you
   *  are not looking at shows as "done", like a terminal agent. */
  setClaudeStatus(id: string, status: TermStatus) {
    const s = this.sessions.find((x) => x.id === id);
    if (!s) return;
    const was = s.status;
    let next = status;
    if (status === "done" || (status === "idle" && was === "working")) {
      next = this.isVisible(id) && document.hasFocus() ? "idle" : "done";
    }
    if (status === "idle" && was === "done") next = "done";
    s.status = next;
    if (next !== was) this.syncBridge(); // the phone's list and badges follow
    const away = !document.hasFocus() || !this.isVisible(id);
    if (settings.agentNotifications && away && was !== next) {
      if (next === "blocked") void notifyNative("Agent needs input", this.displayName(s));
      else if (next === "done" && was === "working") void notifyNative("Agent finished", this.displayName(s));
    }
  }

  /** Turn a chat-UI row into a terminal running `command` (the same Claude
   *  conversation resumed), keeping its place and name in the list. Without a
   *  command it is a plain shell, which the chat's title no longer describes. */
  convertToTerminal(id: string, command: string | undefined, cwd?: string) {
    const s = this.sessions.find((x) => x.id === id);
    if (!s || !s.kind) return;
    s.kind = undefined;
    s.pv = undefined;
    s.wf = undefined;
    // `claude --resume` finds a conversation by folder: start where it ran.
    if (cwd) s.cwd = cwd;
    s.label = this.shellName;
    s.initialCommand = command;
    if (!command) s.title = undefined;
    s.status = "idle";
    this.setActive(id);
    this.requestFocus();
    this.ensureTicker();
    this.syncBridge();
  }

  /** Turn a terminal row into a chat-UI row (the same Claude conversation,
   *  resumed by claude-ui/store.svelte.ts), keeping its place and name. */
  convertToClaudeUi(id: string) {
    const s = this.sessions.find((x) => x.id === id);
    if (!s || s.kind || s.server) return;
    delete this.remoteHeld[id];
    s.kind = "claude-ui";
    s.label = "Claude";
    s.initialCommand = undefined;
    s.cwd = undefined;
    s.cmdStart = undefined;
    s.lastExit = undefined;
    s.waitHold = false;
    s.burstBytes = 0;
    s.quietTicks = 0;
    s.status = "idle";
    this.setActive(id);
    this.requestFocus();
    this.syncBridge();
  }

  /** Show a session that already runs on the server (left by a crash, or
   *  started from another computer). Doesn't take focus. */
  adopt(id: string, host: string, shell: string) {
    if (this.sessions.some((s) => s.id === id)) return;
    this.sessions.push({
      id,
      label: shell,
      status: "idle",
      lastOutput: 0,
      lastInput: 0,
      burstBytes: 0,
      quietTicks: 0,
      waitHold: false,
      server: host,
      adopt: true,
    });
    if (!this.activeId) this.activeId = id;
    this.ensureTicker();
    this.syncBridge();
  }

  /** Display name: user-given > program title > shell label. */
  displayName(s: TermSession): string {
    return s.custom || s.title || s.label;
  }

  rename(id: string, name: string) {
    const s = this.sessions.find((x) => x.id === id);
    if (s) s.custom = name.trim() || undefined;
    this.syncBridge();
  }

  /** Single funnel for status changes — keeps the remote bridge in sync. */
  private setStatus(s: TermSession, status: TermStatus) {
    if (s.status === status) return;
    s.status = status;
    this.syncBridge();
  }

  /** A chat row's extras changed (claude-ui/store.svelte.ts): phones hear of it. */
  setExtras(id: string, x: { pv: Record<string, unknown> | null; wf: Record<string, unknown> | null }) {
    const s = this.sessions.find((r) => r.id === id);
    if (!s || !s.kind) return;
    const pv = x.pv ?? undefined;
    const wf = x.wf ?? undefined;
    if (JSON.stringify(s.pv) === JSON.stringify(pv) && JSON.stringify(s.wf) === JSON.stringify(wf)) return;
    s.pv = pv;
    s.wf = wf;
    this.syncBridge();
  }

  /** When each row entered the status phones were last told (ms), for `since`. */
  private statusAt = new Map<string, { status: TermStatus; at: number }>();

  private sinceOf(s: TermSession, now: number): number {
    const was = this.statusAt.get(s.id);
    if (was?.status === s.status) return was.at;
    this.statusAt.set(s.id, { status: s.status, at: now });
    return now;
  }

  /** Push the session list (names + statuses) to the Rust bridge, debounced.
   *  No-op when the bridge is off (the command just updates a snapshot). */
  private syncTimer: ReturnType<typeof setTimeout> | undefined;
  syncBridge() {
    clearTimeout(this.syncTimer);
    this.syncTimer = setTimeout(() => {
      const now = Date.now();
      for (const id of [...this.statusAt.keys()]) if (!this.sessions.some((s) => s.id === id)) this.statusAt.delete(id);
      void invoke("bridge_sync", {
        // This window's folder: the remote lists one project per window.
        root: workspace.root,
        // Chat-UI sessions carry `kind`: the bridge shows them only to
        // companions that asked for them (capability "claude-ui").
        sessions: this.sessions.map((s) => ({
          id: s.id,
          label: s.label,
          title: s.title ?? null,
          custom: s.custom ?? null,
          status: s.status,
          kind: s.kind ?? null,
          // For phones: what a chat waits for, its workflow, since when the
          // status holds, and whether a terminal runs the agent.
          pv: s.kind && s.pv ? $state.snapshot(s.pv) : null,
          wf: s.kind && s.wf ? $state.snapshot(s.wf) : null,
          since: this.sinceOf(s, now),
          agent: !s.kind && isAgentCommand(s.initialCommand, settings.agentCommand) ? true : null,
        })),
      }).catch(() => {});
    }, 50);
  }

  /** Bring a session forward. When split: a session already on screen just
   *  takes focus; any other tab replaces the focused pane. */
  setActive(id: string) {
    if (this.splitIds && !this.splitIds.includes(id)) {
      const next = [...this.splitIds];
      const at = next.indexOf(this.activeId ?? "");
      next[at < 0 ? 0 : at] = id;
      this.splitIds = next;
    }
    this.activeId = id;
    // Deliberately does NOT clear statuses: "done" stays green and "blocked"
    // stays red until you actually respond — glancing isn't resolving.
  }

  // ---- agent-at-a-glance status ---------------------------------------------
  // "Working" means the AGENT is processing, not merely that bytes arrived:
  // idle TUIs still repaint their statusline now and then, and title text is
  // no signal either (Claude Code keeps its "✻" in the title even at rest).
  // Status is derived purely from the OUTPUT RATE, with hysteresis in the
  // ticker: a real burst promotes, moderate flow (thinking updates) sustains,
  // sustained near-silence demotes.
  noteOutput(id: string, bytes: number) {
    const s = this.sessions.find((x) => x.id === id);
    if (!s) return;
    const now = Date.now();
    // Output right after a keystroke is just the echo — typing at the shell
    // prompt must not count toward the work burst.
    if (now - s.lastInput < 400) return;
    s.lastOutput = now;
    s.burstBytes += bytes;
  }

  noteBell(id: string) {
    const s = this.sessions.find((x) => x.id === id);
    // During a wait-hold the bell is Claude's "turn ended" notification, not
    // a request for input — the work continues in subagents.
    if (!s || s.waitHold) return;
    const was = s.status;
    this.setStatus(s, "blocked");
    // Surface it when the user isn't looking at this session.
    if (
      was !== "blocked" &&
      settings.agentNotifications &&
      (!document.hasFocus() || !this.isVisible(s.id))
    ) {
      void notifyNative("Agent needs input", this.displayName(s));
    }
  }

  /** The agent announced it's waiting on subagents/workflows. */
  noteWaiting(id: string) {
    const s = this.sessions.find((x) => x.id === id);
    if (!s) return;
    s.waitHold = true;
    this.setStatus(s, "working");
    s.quietTicks = 0;
  }

  /** Real keyboard input (mouse/focus reports are filtered by the caller). */
  noteInput(id: string) {
    const s = this.sessions.find((x) => x.id === id);
    if (!s) return;
    s.lastInput = Date.now();
    s.waitHold = false;
    if (s.status === "blocked" || s.status === "done") this.setStatus(s, "idle");
  }

  // ---- shell integration (OSC 133) ------------------------------------------
  // The shell tells us when a command starts and ends, and how it ended. That
  // is exact, but it only speaks for the shell's own commands: while an agent's
  // TUI is running there is no new signal, so its working/blocked/done status
  // keeps coming from the output-rate heuristics above.
  noteCommandStart(id: string) {
    const s = this.sessions.find((x) => x.id === id);
    if (!s) return;
    s.cmdStart = Date.now();
    s.lastExit = undefined;
  }

  noteCommandEnd(id: string, code: number) {
    const s = this.sessions.find((x) => x.id === id);
    if (!s) return;
    const dur = s.cmdStart ? Date.now() - s.cmdStart : 0;
    const was = s.status;
    s.cmdStart = undefined;
    s.lastExit = code;
    // The command is over: drop what the heuristics were holding on to.
    s.waitHold = false;
    s.quietTicks = 0;
    s.burstBytes = 0;
    if (was === "working" || was === "blocked") {
      this.setStatus(s, this.isVisible(id) ? "idle" : "done");
    }
    // Tell the user about long commands only when they are not looking, and
    // never about their own Ctrl+C (130).
    if (settings.agentNotifications && dur >= 10_000 && (!document.hasFocus() || !this.isVisible(id))) {
      if (code !== 0 && code !== 130) {
        void notifyNative(`Command failed (exit ${code})`, this.displayName(s));
      } else if (code === 0 && was === "working") {
        void notifyNative("Command finished", this.displayName(s));
      }
    }
  }

  setTitle(id: string, title: string) {
    const s = this.sessions.find((x) => x.id === id);
    if (s) s.title = title.trim() || undefined;
    this.syncBridge();
  }

  /** 1s tick, rate hysteresis per session:
   *  - promote: >2KB in a tick = real streaming / command output
   *    (idle statusline repaints are a few hundred bytes at most)
   *  - sustain: ≥128B keeps "working" alive (thinking-phase updates)
   *  - demote:  4 consecutive near-silent ticks → done (or idle if active)
   *  Stopped when the last session closes. */
  private ticker: ReturnType<typeof setInterval> | undefined;
  private ensureTicker() {
    if (this.ticker) return;
    this.ticker = setInterval(() => {
      for (const s of this.sessions) {
        if (s.kind) continue; // chat-UI status comes from its process
        if (s.waitHold) {
          // Waiting on subagents: pin "working" through the silence. Real
          // output resuming (results streaming back) ends the hold.
          if (s.burstBytes >= 512) s.waitHold = false;
          else {
            this.setStatus(s, "working");
            s.quietTicks = 0;
            s.burstBytes = 0;
            continue;
          }
        }
        if (s.status !== "blocked" && s.burstBytes > 2000) {
          this.setStatus(s, "working");
          s.quietTicks = 0;
        } else if (s.status === "working") {
          if (s.burstBytes < 128) {
            if (++s.quietTicks >= 4) {
              // On screen (either split pane) it's simply idle; a background
              // tab that went quiet after working is "done".
              const next = this.isVisible(s.id) ? "idle" : "done";
              this.setStatus(s, next);
              s.quietTicks = 0;
              if (next === "done" && settings.agentNotifications && !document.hasFocus()) {
                void notifyNative("Agent finished", this.displayName(s));
              }
            }
          } else {
            s.quietTicks = 0;
          }
        }
        s.burstBytes = 0;
      }
    }, 1000);
  }

  /** Cycle the active session forward (1) or backward (-1). */
  cycle(dir: 1 | -1) {
    if (this.sessions.length < 2) return;
    const i = this.sessions.findIndex((s) => s.id === this.activeId);
    const cur = i < 0 ? 0 : i;
    const next = (cur + dir + this.sessions.length) % this.sessions.length;
    this.setActive(this.sessions[next].id);
  }

  /** Remove a session; <TerminalView> unmount kills its PTY. */
  close(id: string) {
    const i = this.sessions.findIndex((s) => s.id === id);
    if (i < 0) return;
    this.sessions.splice(i, 1);
    // Closing either half of a split goes back to one pane, showing the half
    // that is left.
    if (this.splitIds?.includes(id)) {
      const left = this.splitIds.find((x) => x !== id) ?? null;
      this.splitIds = null;
      if (left) this.activeId = left;
    }
    if (this.activeId === id) {
      this.activeId = this.sessions[Math.max(0, i - 1)]?.id ?? null;
    }
    if (this.sessions.length === 0 && this.ticker) {
      clearInterval(this.ticker);
      this.ticker = undefined;
    }
    this.syncBridge();
  }

  ensureOne() {
    if (this.sessions.length === 0) this.create();
  }
}

export const terminal = new TerminalStore();

// Remote bridge tab management (see BRIDGE_PROTOCOL.md): companions ask to
// open/close tabs; sessions are owned by the UI, so the requests land here.
// "open" is handled by the main window only — the emit reaches every window,
// and without the filter each one would spawn a tab. "close" is by unique id,
// so exactly the window owning that session acts on it.
void listen<{ agent: boolean; ws?: string; login?: string }>("bridge://open", (e) => {
  // The tab is for one window (project); the main window when none is named.
  if (getCurrentWebviewWindow().label !== (e.payload.ws ?? "main")) return;
  settings.setTerminalOpen(true);
  // `login`: a device's `agent_login` (the command comes from the bridge's own
  // fixed table); like Settings' Log in, on this computer, not a server.
  if (e.payload.login) terminal.create(e.payload.login, true);
  else terminal.create(e.payload.agent ? settings.agentCommand || "claude" : undefined);
});
void listen<string>("bridge://remote-size", (e) => {
  if (terminal.sessions.some((s) => s.id === e.payload)) terminal.remoteHeld[e.payload] = true;
});
void listen<string>("bridge://remote-release", (e) => {
  delete terminal.remoteHeld[e.payload];
});
void listen<string>("bridge://close", (e) => {
  if (terminal.sessions.some((s) => s.id === e.payload)) terminal.close(e.payload);
});
void listen<{ id: string; name: string }>("bridge://rename", (e) => {
  if (terminal.sessions.some((s) => s.id === e.payload.id)) terminal.rename(e.payload.id, e.payload.name);
});

// A folder change is a change the remote must hear about (project list).
$effect.root(() => {
  $effect(() => {
    void workspace.root;
    terminal.syncBridge();
  });
});
