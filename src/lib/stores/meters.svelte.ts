import { invoke } from "@tauri-apps/api/core";
import { terminal } from "./terminal.svelte";
import { workspace } from "./workspace.svelte";
import { settings, type FolderAgent } from "./settings.svelte";

export interface SysSample {
  cpu_busy: number | null;
  cores: number;
  mem_total: number | null;
  mem_used: number | null;
  pressure: "normal" | "warn" | "critical" | null;
}

export interface AgentSession {
  session_id: string;
  cwd: string;
  model: string | null;
  context_tokens: number | null;
  input: number;
  output: number;
  cache_read: number;
  cache_write: number;
  cost_usd: number | null;
  limit: { kind: string; resets_at: number } | null;
  last_activity: number | null;
}

export interface LimitWindow {
  used_percentage: number;
  resets_at: number | null;
}

/** What Claude Code's status line last reported in one terminal (opt-in
 *  bridge, see meter_bridge.rs). */
export interface TermMeter {
  id: string;
  session_id: string | null;
  model: string | null;
  context_size: number | null;
  context_used: number | null;
  five_hour: LimitWindow | null;
  seven_day: LimitWindow | null;
  cost_usd: number | null;
  updated_at: number;
}

/** Claude Code and its status-line meter (agent_setup.rs). */
export interface Provider {
  id: "claude";
  name: string;
  installed: boolean;
  logged_in: boolean | null;
  /** Who is signed in, when the agent says (Claude Code: the email). */
  account: string | null;
  /** Plan: "max", "team", … */
  plan: string | null;
  login_cmd: string | null;
  limits: "bridge";
  /** Claude Code's status line goes through pd-meter. */
  connected: boolean;
}

/** quota-axi as installed by Playdown (quota.rs). */
export interface QuotaStatus {
  /** The version Install puts in place. */
  version: string;
  installed: string | null;
  /** Newest Node.js found, and whether it is new enough (22.19+). */
  node: string | null;
  node_ok: boolean;
  brew: boolean;
  installing: boolean;
  node_installing: boolean;
  providers: { id: string; name: string }[];
}

/** Whether a provider's login is on this computer (`quota-axi auth`). */
export interface QuotaAuth {
  id: string;
  name: string;
  state: "found" | "expired" | "keychain" | "none";
  /** An extra account's folder; null for the default account. */
  folder: string | null;
}

export interface QuotaWin {
  id: string;
  label: string;
  kind: string;
  /** 0..1; left is null for a window that is a share of another one. */
  left: number | null;
  used: number | null;
  resets_at: number | null;
  /** Share of the window's time still to run, 0..1. */
  time_left: number | null;
  /** "ahead" = used faster than time passes, "behind" / "on_pace", "unknown". */
  pace: string | null;
  spend: string | null;
}

/** One provider account's plan limits, as quota-axi reported them. */
export interface QuotaRow {
  key: string;
  id: string;
  name: string;
  plan: string | null;
  account: string | null;
  status: "fresh" | "stale" | "unavailable" | "auth_required" | "rate_limited" | "error" | string;
  reason: string | null;
  auth: string | null;
  error: string | null;
  refreshed_at: number | null;
  windows: QuotaWin[];
  credits: string | null;
  /** The extra account folder this lane reads; null for the default one. */
  folder: string | null;
  /** No login there at all. */
  not_set_up: boolean;
}

/** A card in Meters: a connected provider account, and for Claude Code
 *  the status-line meter too. */
export interface Account {
  key: string;
  id: string;
  name: string;
  /** null until quota-axi has answered (or when Claude Code is connected
   *  through its status line only). */
  row: QuotaRow | null;
  /** Through quota-axi (else: Claude Code's status line only). */
  viaQuota: boolean;
  /** An extra account's folder (Claude Code, Codex); null for the default. */
  folder: string | null;
}

/** One of the user's processes (procs.rs). */
export interface ProcRow {
  pid: number;
  /** Start time (epoch s): with pid, names this exact process. */
  started: number;
  name: string;
  app: string | null;
  /** Share of one core; null on the first reading. */
  cpu: number | null;
  mem: number;
  /** Playdown itself: never offered a kill. */
  own: boolean;
}

export type Health = "ok" | "warn" | "critical";

const SYS_EVERY_MS = 2000;
/** CPU history kept for the sparkline: two minutes at one reading per 2 s. */
const HISTORY = 60;
const AGENTS_EVERY_MS = 5000;
const PROCS_EVERY_MS = 3000;
/** quota-axi asks each provider's own endpoint: a few minutes apart is
 *  plenty for plan limits, and gentle on their rate limits. */
