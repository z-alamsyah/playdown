import { LazyStore } from "@tauri-apps/plugin-store";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { Theme, Side, TitlebarColor, Dock } from "../types";
import type { SessionState } from "./groups.svelte";
import { isSplitDir, type SplitDir } from "../termSplit";

const store = new LazyStore("settings.json");

/** The agents that keep each extra login in a folder of its own. */
export type FolderAgent = "claude" | "codex";
export type AgentFolders = Record<FolderAgent, string[]>;

// Per-window settings: each window (project) keeps its own folder, session, and
// titlebar color. The default "main" window uses the bare keys (back-compat);
// secondary windows suffix them so windows don't clobber each other. Everything
// else (theme, keymap, zoom, …) stays shared across windows.
let winLabel: string | null = null;
function windowLabel(): string {
  if (winLabel === null) {
    try {
      winLabel = getCurrentWindow().label;
    } catch {
      winLabel = "main";
    }
  }
  return winLabel;
}
const PER_WINDOW = new Set(["titlebarColor", "lastFolder", "session"]);
function storeKey(key: string): string {
  const w = windowLabel();
  return PER_WINDOW.has(key) && w !== "main" ? `${key}__${w}` : key;
}

/** Title bar palette → [background, foreground]. "plain" follows the theme. */
export const TITLEBAR_COLORS: Record<TitlebarColor, [string, string]> = {
  orange: ["#ff3e00", "#ffffff"],
  plain: ["var(--bg-elev)", "var(--text)"],
  skyblue: ["#0ea5e9", "#06283d"],
  darkred: ["#991b1b", "#ffffff"],
  green: ["#15803d", "#ffffff"],
};

/** Theme for a wall-clock time, used by the adaptive ("auto") mode:
 *  dark 18:00-06:00, dimmed 06:01-10:00, light 10:01-15:00, dimmed 15:01-17:59. */
export function themeForTime(now = new Date()): Theme {
  const t = now.getHours() * 60 + now.getMinutes();
  if (t >= 18 * 60 || t <= 6 * 60) return "dark";
  if (t <= 10 * 60) return "dim";
  if (t <= 15 * 60) return "light";
  return "dim";
}

/** Persisted preferences: theme, layout, zoom, keymap, and editor session. */
/** What the sidebar can stack, top to bottom. */
export const SIDE_VIEWS = ["files", "servers", "meters", "outline"] as const;
export type SideView = (typeof SIDE_VIEWS)[number];

/** Views a host (the tablet app) does not offer: "servers" connects the
 *  computer to other machines, which makes no sense from a device. */
export const hiddenSideViews: { list: SideView[] } = { list: [] };

