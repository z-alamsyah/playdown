// Registry of chat-UI Claude sessions. Each one is a row in the terminal list
// (terminal store, kind "claude-ui"); this store owns the process side.

import { homeDir } from "@tauri-apps/api/path";
import { terminal } from "../stores/terminal.svelte";
import { settings } from "../stores/settings.svelte";
import { workspace } from "../stores/workspace.svelte";
import { ui } from "../stores/ui.svelte";
import { invoke } from "@tauri-apps/api/core";
import type { ClaudeUiSession, SessionHooks } from "./session.svelte";
import { forgetPhone } from "./remote-boot";

/** Claude Code running in a terminal (src-tauri/src/term_claude.rs). */
export interface TermClaude {
  pid: number;
  sessionId: string;
  cwd: string;
  busy: boolean;
}

const BUSY = "Claude or one of its agents is working. Wait until it ends (or stop it), then try again.";

/** A row's status and title follow its chat session. */
function hooksFor(id: string): SessionHooks {
  return {
    status: (st) => terminal.setClaudeStatus(id, st),
    title: (t) => terminal.setTitle(id, t),
    // The first waiting request and the running workflow, for phones (bridge `sessions`).
    extras: (x) => terminal.setExtras(id, x),
  };
}

class ClaudeUiStore {
  private sessions = new Map<string, ClaudeUiSession>();
  /** Rows being switched from a terminal (a double click switches once). */
  private switching = new Set<string>();
  /** "Resume Claude session…" picker. */
  pickerOpen = $state(false);

  get(id: string): ClaudeUiSession | undefined {
    return this.sessions.get(id);
  }

  /** Claude UI sessions run on this computer, in its open folder. */
  async folder(): Promise<string | null> {
    if (!workspace.root && workspace.host) {
      ui.flash("Claude UI sessions run on this computer. Use a terminal for server folders.");
      return null;
    }
    return workspace.root ?? (await homeDir().catch(() => null));
  }

  /** A new chat-UI session (the process starts with the first message), or a
   *  past one (`resume`), shown in the terminal list. */
  async open(opts: { resume?: string; title?: string; fork?: { id: string; at?: string; text: string } } = {}): Promise<string | null> {
    if (opts.resume) {
      const open = terminal.sessions.find(
        (s) => s.kind === "claude-ui" && this.sessions.get(s.id)?.sessionId === opts.resume,
      );
      if (open) {
        terminal.setActive(open.id);
        return open.id;
      }
    }
    const cwd = await this.folder();
    if (!cwd) return null;
    if (!settings.terminalOpen) void settings.setTerminalOpen(true);
    // The chat UI's code is fetched on first use, not at startup.
    const [{ ClaudeUiSession }] = await Promise.all([import("./session.svelte"), import("./ClaudeView.svelte")]);
    const id = terminal.createClaudeUi();
    const fork = opts.fork?.at ? { id: opts.fork.id, at: opts.fork.at } : undefined;
    const s = new ClaudeUiSession(id, cwd, hooksFor(id), opts.resume, fork);
    this.sessions.set(id, s);
    if (opts.fork) s.draft = opts.fork.text;
    if (opts.resume || opts.fork) void s.loadHistory(opts.title);
    return id;
  }

  /** A new session that starts from a message of `from`: it keeps the conversation
   *  before that message, and the message itself is put back in the composer. */
  async forkFrom(from: ClaudeUiSession, turnKey: string): Promise<string | null> {
    const point = from.chat.forkPoint(turnKey);
    const turn = from.chat.turns.find((t) => t.key === turnKey);
    const sid = from.sessionId;
    if (!turn?.user) return null;
    if (!point) {
      ui.flash("What came before this message is not loaded, so a fork would lose it. Fork from a later message.");
      return null;
    }
    if (point.at && !sid) {
      ui.flash("Send a message first: this session has nothing to fork yet.");
      return null;
    }
    const title = `Fork: ${terminal.displayName(terminal.sessions.find((s) => s.id === from.id)!)}`.slice(0, 60);
    return this.open({ title, fork: { id: sid ?? "", at: point.at, text: turn.user.text } });
  }