const QUOTA_EVERY_MS = 3 * 60_000;

/** Local folders whose Claude Code sessions are worth reading: each local
 *  terminal's start folder (a worktree, say) and the open folder. */
export function agentFolders(): string[] {
  const out = new Set<string>();
  for (const s of terminal.sessions) {
    if (s.server) continue;
    const dir = s.cwd ?? workspace.root;
    if (dir) out.add(dir);
  }
  if (workspace.root) out.add(workspace.root);
  return [...out];
}

/** Meter readings, taken only while something on screen shows them.
 *  Each view holds a lease (acquire...() returns its release); with no lease,
 *  or with the window hidden, no timer runs and nothing is read. */
class Meters {
  sys = $state<SysSample | null>(null);
  agents = $state<AgentSession[]>([]);
  termMeters = $state<TermMeter[]>([]);
  /** When agents was last read (ms), 0 = not yet. */
  agentsAt = $state(0);
  /** CPU busy share, oldest first (only while a view reads it). */
  cpuHistory = $state<number[]>([]);
  providers = $state<Provider[] | null>(null);
  providersBusy = $state(false);
  quota = $state<QuotaStatus | null>(null);
  quotaAuth = $state<QuotaAuth[] | null>(null);
  quotaRows = $state<QuotaRow[]>([]);
  /** When quota-axi last answered (ms), 0 = not yet. */
  quotaAt = $state(0);
  quotaErr = $state<string | null>(null);
  quotaBusy = $state(false);
  /** Top processes, while the folded list is open. */
  procs = $state<ProcRow[] | null>(null);
  procsSupported = $state(true);

  /** CPU averaged over the last ~10 s, so one busy moment does not turn
   *  the status chip red. */
  get cpuSmooth(): number | null {
    const h = this.cpuHistory.slice(-5);
    return h.length ? h.reduce((a, b) => a + b, 0) / h.length : null;
  }

  get cpuHealth(): Health {
    const c = this.cpuSmooth;
    return c == null ? "ok" : c >= 0.9 ? "critical" : c >= 0.7 ? "warn" : "ok";
  }

  /** macOS memory pressure when known (the system's own judgment: a full
   *  RAM is normal there), else how full it is. */
  get memHealth(): Health {
    const s = this.sys;
    if (s?.pressure) return s.pressure === "normal" ? "ok" : s.pressure;
    if (s?.mem_used == null || !s.mem_total) return "ok";
    const r = s.mem_used / s.mem_total;
    return r >= 0.95 ? "critical" : r >= 0.85 ? "warn" : "ok";
  }

  get health(): Health {
    const order: Health[] = ["ok", "warn", "critical"];
    return order[Math.max(order.indexOf(this.cpuHealth), order.indexOf(this.memHealth))];
  }

  /** Agents and their login / meter state; runs their status commands, so
   *  only on demand (the Meters view opening, Refresh, after Connect). */
  async loadProviders() {
    if (this.providersBusy) return;
    this.providersBusy = true;
    try {
      this.providers = await invoke<Provider[]>("agent_providers");
    } catch (e) {
      console.error("agent_providers failed:", e);
    } finally {
      this.providersBusy = false;
    }
  }

  /** Put the plan-limit meter into Claude Code's settings (or take it out). */
  async connectClaude(on: boolean) {
    this.providersBusy = true;
    try {
      this.providers = await invoke<Provider[]>("claude_meter_connect", { on });
    } finally {
      this.providersBusy = false;
    }
  }

  isConnected(p: Provider): boolean {
    return p.connected;
  }

  nameOf(id: string): string {
    return this.quota?.providers.find((p) => p.id === id)?.name ?? id;
  }

  /** The cards Meters shows: each connected provider account, in the order
   *  connected, then Claude Code when only its status line is connected. */
  get accounts(): Account[] {
    const out: Account[] = [];
    for (const id of settings.meterProviders) {
      let rows = this.quotaRows.filter((r) => r.id === id);
      // Someone who uses only extra accounts has no default login: no card
      // for that one.
      if (rows.some((r) => r.folder)) rows = rows.filter((r) => r.folder || !r.not_set_up);
      if (rows.length) {
        for (const row of rows) out.push({ key: row.key, id, name: row.name, row, viaQuota: true, folder: row.folder });
      } else out.push({ key: id, id, name: this.nameOf(id), row: null, viaQuota: true, folder: null });
    }
    const claude = this.providers?.find((p) => p.id === "claude");
    if (claude?.installed && claude.connected && !settings.meterProviders.includes("claude")) {
      out.push({ key: "claude", id: "claude", name: claude.name, row: null, viaQuota: false, folder: null });
    }
    return out;
  }