class Settings {
  theme = $state<Theme>("dark");
  /** Follow the clock instead of a fixed choice (see themeForTime). */
  themeAuto = $state(false);
  lastFolder = $state<string | null>(null);
  session = $state<SessionState | null>(null);
  sidebarSide = $state<Side>("left");
  sidebarVisible = $state(true);
  /** Views stacked in the sidebar, in SIDE_VIEWS order. */
  sideViews = $state<SideView[]>(["files"]);
  /** Stacked views folded down to their header. */
  sideFolded = $state<SideView[]>([]);
  zoom = $state(1);
  keymap = $state<Record<string, string>>({});
  titlebarColor = $state<TitlebarColor>("orange");
  terminalOpen = $state(false);
  terminalHeight = $state(240);
  terminalWidth = $state(480);
  terminalSide = $state<Dock>("bottom");
  /** The ready-made layout last picked for split terminal panes (see
   *  termSplit.ts), which a new split starts from; null follows the dock -
   *  side by side at the bottom, stacked on the right. */
  terminalSplitDir = $state<SplitDir | null>(null);
  annotationWidth = $state(280);
  sidebarWidth = $state(250);
  jsonSortKeys = $state(false);
  recentFolders = $state<string[]>([]);
  /** OS notification when a background agent needs input / finishes. */
  agentNotifications = $state(true);
  /** Report each command's exit code (zsh; applies to new terminals). */
  shellIntegration = $state(true);
  /** Command run by "New agent terminal" (command palette). */
  agentCommand = $state("claude");
  /** CPU and memory chip in the status bar. Off by default: it polls. */
  metersChip = $state(false);
  /** Providers whose plan limits Meters shows through quota-axi (ids as
   *  quota-axi names them), connected one by one in Settings. */
  meterProviders = $state<string[]>([]);
  /** Extra Claude Code / Codex accounts: one folder each (what
   *  CLAUDE_CONFIG_DIR / CODEX_HOME point at), beside the default one. */
  agentFolders = $state<AgentFolders>({ claude: [], codex: [] });
  /** Meters > Top processes: folded by default, so a kill button is never
   *  one stray click away; and what it ranks by. */
  procsOpen = $state(false);
  procsBy = $state<"cpu" | "mem">("cpu");
  /** Meters panel in the side slot (annotate wins, then meters, then outline). */
  /** Voice input (macOS): hold right Option to talk. Needs whisper-cli. */
  voiceEnabled = $state(false);
  /** File name of a whisper.cpp model in ~/.playdown/models. */
  voiceModel = $state("");
  /** "auto" or a language code; a fixed language skips detection. */
  voiceLang = $state("auto");
  /** Remote access: bridge socket + supervised playdown-remote companion
   *  (phone terminal / Telegram). One switch — the bridge always comes up;
   *  the companion joins when its binary is installed. */
  remoteAccess = $state(false);
  /** Socket path while the bridge is running (not persisted). */
  bridgeSocket = $state<string | null>(null);
  /** Extra CLI args for the supervised companion (e.g. --telegram …). */
  remoteArgs = $state("");
  /** The companion also answers on https://<machine>.<tailnet>.ts.net, set
   *  up through Tailscale. Browsers are paired there (Settings ▸ Devices). */
  remoteHttps = $state(false);
  /** The person was told once what turning that on makes public. */
  remoteHttpsAck = $state(false);
  /** Ready info from the running companion (not persisted). */
  companion = $state<{
    urls: { url: string; kind: string; qr: string | null }[];
    /** Its version, from the ready line ("0.3.0"); null if it did not say. */
    version: string | null;
    /** What it can do beyond the one-time link: "https", "pairing", "apps". */
    features: string[];
  } | null>(null);
  /** Remote is on but the companion binary isn't installed (bridge-only). */
  companionMissing = $state(false);
  /** Remote is on but the companion exited on its own (Disconnect, crash). */
  companionStopped = $state(false);
  loaded = $state(false);

