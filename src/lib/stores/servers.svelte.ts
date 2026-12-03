/** Remote servers (SSH): which server this window opens new terminals on.
 *  Rust owns the ssh processes (see src-tauri/src/servers.rs and
 *  SERVER_PROTOCOL.md); a terminal tab remembers its own server, so tabs on
 *  a previous server keep working after switching. */
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { LazyStore } from "@tauri-apps/plugin-store";
import { terminal } from "./terminal.svelte";
import { settings } from "./settings.svelte";

const store = new LazyStore("settings.json");

export interface ServerInfo {
  host: string;
  os: string;
  arch: string;
  shell: string;
  home: string;
  version: string;
  /** Sessions already running there that no window shows. */
  sessions: { id: string; cwd: string; created: number }[];
}

export interface Peer {
  name: string;
  host: string;
  os: string;
  online: boolean;
  ssh: boolean;
}

/** Steps of a connect attempt. */
export type Step = "connecting" | "login" | "downloading" | "installing" | "failed";

interface StateEvent {
  host: string;
  state: Step | "connected" | "reconnecting" | "closed";
  detail?: string;
  url?: string;
}

/** "me@box.tail1234.ts.net" -> "box" */
export function shortHost(host: string): string {
  const h = host.includes("@") ? host.slice(host.indexOf("@") + 1) : host;
  return h.split(".")[0] || h;
}

class Servers {
  // ---- the server new terminals open on ----
  host = $state<string | null>(null);
  cwd = $state("~");
  info = $state<ServerInfo | null>(null);
  phase = $state<"connected" | "reconnecting" | null>(null);
  /** Why the last reconnect try failed. */
  reconnectError = $state<string | null>(null);

  // ---- a connect attempt (the picker) ----
  trying = $state<string | null>(null);
  step = $state<Step | null>(null);
  detail = $state<string | null>(null);
  /** Tailscale SSH check: approve this login in the browser (an attempt,
   *  or a reconnect). `loginUrl` is set only for Tailscale's own site (safe
   *  to open with a click); `loginText` always, to copy by hand. */
  loginUrl = $state<string | null>(null);
  loginText = $state<string | null>(null);
  /** The user gave up on the attempt in progress. */
  private cancelled = false;

  pickerOpen = $state(false);
  recent = $state<string[]>([]);

  async loadRecent() {
    const r = await store.get<string[]>("recentServers");
    if (Array.isArray(r)) this.recent = r;
  }

  private async remember(host: string) {
    this.recent = [host, ...this.recent.filter((h) => h !== host)].slice(0, 8);
    await store.set("recentServers", $state.snapshot(this.recent));
  }

  peers(): Promise<Peer[]> {
    return invoke<Peer[]>("server_tailscale_peers");
  }

  /** Connect this window: new terminals open there from now on, and
   *  sessions left running on the server come back as tabs. */
  async connect(host: string, cwd: string) {
    host = host.trim();
    cwd = cwd.trim() || "~";
    if (!host || this.trying) return;
    if (host === this.host && this.info) {
      this.cwd = cwd; // already there: just a new starting folder
      terminal.defaultServer = { host, cwd, shell: this.info.shell };
      this.pickerOpen = false;
      return;
    }
    this.trying = host;
    this.cancelled = false;
    this.step = "connecting";
    this.detail = null;
    this.loginUrl = null;
    this.loginText = null;
    try {
      const info = await invoke<ServerInfo>("server_connect", { host });
      if (this.cancelled) {
        // It got there before the cancel did: let it go again.
        this.step = null;
        await invoke("server_disconnect", { host }).catch(() => {});
        return;
      }
      const old = this.host;
      this.host = host;
      this.cwd = cwd;
      this.info = info;
      this.phase = "connected";
      this.reconnectError = null;
      this.step = null;
      terminal.defaultServer = { host, cwd, shell: info.shell };
      void this.remember(host);
      if (!settings.terminalOpen) void settings.setTerminalOpen(true);
      for (const s of info.sessions) terminal.adopt(s.id, host, info.shell);
      if (!terminal.sessions.some((s) => s.server === host)) terminal.create();
      this.pickerOpen = false;
      // The server this window moved away from, if no tab here uses it.
      if (old && old !== host && !terminal.sessions.some((s) => s.server === old)) {
        void invoke("server_disconnect", { host: old }).catch(() => {});
      }
    } catch (e) {
      this.step = this.cancelled ? null : "failed";
      this.detail = this.cancelled ? null : String(e);
    } finally {
      this.trying = null;
      this.loginUrl = null;
      this.loginText = null;
    }
  }

  /** Give up on the attempt in progress. */
  cancel() {
    if (!this.trying) return;
    this.cancelled = true;
    void invoke("server_cancel", { host: this.trying });
  }

  /** Let go of the current server: this window's terminals there close
   *  (sessions it adopted keep running on the server). New terminals open
   *  on this computer again. */
  async disconnect() {
    const host = this.host;
    if (!host) return;
    // The server first: closing the tabs alone would hang up adopted
    // sessions too.
    await invoke("server_disconnect", { host }).catch(() => {});
    // While this.host is still set, so the unused-server hook stays quiet.
    for (const s of terminal.sessions.filter((x) => x.server === host)) terminal.close(s.id);
    terminal.defaultServer = null;
    this.host = null;
    this.info = null;
    this.phase = null;
    this.reconnectError = null;
    this.loginUrl = null;
    this.loginText = null;
  }
}

export const servers = new Servers();

// The last tab on a server this window moved away from: let that server go.
terminal.onServerUnused = (host) => {
  if (host !== servers.host) void invoke("server_disconnect", { host }).catch(() => {});
};

void listen<StateEvent>("server-state", (e) => {
  const ev = e.payload;
  if (ev.host === servers.trying) {
    if (ev.state === "login") {
      servers.loginUrl = ev.url ?? null;
      servers.loginText = ev.detail ?? null;
    }
    if (ev.state === "connecting" || ev.state === "login" || ev.state === "downloading" || ev.state === "installing") {
      servers.step = ev.state;
    }
  }
  if (ev.host === servers.host && servers.info) {
    if (ev.state === "reconnecting") {
      servers.phase = "reconnecting";
      if (ev.detail) servers.reconnectError = ev.detail;
    } else if (ev.state === "login") {
      // The reconnect wants a fresh login.
      servers.loginUrl = ev.url ?? null;
      servers.loginText = ev.detail ?? null;
    } else if (ev.state === "connected") {
      servers.phase = "connected";
      servers.reconnectError = null;
      servers.loginUrl = null;
      servers.loginText = null;
    }
  }
});