  async loadQuota() {
    try {
      this.quota = await invoke<QuotaStatus>("quota_status");
    } catch (e) {
      console.error("quota_status failed:", e);
    }
  }

  /** Which providers have a login here: local files only, nothing sent. */
  async loadQuotaAuth() {
    if (!this.quota?.installed) return;
    try {
      this.quotaAuth = await invoke<QuotaAuth[]>("quota_auth", { folders: $state.snapshot(settings.agentFolders) });
    } catch (e) {
      // A check already running (Settings reopened): its answer will do.
      if (String(e) !== "already running") this.quotaErr = String(e);
    }
  }

  /** The connected providers' plan limits. quota-axi reuses a reading up to
   *  60 s old, so a quick Refresh does not ask the vendors again. */
  async readQuota() {
    if (this.quotaBusy) {
      // Asked again mid-read (an account added, a Keychain grant): read once
      // more when this one ends, so the answer includes it.
      this.quotaAgain = true;
      return;
    }
    const ids = settings.meterProviders;
    if (!ids.length) {
      this.quotaRows = [];
      return;
    }
    if (!this.quota) await this.loadQuota();
    if (!this.quota?.installed) return;
    this.quotaBusy = true;
    try {
      const rows = await invoke<QuotaRow[]>("quota_read", {
        providers: ids,
        folders: $state.snapshot(settings.agentFolders),
      });
      // A reading quota-axi reused from its cache carries no account (it
      // never caches who you are): keep the one seen before.
      const before = new Map(this.quotaRows.map((r) => [r.key, r.account]));
      this.quotaRows = rows.map((r) => (r.account ? r : { ...r, account: before.get(r.key) ?? null }));
      this.quotaAt = Date.now();
      this.quotaErr = null;
    } catch (e) {
      // Another window's read is running: its answer will do.
      if (String(e) !== "already running") this.quotaErr = String(e);
    } finally {
      this.quotaBusy = false;
    }
    if (this.quotaAgain) {
      this.quotaAgain = false;
      await this.readQuota();
    }
  }
  private quotaAgain = false;

  async connectQuota(id: string, on: boolean) {
    await settings.setMeterProvider(id, on);
    if (on) await this.readQuota();
    else this.quotaRows = this.quotaRows.filter((r) => r.id !== id);
  }

  /** One read that may show macOS's Keychain dialog; quota-axi keeps the
   *  grant, so later reads use it. */
  async allowKeychain(id: string, folder: string | null = null) {
    const rows = await invoke<QuotaRow[]>("quota_allow_keychain", { provider: id, folder });
    // That read covered one account; a normal read brings every card up to
    // date with the grant in place.
    if (settings.meterProviders.includes(id)) void this.readQuota();
    await this.loadQuotaAuth();
    return rows;
  }

  /** Settings ▸ Add account: makes the folder (when new), keeps it, and
   *  shows the provider in Meters. Returns the folder's path. */
  async addFolder(id: FolderAgent, input: string): Promise<string> {
    const path = await invoke<string>("agent_folder_add", { provider: id, input });
    await settings.setAgentFolder(id, path, true);
    if (!settings.meterProviders.includes(id)) await settings.setMeterProvider(id, true);
    await this.loadQuotaAuth();
    void this.readQuota();
    return path;
  }

  /** Forgets the folder in Playdown only: the folder and its login stay. */
  async removeFolder(id: FolderAgent, path: string) {
    await settings.setAgentFolder(id, path, false);
    this.quotaRows = this.quotaRows.filter((r) => !(r.id === id && r.folder === path));
    this.quotaAuth = this.quotaAuth?.filter((a) => !(a.id === id && a.folder === path)) ?? null;
  }

  private procLeases = 0;
  private procTimer: ReturnType<typeof setInterval> | undefined;
  private procBusy = false;

  acquireProcs(): () => void {
    this.procLeases++;
    this.syncProcs();
    let released = false;
    return () => {
      if (released) return;
      released = true;
      this.procLeases--;
      this.syncProcs();
    };
  }

  private syncProcs() {
    const want = this.procLeases > 0 && this.visible();
    if (want && !this.procTimer) {
      void this.readProcs();
      this.procTimer = setInterval(() => void this.readProcs(), PROCS_EVERY_MS);
    } else if (!want && this.procTimer) {
      clearInterval(this.procTimer);
      this.procTimer = undefined;
    }
  }