  async load() {
    try {
      // Legacy migration: the short-lived "github-*" theme names collapsed
      // into plain dark/light (which now ARE the GitHub palettes).
      const rawTheme = await store.get<string>("theme");
      const theme = (
        rawTheme === "github-dark" ? "dark" : rawTheme === "github-light" ? "light" : rawTheme
      ) as Theme | undefined;
      const themeAuto = await store.get<boolean>("themeAuto");
      const lastFolder = await store.get<string>(storeKey("lastFolder"));
      const session = await store.get<SessionState>(storeKey("session"));
      const sidebarSide = await store.get<Side>("sidebarSide");
      const sidebarVisible = await store.get<boolean>("sidebarVisible");
      const outlineVisible = await store.get<boolean>("outlineVisible");
      const sideViews = await store.get<string[]>("sideViews");
      const sideFolded = await store.get<string[]>("sideFolded");
      const zoom = await store.get<number>("zoom");
      const keymap = await store.get<Record<string, string>>("keymap");
      const titlebarColor = await store.get<TitlebarColor>(storeKey("titlebarColor"));
      const terminalHeight = await store.get<number>("terminalHeight");
      const terminalWidth = await store.get<number>("terminalWidth");
      const annotationWidth = await store.get<number>("annotationWidth");
      if (typeof annotationWidth === "number") this.annotationWidth = annotationWidth;
      const sidebarWidth = await store.get<number>("sidebarWidth");
      if (typeof sidebarWidth === "number") this.sidebarWidth = sidebarWidth;
      const jsonSortKeys = await store.get<boolean>("jsonSortKeys");
      if (typeof jsonSortKeys === "boolean") this.jsonSortKeys = jsonSortKeys;
      const recentFolders = await store.get<string[]>("recentFolders");
      if (Array.isArray(recentFolders)) this.recentFolders = recentFolders;
      const agentNotifications = await store.get<boolean>("agentNotifications");
      if (typeof agentNotifications === "boolean") this.agentNotifications = agentNotifications;
      const shellIntegration = await store.get<boolean>("shellIntegration");
      if (typeof shellIntegration === "boolean") this.shellIntegration = shellIntegration;
      const agentCommand = await store.get<string>("agentCommand");
      if (typeof agentCommand === "string" && agentCommand.trim()) this.agentCommand = agentCommand;
      const metersChip = await store.get<boolean>("metersChip");
      if (typeof metersChip === "boolean") this.metersChip = metersChip;
      const meterProviders = await store.get<string[]>("meterProviders");
      if (Array.isArray(meterProviders)) {
        this.meterProviders = meterProviders.filter((x) => typeof x === "string");
      } else if ((await store.get<boolean>("codexMeter")) === true) {
        // Before quota-axi, Codex was the one provider with this switch.
        this.meterProviders = ["codex"];
      }
      const folders = await store.get<AgentFolders>("agentFolders");
      if (folders && typeof folders === "object") {
        const list = (v: unknown) => (Array.isArray(v) ? v.filter((x): x is string => typeof x === "string") : []);
        this.agentFolders = { claude: list(folders.claude), codex: list(folders.codex) };
      }
      const procsOpen = await store.get<boolean>("procsOpen");
      if (typeof procsOpen === "boolean") this.procsOpen = procsOpen;
      const procsBy = await store.get<string>("procsBy");
      if (procsBy === "cpu" || procsBy === "mem") this.procsBy = procsBy;
      const voiceEnabled = await store.get<boolean>("voiceEnabled");
      if (typeof voiceEnabled === "boolean") this.voiceEnabled = voiceEnabled;
      const voiceModel = await store.get<string>("voiceModel");
      if (typeof voiceModel === "string") this.voiceModel = voiceModel;
      const voiceLang = await store.get<string>("voiceLang");
      if (typeof voiceLang === "string" && voiceLang) this.voiceLang = voiceLang;
      const remoteArgs = await store.get<string>("remoteArgs");
      if (typeof remoteArgs === "string") this.remoteArgs = remoteArgs;
      this.remoteHttps = (await store.get<boolean>("remoteHttps")) === true;
      this.remoteHttpsAck = (await store.get<boolean>("remoteHttpsAck")) === true;
      // One flag since v0.14; migrate the two legacy toggles (bridge/phone).
      const remoteAccess = await store.get<boolean>("remoteAccess");
      const legacyBridge = await store.get<boolean>("remoteBridge");
      const legacyPhone = await store.get<boolean>("remotePhone");
      const remoteOn = remoteAccess === true || legacyBridge === true || legacyPhone === true;
      if (remoteAccess === undefined && (legacyBridge !== undefined || legacyPhone !== undefined)) {
        void this.persist("remoteAccess", remoteOn);
      }
      if (remoteOn) {
        this.remoteAccess = true;
        void invoke<string>("bridge_start")
          .then((p) => {
            this.bridgeSocket = p;
            // Companion needs the socket up first; a missing binary is fine.
            void this.tryStartCompanion().catch((e) => console.error("companion autostart failed:", e));
          })
          .catch((e) => console.error("bridge start failed:", e));
      }
      const terminalSide = await store.get<Dock>("terminalSide");
      const terminalOpen = await store.get<boolean>("terminalOpen");
      if (titlebarColor) this.titlebarColor = titlebarColor;
      if (typeof terminalHeight === "number") this.terminalHeight = terminalHeight;
      if (typeof terminalWidth === "number") this.terminalWidth = terminalWidth;
      if (terminalSide) this.terminalSide = terminalSide;
      const terminalSplitDir = await store.get<string>("terminalSplitDir");
      if (isSplitDir(terminalSplitDir)) this.terminalSplitDir = terminalSplitDir;
      if (typeof terminalOpen === "boolean") this.terminalOpen = terminalOpen;
      if (theme) this.theme = theme;
      if (themeAuto === true) {
        this.themeAuto = true;
        this.theme = themeForTime();
      }
      if (lastFolder) this.lastFolder = lastFolder;
      if (session) this.session = session;
      if (sidebarSide) this.sidebarSide = sidebarSide;
      if (typeof sidebarVisible === "boolean") this.sidebarVisible = sidebarVisible;
      if (Array.isArray(sideViews)) {
        this.sideViews = SIDE_VIEWS.filter((v) => sideViews.includes(v));
      } else {
        // Before the stacked sidebar, Outline and Meters were their own panels.
        const metersOpen = await store.get<boolean>("metersOpen");
        this.sideViews = SIDE_VIEWS.filter(
          (v) => v === "files" || (v === "outline" && outlineVisible === true) || (v === "meters" && metersOpen === true),
        );
      }
      if (Array.isArray(sideFolded)) this.sideFolded = SIDE_VIEWS.filter((v) => sideFolded.includes(v));
      if (typeof zoom === "number") this.zoom = zoom;
      if (keymap) this.keymap = keymap;
    } catch (e) {
      console.error("Failed to load settings:", e);
    }
    this.apply();
    this.watchClock();
    this.loaded = true;
  }