  /** A past session in a plain terminal (`claude --resume <id>`). */
  openInTerminal(sessionId: string, title?: string) {
    if (!/^[0-9a-f-]{36}$/i.test(sessionId)) return;
    if (!settings.terminalOpen) void settings.setTerminalOpen(true);
    terminal.create(`${settings.agentCommand || "claude"} --resume ${sessionId}`, true, { custom: title });
  }

  /** Move a UI session to a terminal: stop the UI process, then resume the
   *  same conversation in a PTY in the same row. Only between turns. */
  async handOff(id: string) {
    const s = this.sessions.get(id);
    if (!s) return;
    const sid = s.sessionId;
    if (!sid || !/^[0-9a-f-]{36}$/i.test(sid)) {
      ui.flash("Send a message first: this session has nothing to continue yet.");
      return;
    }
    if (!s.canHandOff) {
      ui.flash(BUSY);
      return;
    }
    // Resolves once the chat's process has exited, so the terminal's
    // `claude --resume` never shares the session file with a dying process.
    await this.dispose(id);
    terminal.convertToTerminal(id, `${settings.agentCommand || "claude"} --resume ${sid}`, s.cwd);
  }

  /** Exit Claude Code, as in a terminal: its process ends, with whatever it
   *  still runs, and the row goes on as a plain shell in the same folder. */
  exit(id: string) {
    const s = this.sessions.get(id);
    if (!s) return;
    const resumable = !!s.sessionId && s.chat.turns.length > 0;
    void this.dispose(id); // nothing resumes the conversation here, so no need to wait
    terminal.convertToTerminal(id, undefined, s.cwd);
    if (resumable) ui.flash("Claude Code closed. To go on with this chat, run claude --resume here.", "ok", 6000);
  }

  /** Move a terminal running Claude Code to the chat UI: end that claude,
   *  then resume the same conversation here, in the same row. Only between
   *  turns (the reverse of handOff). */
  async fromTerminal(id: string) {
    const row = terminal.sessions.find((s) => s.id === id);
    if (!row || row.kind || row.server || this.switching.has(id)) return;
    // The terminal's own activity backs up Claude's record of being busy.
    if (row.status === "working") {
      ui.flash(BUSY);
      return;
    }
    // Fetched first, so the row is not left showing a closed terminal.
    const [{ ClaudeUiSession }] = await Promise.all([import("./session.svelte"), import("./ClaudeView.svelte")]);
    let c: TermClaude;
    this.switching.add(id);
    try {
      // Closes the terminal and resolves once its claude has exited (a few
      // seconds), so the chat's `claude --resume` never shares the session
      // file with it.
      ui.flash("Switching to chat UI…", "ok", 15000);
      c = await invoke<TermClaude>("term_claude_take", { id });
      ui.notice = null;
    } catch (e) {
      ui.flash(String(e));
      return;
    } finally {
      this.switching.delete(id);
    }
    if (!terminal.sessions.some((s) => s.id === id)) return; // closed meanwhile
    // The terminal's title (Claude Code's topic, after its status glyph)
    // names the chat, so the next message does not rename it.
    const title = row.title?.replace(/^[^\p{L}\p{N}]+/u, "").trim() || undefined;
    const s = new ClaudeUiSession(id, c.cwd, hooksFor(id), c.sessionId);
    this.sessions.set(id, s);
    terminal.convertToClaudeUi(id);
    void s.loadHistory(title);
  }

  /** Switch a Claude session between the chat UI and a terminal, in place. */
  toggleView(id: string) {
    return terminal.isClaudeUi(id) ? this.handOff(id) : this.fromTerminal(id);
  }

  /** The row was closed (its ClaudeView unmounted): end the process. */
  async dispose(id: string) {
    const s = this.sessions.get(id);
    if (!s) return;
    this.sessions.delete(id);
    forgetPhone(id);
    await s.dispose();
  }
}

export const claudeUi = new ClaudeUiStore();