  async readProcs() {
    if (this.procBusy) return;
    this.procBusy = true;
    try {
      const r = await invoke<{ supported: boolean; rows: ProcRow[] }>("top_processes", {
        by: settings.procsBy,
        limit: 10,
      });
      this.procsSupported = r.supported;
      this.procs = r.rows;
    } catch (e) {
      console.error("top_processes failed:", e);
    } finally {
      this.procBusy = false;
    }
  }

  /** SIGTERM (force: SIGKILL) to the process the row showed. */
  async kill(row: ProcRow, force: boolean) {
    await invoke("kill_process", { pid: row.pid, started: row.started, force });
    // Give it a moment to go, then show the list without it.
    setTimeout(() => void this.readProcs(), 700);
  }

  private sysLeases = 0;
  private sysTimer: ReturnType<typeof setInterval> | undefined;
  private sysWarmup: ReturnType<typeof setTimeout> | undefined;
  private agentLeases = 0;
  private agentTimer: ReturnType<typeof setInterval> | undefined;
  private agentBusy = false;
  private quotaTimer: ReturnType<typeof setInterval> | undefined;

  acquireSys(): () => void {
    this.sysLeases++;
    this.syncSys();
    let released = false;
    return () => {
      if (released) return;
      released = true;
      this.sysLeases--;
      this.syncSys();
    };
  }

  acquireAgents(): () => void {
    this.agentLeases++;
    this.syncAgents();
    let released = false;
    return () => {
      if (released) return;
      released = true;
      this.agentLeases--;
      this.syncAgents();
    };
  }

  /** Start or stop the timers to match leases and window visibility. */
  sync() {
    this.syncSys();
    this.syncAgents();
    this.syncProcs();
  }

  private visible(): boolean {
    return typeof document === "undefined" || document.visibilityState === "visible";
  }

  private syncSys() {
    const want = this.sysLeases > 0 && this.visible();
    if (want && !this.sysTimer) {
      void this.readSys();
      // CPU share needs two readings; take the second soon so the first
      // number shows up without waiting a full period.
      this.sysWarmup = setTimeout(() => void this.readSys(), 400);
      this.sysTimer = setInterval(() => void this.readSys(), SYS_EVERY_MS);
    } else if (!want && this.sysTimer) {
      clearInterval(this.sysTimer);
      clearTimeout(this.sysWarmup);
      this.sysTimer = undefined;
    }
  }

  private syncAgents() {
    const want = this.agentLeases > 0 && this.visible();
    if (want && !this.agentTimer) {
      void this.readAgents();
      this.agentTimer = setInterval(() => void this.readAgents(), AGENTS_EVERY_MS);
      // A reading younger than the period is still good: no new one on
      // every reopen of the view.
      if (Date.now() - this.quotaAt > QUOTA_EVERY_MS) void this.readQuota();
      this.quotaTimer = setInterval(() => void this.readQuota(), QUOTA_EVERY_MS);
    } else if (!want && this.agentTimer) {
      clearInterval(this.agentTimer);
      clearInterval(this.quotaTimer);
      this.agentTimer = undefined;
      this.quotaTimer = undefined;
    }
  }

  private async readAgents() {
    // A slow disk must not stack calls on top of each other.
    if (this.agentBusy) return;
    const cwds = agentFolders();
    const ids = [...terminal.sessions.filter((s) => !s.server).map((s) => s.id), ...extraTerminalIds()];
    this.agentBusy = true;
    try {
      const [agents, termMeters] = await Promise.all([
        cwds.length ? invoke<AgentSession[]>("agent_usage", { cwds }) : Promise.resolve([]),
        ids.length ? invoke<TermMeter[]>("agent_meters", { ids }) : Promise.resolve([]),
      ]);
      this.agents = agents;
      this.termMeters = termMeters;
      this.agentsAt = Date.now();
    } catch (e) {
      console.error("agent_usage failed:", e);
    } finally {
      this.agentBusy = false;
    }
  }

  private async readSys() {
    try {
      const s = await invoke<SysSample>("sys_sample");
      this.sys = s;
      if (s.cpu_busy != null) this.cpuHistory = [...this.cpuHistory.slice(1 - HISTORY), s.cpu_busy];
    } catch (e) {
      console.error("sys_sample failed:", e);
    }
  }
}

/** Terminals that live on another computer (the tablet app mirrors them): the
 *  desktop has none, so this is empty there. */
let extraTerminalIds: () => string[] = () => [];
export function setExtraTerminalIds(fn: () => string[]) {
  extraTerminalIds = fn;
}

/** Hosts that cannot sign in to agent accounts (the tablet app) hide that block. */
export const meterOptions = { accounts: true };

export const meters = new Meters();

if (typeof document !== "undefined") {
  document.addEventListener("visibilitychange", () => meters.sync());
}