  /** Re-evaluate the adaptive theme every minute, and whenever the window
   *  regains focus (a laptop can sleep through several boundaries). The timer
   *  lives as long as the window does. */
  private clockTimer: ReturnType<typeof setInterval> | undefined;
  private watchClock() {
    if (this.clockTimer) return;
    this.clockTimer = setInterval(() => this.syncClockTheme(), 60_000);
    window.addEventListener("focus", () => this.syncClockTheme());
  }

  /** Adopt the hour's theme, without persisting it (the choice is the mode). */
  private syncClockTheme() {
    if (!this.themeAuto) return;
    const next = themeForTime();
    if (next === this.theme) return;
    this.theme = next;
    this.apply();
  }

  apply() {
    document.documentElement.dataset.theme = this.theme;
    this.applyTitlebar();
  }

  applyTitlebar() {
    const [bg, fg] = TITLEBAR_COLORS[this.titlebarColor] ?? TITLEBAR_COLORS.orange;
    document.documentElement.style.setProperty("--titlebar-bg", bg);
    document.documentElement.style.setProperty("--titlebar-fg", fg);
    // For the few things that must stand out. "Plain" is the theme's own grey, so not that one.
    const plain = this.titlebarColor === "plain";
    document.documentElement.style.setProperty("--highlight-bg", plain ? "var(--accent)" : bg);
    document.documentElement.style.setProperty("--highlight-fg", plain ? "var(--bg)" : fg);
  }

  async setTitlebarColor(color: TitlebarColor) {
    this.titlebarColor = color;
    this.applyTitlebar();
    await this.persist("titlebarColor", color);
  }

  async setTerminalOpen(v: boolean) {
    this.terminalOpen = v;
    await this.persist("terminalOpen", v);
  }

  toggleTerminal() {
    void this.setTerminalOpen(!this.terminalOpen);
  }

  async setTerminalHeight(px: number) {
    this.terminalHeight = px;
    await this.persist("terminalHeight", px);
  }

  async setTerminalWidth(px: number) {
    this.terminalWidth = px;
    await this.persist("terminalWidth", px);
  }

