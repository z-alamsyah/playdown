/** Remote servers (SSH): which server this window opens new terminals on.
 *  Rust owns the ssh processes (see src-tauri/src/servers.rs and
 *  SERVER_PROTOCOL.md); a terminal tab remembers its own server, so tabs on
 *  a previous server keep working after switching. */
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { LazyStore } from "@tauri-apps/plugin-store";
import { confirm } from "@tauri-apps/plugin-dialog";
import { terminal } from "./terminal.svelte";
import { settings } from "./settings.svelte";
import { workspace } from "./workspace.svelte";
import { groups } from "./groups.svelte";
import { ui } from "./ui.svelte";
import { remoteUri, serverRealpath, splitRemote } from "../tauri/fs";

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

  /** Servers this window joined: each is let go once nothing here uses it
   *  (see the effect below). Not reactive. */
  readonly joined = new Set<string>();

  pickerOpen = $state(false);
  recent = $state<string[]>([]);
  /** Connecting also shows the folder in the explorer. */
  openInExplorer = $state(true);

  async loadRecent() {
    const r = await store.get<string[]>("recentServers");
    if (Array.isArray(r)) this.recent = r;
    const x = await store.get<boolean>("serverOpenInExplorer");
    if (typeof x === "boolean") this.openInExplorer = x;
  }

  setOpenInExplorer(on: boolean) {
    this.openInExplorer = on;
    void store.set("serverOpenInExplorer", on);
  }

  /** Show `folder` (`~` allowed) of `host` in the explorer. */
  async showFolder(host: string, folder: string) {
    try {
      const r = await serverRealpath(host, folder);
      if (!r.dir) throw new Error(`${folder} is not a folder.`);
      await workspace.setRoot(remoteUri(host, r.path));
      settings.showSideView("files");
    } catch (e) {
      ui.flash(`Couldn't open ${folder} on ${shortHost(host)}: ${e}`);
    }
  }

  /** Ask for a folder on the server and show it. */
  askFolder() {
    const host = this.host ?? workspace.host;
    if (!host) return;
    const now = splitRemote(workspace.server.root);
    ui.showPrompt({
      title: `Open a folder on ${shortHost(host)}`,
      value: now?.host === host ? now.path : this.cwd,
      placeholder: "e.g. ~/projects/shop",
      confirmLabel: "Open",
      onSubmit: (raw) => {
        ui.closePrompt();
        void this.showFolder(host, raw.trim() || "~");
      },
    });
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
      if (this.openInExplorer) void this.showFolder(host, cwd);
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
      this.host = host;
      this.joined.add(host);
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
      if (this.openInExplorer) await this.showFolder(host, cwd);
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

  /** Servers a terminal, editor tab or the explorer of this window uses. */
  used(): Set<string> {
    const u = new Set<string>();
    for (const s of terminal.sessions) if (s.server) u.add(s.server);
    if (workspace.host) u.add(workspace.host);
    for (const g of groups.groups) {
      for (const t of g.tabs) {
        const h = splitRemote(t.path)?.host;
        if (h) u.add(h);
      }
    }
    return u;
  }

  /** Let go of the current server: this window's terminals and files there
   *  close (sessions it adopted keep running on the server). New terminals
   *  open on this computer again, and its folder leaves the explorer. */
  async disconnect() {
    const host = this.host;
    if (!host) return;
    const prefix = remoteUri(host, "/");
    const unsaved = Object.keys(groups.documents).filter(
      (p) => p.startsWith(prefix) && groups.isDirtyPath(p),
    );
    if (unsaved.length) {
      const ok = await confirm(
        `${unsaved.length === 1 ? "A file" : `${unsaved.length} files`} on ${shortHost(host)} ${unsaved.length === 1 ? "has" : "have"} unsaved changes. Disconnect and lose them?`,
        { title: "Disconnect", kind: "warning", okLabel: "Disconnect" },
      );
      if (!ok) return;
    }
    // The server first: closing the tabs alone would hang up adopted
    // sessions too.
    this.joined.delete(host);
    await invoke("server_disconnect", { host }).catch(() => {});
    for (const s of terminal.sessions.filter((x) => x.server === host)) terminal.close(s.id);
    groups.dropUnder(prefix);
    if (workspace.host === host) await workspace.close(workspace.server);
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

// A server this window moved away from: let it go once its last terminal,
// editor tab and explorer folder there are closed.
$effect.root(() => {
  $effect(() => {
    const used = servers.used();
    for (const h of [...servers.joined]) {
      if (h !== servers.host && !used.has(h)) {
        servers.joined.delete(h);
        void invoke("server_disconnect", { host: h }).catch(() => {});
      }
    }
  });
});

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
  // Back after a drop: files may have changed meanwhile.
  if (ev.state === "connected" && workspace.host === ev.host) {
    void workspace.server.refresh();
  }
});