  async setAnnotationWidth(px: number) {
    this.annotationWidth = px;
    await this.persist("annotationWidth", px);
  }

  async setSidebarWidth(px: number) {
    this.sidebarWidth = px;
    await this.persist("sidebarWidth", px);
  }

  async setJsonSortKeys(v: boolean) {
    this.jsonSortKeys = v;
    await this.persist("jsonSortKeys", v);
  }

  async setAgentNotifications(v: boolean) {
    this.agentNotifications = v;
    await this.persist("agentNotifications", v);
  }

  async setShellIntegration(v: boolean) {
    this.shellIntegration = v;
    await this.persist("shellIntegration", v);
  }

  async setMetersChip(v: boolean) {
    this.metersChip = v;
    await this.persist("metersChip", v);
  }

  async setMeterProvider(id: string, on: boolean) {
    const rest = this.meterProviders.filter((x) => x !== id);
    this.meterProviders = on ? [...rest, id] : rest;
    await this.persist("meterProviders", $state.snapshot(this.meterProviders));
  }

  async setAgentFolder(id: FolderAgent, path: string, on: boolean) {
    const rest = this.agentFolders[id].filter((x) => x !== path);
    this.agentFolders = { ...this.agentFolders, [id]: on ? [...rest, path] : rest };
    await this.persist("agentFolders", $state.snapshot(this.agentFolders));
  }

  async setProcs(v: { open?: boolean; by?: "cpu" | "mem" }) {
    if (v.open !== undefined) {
      this.procsOpen = v.open;
      await this.persist("procsOpen", v.open);
    }
    if (v.by !== undefined) {
      this.procsBy = v.by;
      await this.persist("procsBy", v.by);
    }
  }


  async setVoice(v: { enabled?: boolean; model?: string; lang?: string }) {
    if (v.enabled !== undefined) {
      this.voiceEnabled = v.enabled;
      await this.persist("voiceEnabled", v.enabled);
    }
    if (v.model !== undefined) {
      this.voiceModel = v.model;
      await this.persist("voiceModel", v.model);
    }
    if (v.lang !== undefined) {
      this.voiceLang = v.lang;
      await this.persist("voiceLang", v.lang);
    }
  }

  private async saveSide() {
    await this.persist("sideViews", $state.snapshot(this.sideViews));
    await this.persist("sideFolded", $state.snapshot(this.sideFolded));
  }

  /** Show a view in the sidebar: opens the sidebar and unfolds the view. */
  showSideView(v: SideView) {
    if (!this.sideViews.includes(v)) this.sideViews = SIDE_VIEWS.filter((x) => x === v || this.sideViews.includes(x));
    this.sideFolded = this.sideFolded.filter((x) => x !== v);
    if (!this.sidebarVisible) void this.setSidebarVisible(true);
    void this.saveSide();
  }

  /** A sidebar tab: show the view, or take it off the stack. Taking off the
   *  last one collapses the sidebar to its tab rail. */
  toggleSideView(v: SideView) {
    if (!this.sidebarVisible || !this.sideViews.includes(v)) return this.showSideView(v);
    const rest = this.sideViews.filter((x) => x !== v);
    if (rest.length) this.sideViews = rest;
    else void this.setSidebarVisible(false);
    void this.saveSide();
  }

  toggleSideFold(v: SideView) {
    this.sideFolded = this.sideFolded.includes(v) ? this.sideFolded.filter((x) => x !== v) : [...this.sideFolded, v];
    void this.saveSide();
  }

  toggleMeters() {
    this.toggleSideView("meters");
  }

  async setAgentCommand(cmd: string) {
    this.agentCommand = cmd.trim() || "claude";
    await this.persist("agentCommand", this.agentCommand);
  }

  /** Start the companion if its binary is installed; a missing binary is not
   *  an error (bridge stays useful for manual/custom companions). Throws on
   *  real start failures (port busy, bad args). */
  async tryStartCompanion(restart = false) {
    this.companionMissing = false;
    this.companionStopped = false;
    const installed = await invoke<boolean>("remote_companion_installed");
    if (!installed) {
      this.companionMissing = true;
      this.companion = null;
      return;
    }
    // Not a restart by default: the running companion is reused, so every
    // window shows the same (still valid) QR.
    const line = await invoke<string>("remote_companion_start", {
      extraArgs: this.companionArgs(),
      restart,
    });
    const ready = JSON.parse(line);
    this.companion = { urls: ready.urls ?? [], version: ready.version ?? null, features: featuresOf(ready) };
  }

  /** What the companion is started with. A companion from before `--https`
   *  ignores the flag. */
  private companionArgs(): string | null {
    return [this.remoteHttps ? "--https" : "", this.remoteArgs.trim()].filter(Boolean).join(" ") || null;
  }

  /** Take the companion's HTTPS address out of Tailscale again. The companion
   *  leaves it there when it stops (so a restart keeps the address), which
   *  makes this the one step that removes it. Run it only after the companion
   *  that would put it back is gone. `args`: what that companion ran with. */
  private async httpsOff(args: string | null) {
    try {
      await invoke<string>("remote_https_off", { args });
    } catch (e) {
      throw new Error(`The HTTPS address is still set up in Tailscale: ${e}`);
    }
  }

  async setRemoteAccess(v: boolean) {
    if (v) {
      this.bridgeSocket = await invoke<string>("bridge_start"); // throws → stays off
      this.remoteAccess = true;
      await this.persist("remoteAccess", true);
      await this.tryStartCompanion(); // may throw AFTER persisting — bridge is up either way
    } else {
      // Remote access off takes the HTTPS address away as well. The setting
      // stays, so turning Remote access on again brings the same address back.
      const hadHttps = this.remoteHttps && !!this.companion?.features.includes("https");
      const args = this.companionArgs();
      this.remoteAccess = false;
      this.companion = null;
      this.companionMissing = false;
      this.companionStopped = false;
      await invoke("remote_companion_stop").catch(() => {});
      await invoke("bridge_stop").catch(() => {});
      this.bridgeSocket = null;
      await this.persist("remoteAccess", false);
      if (hadHttps) await this.httpsOff(args);
    }
  }

  async setRemoteArgs(v: string) {
    const before = this.companionArgs();
    // Another port with HTTPS on: the address of the old port would stay in
    // Tailscale and take one of its few HTTPS ports. Remove it first, so the
    // new one can have the same address.
    const moved = this.remoteHttps && portOf(v) !== portOf(this.remoteArgs);
    this.remoteArgs = v;
    await this.persist("remoteArgs", v);
    // Apply live: the start command has restart semantics.
    if (this.remoteAccess && this.companion) {
      if (moved && this.companion.features.includes("https")) {
        await invoke("remote_companion_stop").catch(() => {});
        await this.httpsOff(before).catch((e) => console.error(e));
        await this.tryStartCompanion();
      } else {
        await this.tryStartCompanion(true);
      }
    }
  }

  /** Turn the HTTPS address on or off. Off also removes it from Tailscale. */
  async setRemoteHttps(v: boolean) {
    const before = this.companionArgs();
    const running = this.remoteAccess && !!this.companion;
    this.remoteHttps = v;
    if (v) this.remoteHttpsAck = true;
    await this.persist("remoteHttps", v);
    if (v) await this.persist("remoteHttpsAck", true);
    try {
      if (running) await this.tryStartCompanion(true);
    } finally {
      // Also when the restart failed: the old companion is stopped by then.
      if (!v && running) await this.httpsOff(before);
    }
  }

  /** Most-recent-first, deduped, capped list of opened workspace folders. */
  async addRecentFolder(path: string) {
    this.recentFolders = [path, ...this.recentFolders.filter((p) => p !== path)].slice(0, 8);
    await this.persist("recentFolders", $state.snapshot(this.recentFolders));
  }

  async setTerminalSide(side: Dock) {
    this.terminalSide = side;
    await this.persist("terminalSide", side);
  }

  toggleTerminalSide() {
    void this.setTerminalSide(this.terminalSide === "bottom" ? "right" : "bottom");
  }

  /** The layout a new terminal split starts from. */
  get splitDir(): SplitDir {
    return this.terminalSplitDir ?? (this.terminalSide === "bottom" ? "cols" : "rows");
  }

  async setSplitDir(dir: SplitDir) {
    this.terminalSplitDir = dir;
    await this.persist("terminalSplitDir", dir);
  }

  async setTheme(theme: Theme) {
    this.theme = theme;
    this.themeAuto = false; // picking a theme by hand leaves adaptive mode
    this.apply();
    await this.persist("theme", theme);
    await this.persist("themeAuto", false);
  }

  async setThemeAuto(on: boolean) {
    this.themeAuto = on;
    await this.persist("themeAuto", on);
    if (!on) return;
    this.theme = themeForTime();
    this.apply();
  }

  /** True for both dark palettes (drives editor/terminal/mermaid colors). */
  get isDark(): boolean {
    return this.theme !== "light";
  }

  /** Status-bar cycle: dark -> dimmed -> light. */
  toggleTheme() {
    const next: Theme =
      this.theme === "dark" ? "dim" : this.theme === "dim" ? "light" : "dark";
    void this.setTheme(next);
  }

  async setLastFolder(path: string | null) {
    this.lastFolder = path;
    await this.persist("lastFolder", path);
  }

  async setSession(session: SessionState) {
    this.session = session;
    await this.persist("session", session);
  }

  async setSidebarSide(side: Side) {
    this.sidebarSide = side;
    await this.persist("sidebarSide", side);
  }

  toggleSidebarSide() {
    void this.setSidebarSide(this.sidebarSide === "left" ? "right" : "left");
  }

  async setSidebarVisible(v: boolean) {
    this.sidebarVisible = v;
    await this.persist("sidebarVisible", v);
  }

  toggleSidebar() {
    void this.setSidebarVisible(!this.sidebarVisible);
  }

  toggleOutline() {
    this.toggleSideView("outline");
  }

  async setZoom(zoom: number) {
    this.zoom = zoom;
    await this.persist("zoom", zoom);
  }

  async setKeymap(keymap: Record<string, string>) {
    this.keymap = keymap;
    await this.persist("keymap", keymap);
  }

  private async persist(key: string, value: unknown) {
    try {
      await store.set(storeKey(key), value);
      await store.save();
    } catch (e) {
      console.error("Failed to persist setting:", key, e);
    }
  }
}

export const settings = new Settings();

/** `features` of a `ready` line, as a list of words. */
function featuresOf(ready: { features?: unknown }): string[] {
  return Array.isArray(ready.features) ? ready.features.filter((f): f is string => typeof f === "string") : [];
}

/** The port in the companion's arguments, read as the companion reads it. */
function portOf(args: string): number {
  const words = args.trim().split(/\s+/);
  let port = 7423;
  words.forEach((w, i) => {
    if (w === "--port") port = Number.parseInt(words[i + 1] ?? "", 10) || 7423;
  });
  return port;
}

// The companion re-announces its addresses when Tailscale or Wi-Fi comes up
// after it started, and Playdown reports when it exits on its own - so the QR
// in every window stays one that actually works.
void listen<string>("remote://companion", (e) => {
  if (!settings.remoteAccess) return;
  try {
    const next = JSON.parse(e.payload);
    settings.companion = {
      urls: next.urls ?? [],
      version: next.version ?? settings.companion?.version ?? null,
      // An address line does not repeat them.
      features: settings.companion?.features ?? [],
    };
  } catch {
    /* malformed line - keep the last good QR */
  }
});
void listen("remote://companion-exit", () => {
  settings.companion = null;
  settings.companionStopped = settings.remoteAccess;
});
