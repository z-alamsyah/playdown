<script lang="ts">
  import { settings, TITLEBAR_COLORS, type FolderAgent } from "../stores/settings.svelte";
  import { folderTag, homeShort, loginCommand } from "../meters/accounts";
  import {
    keymap,
    ACTIONS,
    prettyCombo,
    eventToCombo,
    type Action,
  } from "../stores/keymap.svelte";
  import { zoomIn, zoomOut, zoomReset } from "../tauri/zoom";
  import { invoke } from "@tauri-apps/api/core";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { ui } from "../stores/ui.svelte";
  import PairDevice from "./PairDevice.svelte";
  import PairedDevices from "./PairedDevices.svelte";
  import { pairing } from "../stores/pairing.svelte";
  import { meters, type Provider, type QuotaAuth } from "../stores/meters.svelte";
  import { terminal } from "../stores/terminal.svelte";
  import { appUpdate } from "../stores/appUpdate.svelte";
  import type { TitlebarColor } from "../types";

  interface VoiceStatus {
    cli: string | null;
    models: string[];
    models_dir: string;
    installing: boolean;
    downloading: boolean;
    brew: boolean;
  }
  let voiceInfo = $state<VoiceStatus | null>(null);
  const IS_MAC_UI = typeof navigator !== "undefined" && navigator.platform.toLowerCase().includes("mac");
  const TURBO = "ggml-large-v3-turbo-q5_0.bin";
  const LANGS = [
    ["auto", "Auto"],
    ["id", "Indonesian"],
    ["en", "English"],
  ] as const;

  async function loadVoice() {
    try {
      voiceInfo = await invoke<VoiceStatus>("voice_status");
    } catch (e) {
      console.error("voice_status failed:", e);
    }
  }

  /** Turning on picks a model if none is set: the turbo one when present. */
  function enableVoice() {
    const models = voiceInfo?.models ?? [];
    const model = models.includes(settings.voiceModel)
      ? settings.voiceModel
      : (models.find((m) => m.includes("large-v3-turbo")) ?? models[0] ?? "");
    void settings.setVoice({ enabled: !!model, model });
  }

  // ---- voice setup: Install (brew) and Download (model), run by Playdown --
  let installBusy = $state(false);
  let downloadBusy = $state(false);
  let voiceError = $state<{ install?: string; download?: string }>({});
  let progress = $state<{ done: number; total: number } | null>(null);
  // Also true when Settings was reopened while a job still runs.
  const voiceInstalling = $derived(installBusy || !!voiceInfo?.installing);
  const voiceDownloading = $derived(downloadBusy || !!voiceInfo?.downloading);
  const mb = (b: number) => Math.round(b / 1e6);

  $effect(() => {
    if (!voiceInstalling && !voiceDownloading) return;
    const t = setInterval(async () => {
      if (voiceDownloading) {
        progress = await invoke<{ done: number; total: number }>("voice_download_progress").catch(() => progress);
      }
      // Reopened mid-way: no call of this view waits for the job, so follow
      // it through the status until it ends.
      if ((voiceInfo?.installing && !installBusy) || (voiceInfo?.downloading && !downloadBusy)) await loadVoice();
    }, 700);
    return () => clearInterval(t);
  });

  /** Both parts in place after a setup click: turn voice on, say how. */
  async function afterSetup(okText: string) {
    await loadVoice();
    if (voiceInfo?.cli && voiceInfo.models.length) {
      enableVoice();
      ui.flash("Voice input is on: hold right Option to talk.", "ok", 5000);
    } else {
      ui.flash(okText, "ok", 4000);
    }
  }

  async function installCli() {
    installBusy = true;
    voiceError = { ...voiceError, install: undefined };
    try {
      await invoke<string>("voice_install_cli");
      installBusy = false;
      await afterSetup("whisper.cpp installed. Now download a model.");
    } catch (e) {
      const msg = String(e);
      if (msg === "stopped") ui.flash("Install stopped.", "ok");
      else voiceError = { ...voiceError, install: msg };
      await loadVoice();
    } finally {
      installBusy = false;
    }
  }

  async function downloadModel() {
    downloadBusy = true;
    progress = { done: 0, total: 574_041_195 };
    voiceError = { ...voiceError, download: undefined };
    try {
      const name = await invoke<string>("voice_download_model");
      await settings.setVoice({ model: name });
      downloadBusy = false;
      await afterSetup("Model downloaded and checked. Now install whisper.cpp.");
    } catch (e) {
      const msg = String(e);
      if (msg === "stopped") ui.flash("Download stopped.", "ok");
      else voiceError = { ...voiceError, download: msg };
      await loadVoice();
    } finally {
      downloadBusy = false;
      progress = null;
    }
  }

  const stopJob = (job: "install" | "download") => void invoke("voice_setup_stop", { job });

  const titlebarColors = Object.keys(TITLEBAR_COLORS) as TitlebarColor[];

  // The `playdown` command: where it is installed (null = not installed).
  let cliPath = $state<string | null>(null);
  let cliBusy = $state(false);
  let cliError = $state("");
  $effect(() => {
    void invoke<string | null>("cli_status").then((p) => (cliPath = p));
  });
  async function cliAction(install: boolean) {
    cliBusy = true;
    cliError = "";
    try {
      if (install) {
        cliPath = await invoke<string>("install_cli");
        ui.flash(`Installed: run "playdown ." in any folder.`, "ok", 3000);
      } else {
        await invoke("uninstall_cli");
        cliPath = null;
        ui.flash("The playdown command was removed.", "ok", 3000);
      }
    } catch (e) {
      cliError = String(e);
    } finally {
      cliBusy = false;
    }
  }

  const INSTALL_CMD =
    "curl -fsSL https://raw.githubusercontent.com/z-alamsyah/playdown-remote/main/install.sh | sh";

  type Tab = "general" | "terminal" | "remote" | "shortcuts";
  const TABS: { id: Tab; label: string }[] = [
    { id: "general", label: "General" },
    { id: "terminal", label: "Terminal & agents" },
    { id: "remote", label: "Remote" },
    { id: "shortcuts", label: "Shortcuts" },
  ];
  // Opened at a tab from elsewhere (Meters' "Connect in Settings")?
  const asked = TABS.find((t) => t.id === ui.settingsTab)?.id;
  let tab = $state<Tab>(asked ?? "general");
  ui.settingsTab = null;

  $effect(() => {
    if (tab !== "terminal") return;
    void loadVoice();
    // Runs the agents' status commands: only when this tab is shown.
    if (!meters.providers) void meters.loadProviders();
    // Local only: quota-axi's install state, then which logins exist here.
    void meters.loadQuota().then(() => meters.loadQuotaAuth());
    // Folder names only: other accounts' folders already in the home folder.
    void invoke<Record<FolderAgent, string[]>>("agent_folders_found").then(
      (f) => (foundFolders = f),
      () => {},
    );
  });

  // ---- agent accounts (plan limits in Meters) ------------------------------
  const claude = $derived(meters.providers?.find((p) => p.id === "claude" && p.installed) ?? null);
  let agentBusy = $state<string | null>(null);
  const planName = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);
  const humane = (s: string) => s.replace(/_/g, " ");

  function agentWho(p: Provider): string {
    if (p.logged_in === false) return "Not logged in";
    const parts = [p.account, p.plan && planName(p.plan)].filter(Boolean);
    return parts.length ? parts.join(" · ") : p.logged_in ? "Logged in" : "";
  }

  async function connectStatusLine(_p: Provider, on: boolean) {
    agentBusy = "line";
    try {
      await meters.connectClaude(on);
      ui.flash(
        on
          ? "Claude Code's status line connected: sessions started from now on show in Meters (settings.json backup kept)."
          : "Claude Code's status line disconnected: your own status line is back.",
        "ok",
        4500,
      );
    } catch (e) {
      ui.flash(e instanceof Error ? e.message : String(e));
    } finally {
      agentBusy = null;
    }
  }

  function loginAgent(p: Provider) {
    if (!p.login_cmd) return;
    if (!settings.terminalOpen) void settings.setTerminalOpen(true);
    terminal.create(p.login_cmd, true);
    ui.flash(`Log in to ${p.name} in the new terminal, then connect it here.`, "ok", 5000);
    onClose();
  }

  // quota-axi: installed on request, then one row per provider it knows.
  const q = $derived(meters.quota);
  let qInstallBusy = $state(false);
  let qNodeBusy = $state(false);
  let qError = $state<string | null>(null);
  // Also true when Settings was reopened while a job still runs.
  const qInstalling = $derived(qInstallBusy || !!q?.installing);
  const qNodeInstalling = $derived(qNodeBusy || !!q?.node_installing);
  $effect(() => {
    if (!qInstalling && !qNodeInstalling) return;
    // Reopened mid-way: nothing here waits for the job, so follow it
    // through the status until it ends.
    const t = setInterval(() => {
      if ((q?.installing && !qInstallBusy) || (q?.node_installing && !qNodeBusy)) void meters.loadQuota();
    }, 1000);
    return () => clearInterval(t);
  });

  async function quotaJob(job: "install" | "node") {
    if (job === "install") qInstallBusy = true;
    else qNodeBusy = true;
    qError = null;
    try {
      const v = await invoke<string>(job === "install" ? "quota_install" : "quota_install_node");
      await meters.loadQuota();
      if (job === "install") {
        await meters.loadQuotaAuth();
        ui.flash(`quota-axi ${v} installed: connect the agents you use below.`, "ok", 4500);
      } else {
        ui.flash(`Node.js ${v} installed: now install quota-axi.`, "ok", 4500);
      }
    } catch (e) {
      const msg = String(e);
      if (msg === "stopped") ui.flash("Install stopped.", "ok");
      else qError = msg;
      await meters.loadQuota();
    } finally {
      qInstallBusy = false;
      qNodeBusy = false;
    }
  }
  const quotaStop = (job: "install" | "node") => void invoke("quota_setup_stop", { job });

  async function quotaUninstall() {
    qError = null;
    try {
      await invoke("quota_uninstall");
      meters.quotaAuth = null;
      meters.quotaRows = [];
      await meters.loadQuota();
      ui.flash("quota-axi removed, with its cache and Keychain grants.", "ok", 4000);
    } catch (e) {
      qError = String(e);
    }
  }

  let showAll = $state(false);
  const AUTH_ORDER = { found: 0, keychain: 1, expired: 2, none: 3 };
  const AUTH_TEXT: Record<QuotaAuth["state"], string> = {
    found: "Login found",
    keychain: "Login in the macOS Keychain",
    expired: "Login expired: the agent renews it when you next use it",
    none: "Not set up on this computer",
  };
  // One row per provider (its default account); extra accounts' folders
  // are listed under Claude Code and Codex.
  const defaultAuth = $derived((meters.quotaAuth ?? []).filter((a) => !a.folder));
  const foldersOf = (id: string): string[] => (id === "claude" || id === "codex" ? settings.agentFolders[id] : []);
  const shown = (a: QuotaAuth) =>
    a.state !== "none" || settings.meterProviders.includes(a.id) || foldersOf(a.id).length > 0;
  const authRows = $derived.by(() => {
    const list = [...defaultAuth].sort((a, b) => AUTH_ORDER[a.state] - AUTH_ORDER[b.state]);
    return showAll ? list : list.filter(shown);
  });
  const hiddenCount = $derived(defaultAuth.filter((a) => !shown(a)).length);
  const anyKeychain = $derived((meters.quotaAuth ?? []).some((a) => a.state === "keychain"));

  // ---- extra accounts (Claude Code, Codex): one folder each -----------------
  let foundFolders = $state<Record<FolderAgent, string[]>>({ claude: [], codex: [] });
  let addingFor = $state<FolderAgent | null>(null);
  let addInput = $state("");
  let addBusy = $state(false);
  const FOLDER_TEXT: Record<QuotaAuth["state"], string> = {
    found: "Login found",
    keychain: "Login in the macOS Keychain",
    expired: "Login expired: log in again",
    none: "No login yet",
  };
  const folderAuth = (id: string, path: string) =>
    meters.quotaAuth?.find((x) => x.id === id && x.folder === path) ?? null;
  const suggested = (id: FolderAgent) => foundFolders[id].filter((f) => !settings.agentFolders[id].includes(f));

  function startAdd(id: FolderAgent) {
    addingFor = addingFor === id ? null : id;
    addInput = "";
  }

  async function addFolder(id: FolderAgent, input: string) {
    if (!input.trim()) return;
    addBusy = true;
    try {
      const path = await meters.addFolder(id, input);
      addingFor = null;
      addInput = "";
      const st = folderAuth(id, path)?.state;
      ui.flash(
        st === "found" || st === "keychain"
          ? `${homeShort(path)} added: its plan limits show in Meters.`
          : `${homeShort(path)} added. Press Log in next to it to sign in to that account.`,
        "ok",
        5000,
      );
    } catch (e) {
      ui.flash(String(e));
    } finally {
      addBusy = false;
    }
  }

  async function removeFolder(id: FolderAgent, path: string) {
    await meters.removeFolder(id, path);
    ui.flash(`${homeShort(path)} removed from Playdown. The folder and its login stay.`, "ok", 4000);
  }

  function loginFolder(id: FolderAgent, name: string, path: string) {
    const cmd = loginCommand(id, path);
    if (!cmd) return;
    if (!settings.terminalOpen) void settings.setTerminalOpen(true);
    terminal.create(cmd, true);
    ui.flash(`Log in to ${name} (${folderTag(path)}) in the new terminal, then press Check again in Settings.`, "ok", 6000);
    onClose();
  }

  async function connectQuota(a: QuotaAuth, on: boolean) {
    agentBusy = a.id;
    try {
      await meters.connectQuota(a.id, on);
      ui.flash(on ? `${a.name} connected: its plan limits show in Meters.` : `${a.name} disconnected.`, "ok", 3500);
    } catch (e) {
      ui.flash(e instanceof Error ? e.message : String(e));
    } finally {
      agentBusy = null;
    }
  }

  async function allowKeychain(a: QuotaAuth) {
    agentBusy = `kc:${a.id}:${a.folder ?? ""}`;
    try {
      const rows = await meters.allowKeychain(a.id, a.folder);
      const ok = rows.some((r) => r.status === "fresh");
      if (ok) {
        if (!settings.meterProviders.includes(a.id)) await meters.connectQuota(a.id, true);
        ui.flash(`Keychain access allowed: ${a.name}'s plan limits show in Meters.`, "ok", 5000);
      } else {
        const why = rows[0]?.error;
        ui.flash(why ? `${a.name}: ${humane(why)}.` : "Keychain access was not given.");
      }
    } catch (e) {
      ui.flash(String(e));
    } finally {
      agentBusy = null;
    }
  }

  // Companions attached to the bridge (playdown-remote and friends), polled
  // while their list is on screen so it reflects reality.
  type Client = {
    id: number;
    name: string;
    version: string;
    pid?: number;
    viewers: number;
    since: number;
  };
  let clients = $state<Client[]>([]);
  async function refreshClients() {
    try {
      clients = await invoke<Client[]>("bridge_clients");
    } catch {
      clients = [];
    }
  }
  let advancedOpen = $state(false);
  $effect(() => {
    if (tab !== "remote" || !settings.remoteAccess || !advancedOpen) return;
    void refreshClients();
    const t = setInterval(refreshClients, 2000);
    return () => clearInterval(t);
  });
  async function disconnectClient(id: number) {
    await invoke("bridge_disconnect", { id }).catch(() => {});
    setTimeout(refreshClients, 300);
  }
  function connectedFor(since: number): string {
    const s = Math.max(0, Math.floor(Date.now() / 1000 - since));
    if (s < 60) return `${s}s`;
    if (s < 3600) return `${Math.floor(s / 60)}m`;
    return `${Math.floor(s / 3600)}h ${Math.floor((s % 3600) / 60)}m`;
  }

  let pairOpen = $state(false);
  // What the running companion can do. One from before pairing has no list.
  const canPair = $derived(!!settings.companion?.features.includes("pairing"));
  const canHttps = $derived(!!settings.companion?.features.includes("https"));
  const canApps = $derived(!!settings.companion?.features.includes("apps"));
  // A companion that just (re)started says its HTTPS state and its devices
  // when asked. One that cannot pair never reads what is written to it.
  $effect(() => {
    if (tab === "remote" && canPair) void pairing.refresh();
  });
  // The link that changes on every start: in the way once a device is paired.
  let linkAsked = $state<boolean | null>(null);
  const linkOpen = $derived(linkAsked ?? pairing.devices.length === 0);
  let httpsBusy = $state(false);
  let httpsError = $state("");
  async function setHttps(v: boolean) {
    if (httpsBusy || v === settings.remoteHttps) return;
    httpsError = "";
    if (v && !settings.remoteHttpsAck) {
      const { confirm } = await import("@tauri-apps/plugin-dialog");
      const ok = await confirm(
        "This computer's Tailscale name will be listed in the public certificate log, for good. The address itself can only be opened from your own tailnet.",
        { title: "Turn on HTTPS?", kind: "warning", okLabel: "Turn on" },
      );
      if (!ok) return;
    }
    httpsBusy = true;
    try {
      await settings.setRemoteHttps(v);
    } catch (e) {
      httpsError = e instanceof Error ? e.message : String(e);
    } finally {
      httpsBusy = false;
    }
  }

  let qrTab = $state(0);
  // The address list can shrink while open (Wi-Fi drops): don't point past it.
  $effect(() => {
    if (qrTab >= (settings.companion?.urls.length ?? 0)) qrTab = 0;
  });
  let phoneError = $state("");
  // Known at open time so the install note shows BEFORE the user toggles.
  let companionInstalled = $state(true);
  $effect(() => {
    void invoke<boolean>("remote_companion_installed").then((v) => (companionInstalled = v));
  });
  function toggleRemote(v: boolean) {
    return async () => {
      phoneError = "";
      qrTab = 0;
      try {
        await settings.setRemoteAccess(v);
      } catch (e) {
        phoneError = String(e);
      }
    };
  }
  let rechecking = $state(false);
  async function recheckCompanion() {
    phoneError = "";
    rechecking = true;
    try {
      await settings.tryStartCompanion();
      companionInstalled = !settings.companionMissing;
    } catch (e) {
      phoneError = String(e);
    } finally {
      rechecking = false;
    }
  }

  // One click runs the companion's installer (see remote.rs); the command
  // stays shown underneath for anyone who would rather run it themselves.
  let installing = $state(false);
  let installNote = $state("");
  async function installCompanion() {
    installing = true;
    phoneError = "";
    installNote = "";
    try {
      installNote = await invoke<string>("remote_companion_install");
      companionInstalled = true;
      if (settings.remoteAccess) await recheckCompanion();
      ui.flash("playdown-remote is installed.", "ok", 3000);
    } catch (e) {
      phoneError = `Install failed: ${e}`;
    } finally {
      installing = false;
    }
  }
  // Update: asked only on a click (Playdown checks nothing on its own). The
  // same installer fetches the newest release; the restart that follows mints
  // a new token, so phones need the new QR.
  let companionUpdate = $state<{ latest: string; newer: boolean } | null>(null);
  let checkingUpdate = $state(false);
  let updating = $state(false);
  async function checkCompanionUpdate() {
    checkingUpdate = true;
    phoneError = "";
    try {
      companionUpdate = await invoke<{ latest: string; newer: boolean }>("remote_companion_check_update", {
        current: settings.companion?.version ?? null,
      });
      if (!companionUpdate.newer) ui.flash(`playdown-remote is up to date (v${companionUpdate.latest}).`, "ok", 3000);
    } catch (e) {
      phoneError = `Could not check for an update: ${e}`;
    } finally {
      checkingUpdate = false;
    }
  }
  async function updateCompanion() {
    updating = true;
    phoneError = "";
    try {
      // If the install fails, the running companion is untouched.
      await invoke<string>("remote_companion_install");
      try {
        await settings.tryStartCompanion(true); // start the new binary
      } catch (e) {
        // The old one is already stopped: offer "Start again", not a dead QR.
        settings.companion = null;
        settings.companionStopped = true;
        throw e;
      }
      companionUpdate = null;
      qrTab = 0;
      const v = settings.companion?.version;
      ui.flash(`playdown-remote updated${v ? ` to v${v}` : ""}. Scan the new QR on your phone.`, "ok", 4000);
    } catch (e) {
      phoneError = `Update failed: ${e}`;
    } finally {
      updating = false;
    }
  }
  const RELEASES = "https://github.com/z-alamsyah/playdown/releases/tag/v";
  $effect(() => {
    if (tab === "general") void appUpdate.loadVersion();
  });

  /** Which Copy button just copied (its label reads "Copied" briefly). */
  let copied = $state("");
  function copyFor(key: string, text: string) {
    void copyText(text);
    copied = key;
    setTimeout(() => copied === key && (copied = ""), 1600);
  }
  async function copyText(text: string) {
    try {
      const { writeText } = await import("@tauri-apps/plugin-clipboard-manager");
      await writeText(text);
    } catch {
      /* clipboard unavailable */
    }
  }

  let { onClose }: { onClose: () => void } = $props();

  let capturing = $state<Action | null>(null);

  function onCaptureKey(e: KeyboardEvent) {
    if (!capturing) return;
    e.preventDefault();
    e.stopPropagation();
    if (e.key === "Escape") {
      capturing = null;
      return;
    }
    const combo = eventToCombo(e);
    if (!combo) return; // lone modifier — keep waiting
    keymap.set(capturing, combo);
    capturing = null;
  }
</script>

<svelte:window onkeydown={capturing ? onCaptureKey : undefined} />

{#if pairOpen}
  <PairDevice onClose={() => (pairOpen = false)} />
{/if}

<div class="modal-backdrop" role="presentation" onclick={onClose}></div>
<div class="modal settings-modal" role="dialog" aria-modal="true">
  <div class="modal-header">
    <h2>Settings</h2>
    <button class="icon-btn" title="Close" onclick={onClose}>×</button>
  </div>

  <div class="settings-tabs" role="tablist">
    {#each TABS as t (t.id)}
      <button class:on={tab === t.id} role="tab" aria-selected={tab === t.id} onclick={() => (tab = t.id)}>
        {t.label}
      </button>
    {/each}
  </div>

  <div class="modal-body">
    {#if tab === "general"}
    <section>
      <h3>Appearance</h3>
      <div class="setting-row">
        <span>Theme</span>
        <div class="seg">
          <button class:on={settings.themeAuto} onclick={() => settings.setThemeAuto(true)}>Auto</button>
          <button class:on={!settings.themeAuto && settings.theme === "dark"} onclick={() => settings.setTheme("dark")}>🌙 Dark</button>
          <button class:on={!settings.themeAuto && settings.theme === "dim"} onclick={() => settings.setTheme("dim")}>🌗 Dimmed</button>
          <button class:on={!settings.themeAuto && settings.theme === "light"} onclick={() => settings.setTheme("light")}>☀️ Light</button>
        </div>
      </div>
      {#if settings.themeAuto}
        <p class="muted small">
          Follows the clock: dark 18:00-06:00, dimmed 06:01-10:00 and 15:01-17:59,
          light 10:01-15:00. Right now: <b>{settings.theme}</b>.
        </p>
      {/if}
      <div class="setting-row">
        <span>Title bar color</span>
        <div class="swatches">
          {#each titlebarColors as c (c)}
            <button
              class="swatch"
              class:on={settings.titlebarColor === c}
              style="--sw: {TITLEBAR_COLORS[c][0]}"
              title={c}
              aria-label={c}
              onclick={() => settings.setTitlebarColor(c)}
            ></button>
          {/each}
        </div>
      </div>
      <div class="setting-row">
        <span>Sidebar position</span>
        <div class="seg">
          <button class:on={settings.sidebarSide === "left"} onclick={() => settings.setSidebarSide("left")}>Left</button>
          <button class:on={settings.sidebarSide === "right"} onclick={() => settings.setSidebarSide("right")}>Right</button>
        </div>
      </div>
      <div class="setting-row">
        <span>Zoom</span>
        <div class="seg">
          <button onclick={zoomOut}>−</button>
          <button onclick={zoomReset}>{Math.round(settings.zoom * 100)}%</button>
          <button onclick={zoomIn}>+</button>
        </div>
      </div>
    </section>

    <section>
      <h3>Command line</h3>
      <div class="setting-row">
        <span>
          <code>playdown</code> command
          {#if cliPath}<span class="state-badge ok">Installed</span>{/if}
        </span>
        {#if cliPath}
          <button class="btn-secondary" class:busy={cliBusy} disabled={cliBusy} onclick={() => cliAction(false)}>
            {cliBusy ? "Removing…" : "Uninstall"}
          </button>
        {:else}
          <button class="btn-primary" class:busy={cliBusy} disabled={cliBusy} onclick={() => cliAction(true)}>
            {cliBusy ? "Installing…" : "Install"}
          </button>
        {/if}
      </div>
      {#if cliError}<p class="muted small phone-error">{cliError}</p>{/if}
      <p class="muted small">
        {#if cliPath}At <code>{cliPath}</code>: run <code>playdown .</code> in any folder from your terminal.
        {:else}Lets you run <code>playdown .</code> in any folder from your terminal.{/if}
      </p>
    </section>

    <section>
      <h3>Updates</h3>
      <div class="setting-row">
        <span>
          Playdown
          <span class="muted-inline">
            {appUpdate.version ? `v${appUpdate.version}` : ""}{appUpdate.installed
              ? ` · v${appUpdate.installed} installed`
              : appUpdate.found
                ? ` · v${appUpdate.found.latest} available`
                : ""}
          </span>
        </span>
        {#if appUpdate.installed}
          <button class="btn-primary" onclick={() => void appUpdate.restart()}>Restart to finish</button>
        {:else if appUpdate.found?.way === "install"}
          <button class="btn-primary" class:busy={appUpdate.installing} disabled={appUpdate.installing} onclick={() => void appUpdate.install()}>
            {appUpdate.installing ? "Updating…" : `Update to v${appUpdate.found.latest}`}
          </button>
        {:else if appUpdate.found?.way === "command"}
          <button class="btn-primary" onclick={() => copyFor("update", "playdown --update")}>
            {copied === "update" ? "Copied" : "Copy command"}
          </button>
        {:else if appUpdate.found}
          <button class="btn-primary" onclick={() => void openUrl(RELEASES + appUpdate.found?.latest)}>Open the download page</button>
        {:else}
          <button class="btn-secondary" class:busy={appUpdate.checking} disabled={appUpdate.checking} onclick={() => void appUpdate.check()}>
            {appUpdate.checking ? "Checking…" : "Check for update"}
          </button>
        {/if}
      </div>
      {#if appUpdate.error}<p class="muted small phone-error">{appUpdate.error}</p>{/if}
      <p class="muted small">
        {#if appUpdate.installed}Terminals and agents keep running until you restart.
        {:else if appUpdate.found?.way === "install"}Downloads the new version from GitHub. Your terminals keep running; a restart finishes it.
        {:else if appUpdate.found?.way === "command"}Run <code>playdown --update</code> in a terminal: it may ask for your password.
        {:else}Playdown asks GitHub only when you click.{/if}
      </p>
    </section>

    {/if}

    {#if tab === "terminal"}
    <section>
      <h3>Terminal &amp; agents</h3>
      <div class="setting-row">
        <span>Notify when a background agent needs input / finishes</span>
        <div class="seg">
          <button class:on={settings.agentNotifications} onclick={() => settings.setAgentNotifications(true)}>On</button>
          <button class:on={!settings.agentNotifications} onclick={() => settings.setAgentNotifications(false)}>Off</button>
        </div>
      </div>
      <div class="setting-row">
        <span>Show failed commands <span class="muted-inline">(zsh; new terminals)</span></span>
        <div class="seg">
          <button class:on={settings.shellIntegration} onclick={() => settings.setShellIntegration(true)}>On</button>
          <button class:on={!settings.shellIntegration} onclick={() => settings.setShellIntegration(false)}>Off</button>
        </div>
      </div>
      <div class="setting-row">
        <span>Agent command <span class="muted-inline">(“New agent terminal”)</span></span>
        <input
          class="setting-input"
          value={settings.agentCommand}
          onchange={(e) => settings.setAgentCommand((e.currentTarget as HTMLInputElement).value)}
          spellcheck="false"
        />
      </div>
    </section>

    <section>
      <h3>Meters</h3>
      <div class="setting-row">
        <span>CPU and memory in the status bar</span>
        <div class="seg">
          <button class:on={settings.metersChip} onclick={() => settings.setMetersChip(true)}>On</button>
          <button class:on={!settings.metersChip} onclick={() => settings.setMetersChip(false)}>Off</button>
        </div>
      </div>
      <p class="muted small">
        The rest (CPU and memory gauges, and the plan limits and terminals of the accounts connected below) is in
        the sidebar's Meters view. Read only while shown, never stored, never sent anywhere.
      </p>
    </section>

    <section>
      <h3>Agent accounts</h3>
      <p class="muted small">
        Plan limits in Meters come from quota-axi, an open-source tool (MIT) that knows how Claude Code, Codex, Cursor,
        GitHub Copilot, Z.AI and more report them. Playdown installs it in its own folder when you ask.
      </p>
      {#if q}
        <div class="setting-row">
          <span class="agent-who">
            <span>quota-axi{#if q.installed}<span class="state-badge ok">Installed</span>{/if}</span>
            <span class="muted small">{q.installed ? `v${q.installed}, in ~/.playdown/tools` : `v${q.version}, about 5 MB from npm`}</span>
          </span>
          {#if qInstalling}
            <span class="voice-job">
              <button class="btn-primary busy" disabled>Installing…</button>
              <button class="link-btn" onclick={() => quotaStop("install")}>Stop</button>
            </span>
          {:else if q.installed}
            <span class="voice-job">
              {#if q.installed !== q.version && q.node_ok}
                <button class="btn-primary" onclick={() => quotaJob("install")}>Update to {q.version}</button>
              {/if}
              <button class="btn-secondary" onclick={quotaUninstall}>Uninstall</button>
            </span>
          {:else if !q.node_ok}
            {#if qNodeInstalling}
              <span class="voice-job">
                <button class="btn-primary busy" disabled>Installing Node.js…</button>
                <button class="link-btn" onclick={() => quotaStop("node")}>Stop</button>
              </span>
            {:else}
              <button class="btn-primary" disabled={!q.brew} onclick={() => quotaJob("node")}>Install Node.js</button>
            {/if}
          {:else}
            <button class="btn-primary" onclick={() => quotaJob("install")}>Install</button>
          {/if}
        </div>
        {#if !q.installed}
          <p class="muted small">
            {#if qNodeInstalling}Homebrew is installing Node.js: this takes a few minutes.
            {:else if !q.node_ok}quota-axi runs on Node.js 22.19 or newer{q.node ? ` (the newest found here is ${q.node})` : ""}.
              {q.brew ? "Install Node.js uses Homebrew." : "Install it from nodejs.org, then reopen Settings."}
            {:else if qInstalling}npm is installing quota-axi.
            {:else}Install puts quota-axi {q.version} in ~/.playdown/tools; nothing in it runs at install time.{/if}
          </p>
        {/if}
        {#if qError}<p class="muted small phone-error">{qError}</p>{/if}
      {/if}

      {#if q?.installed}
        {#if !meters.quotaAuth}
          <p class="muted small">Looking for agent logins on this computer…</p>
        {/if}
        {#each authRows as a (a.id)}
          {@const on = settings.meterProviders.includes(a.id)}
          {@const busy = agentBusy === a.id}
          {@const kcBusy = agentBusy === `kc:${a.id}:`}
          <div class="setting-row">
            <span class="agent-who">
              <span>{a.name}{#if on}<span class="state-badge ok">Connected</span>{/if}</span>
              <span class="muted small">{AUTH_TEXT[a.state]}</span>
            </span>
            <span class="voice-job">
              {#if a.state === "keychain"}
                <button class="btn-secondary" class:busy={kcBusy} disabled={!!agentBusy} onclick={() => allowKeychain(a)}>
                  {kcBusy ? "Waiting for macOS…" : "Allow Keychain access"}
                </button>
              {/if}
              {#if on}
                <button class="btn-secondary" class:busy disabled={busy} onclick={() => connectQuota(a, false)}>Disconnect</button>
              {:else if a.state !== "none" || foldersOf(a.id).length}
                <button class="btn-primary" class:busy disabled={busy} onclick={() => connectQuota(a, true)}>Connect</button>
              {/if}
            </span>
          </div>
          {#if a.id === "claude" || a.id === "codex"}
            {@const id = a.id as FolderAgent}
            {#each settings.agentFolders[id] as path (path)}
              {@const fa = folderAuth(id, path)}
              {@const fkc = agentBusy === `kc:${id}:${path}`}
              <div class="setting-row acct-row">
                <span class="agent-who">
                  <span title={path}>{homeShort(path)}</span>
                  <span class="muted small">{fa ? FOLDER_TEXT[fa.state] : "Checking…"}</span>
                </span>
                <span class="voice-job">
                  {#if fa?.state === "keychain"}
                    <button class="btn-secondary" class:busy={fkc} disabled={!!agentBusy} onclick={() => allowKeychain(fa)}>
                      {fkc ? "Waiting for macOS…" : "Allow Keychain access"}
                    </button>
                  {:else if fa && (fa.state === "none" || fa.state === "expired")}
                    <button class="btn-primary" onclick={() => loginFolder(id, a.name, path)}>Log in</button>
                  {/if}
                  <button class="btn-secondary" onclick={() => removeFolder(id, path)}>Remove</button>
                </span>
              </div>
            {/each}
            {#if addingFor === id}
              <div class="setting-row acct-row">
                <span class="agent-who">
                  <span>Another {a.name} account</span>
                  <span class="muted small" title="A name makes that folder in your home folder; a path (~/… or /…) uses that folder as is.">
                    work → ~/{id === "claude" ? ".claude" : ".codex"}-work, or a folder path
                  </span>
                </span>
                <span class="voice-job">
                  <input
                    class="setting-input acct-input"
                    bind:value={addInput}
                    placeholder="work"
                    spellcheck="false"
                    onkeydown={(e) => {
                      if (e.key === "Enter") void addFolder(id, addInput);
                      if (e.key === "Escape") addingFor = null;
                    }}
                  />
                  <button class="btn-primary" class:busy={addBusy} disabled={addBusy || !addInput.trim()} onclick={() => addFolder(id, addInput)}>
                    Add
                  </button>
                </span>
              </div>
              {#each suggested(id) as path (path)}
                <div class="setting-row acct-row">
                  <span class="agent-who">
                    <span title={path}>{homeShort(path)}</span>
                    <span class="muted small">Found on this computer</span>
                  </span>
                  <button class="btn-secondary" disabled={addBusy} onclick={() => addFolder(id, path)}>Add</button>
                </div>
              {/each}
            {/if}
            <p class="muted small acct-add">
              <button class="link-btn" onclick={() => startAdd(id)}>
                {addingFor === id ? "Cancel" : `Add another ${a.name} account`}
              </button>
              {#if addingFor !== id && suggested(id).length}
                <span>· {suggested(id).length} found on this computer</span>
              {/if}
            </p>
          {/if}
        {/each}
        {#if meters.quotaAuth}
          <p class="muted small">
            {#if hiddenCount}
              <button class="link-btn" onclick={() => (showAll = !showAll)}>
                {showAll ? "Hide the ones not set up" : `Show all ${defaultAuth.length} providers`}
              </button>
              ·
            {/if}
            <button class="link-btn" onclick={() => meters.loadQuotaAuth()}>Check again</button>
          </p>
        {/if}
        {#if anyKeychain}
          <p class="muted small">
            Allow Keychain access lets quota-axi read that login from the macOS Keychain; macOS may ask first. If it
            does, <b>Always Allow</b> stops it asking again, but from then on lets any program read that login through
            macOS's <code>security</code> tool without asking; <b>Allow</b> asks again at every reading. Each Claude Code
            account has its own Keychain item, so each asks once. The default Claude Code account does not need this:
            its status line below gives the same plan limits without the Keychain.
          </p>
        {/if}
      {/if}
      <p class="muted small">
        What quota-axi does: it reads your agents' own logins on this computer and asks each provider's own usage
        endpoint with them. Playdown gets only the result (what is left, reset times, plan and account), keeps it in
        memory and sends nothing anywhere. It reads only the providers you connect, every few minutes while Meters is
        shown, and never logs in or renews a login. Logins kept only in environment variables (API keys in a shell
        profile) are not seen from Playdown.
      </p>
    </section>

    <section>
      <h3>Claude Code status line</h3>
      <p class="muted small">
        Context and cost per terminal in Meters, plus Claude Code's plan limits without quota-axi or the Keychain.
      </p>
      {#if !meters.providers}
        <p class="muted small">Checking Claude Code…</p>
      {:else if !claude}
        <p class="muted small">Claude Code was not found on this computer.</p>
      {:else}
        {@const busy = agentBusy === "line"}
        <div class="setting-row">
          <span class="agent-who">
            <span>{claude.name}{#if claude.connected}<span class="state-badge ok">Connected</span>{/if}</span>
            {#if agentWho(claude)}<span class="muted small" title={agentWho(claude)}>{agentWho(claude)}</span>{/if}
          </span>
          {#if claude.connected}
            <button class="btn-secondary" class:busy disabled={busy} onclick={() => connectStatusLine(claude, false)}>
              {busy ? "Disconnecting…" : "Disconnect"}
            </button>
          {:else if claude.logged_in === false}
            <button class="btn-primary" onclick={() => loginAgent(claude)}>Log in</button>
          {:else}
            <button class="btn-primary" class:busy disabled={busy || meters.providersBusy} onclick={() => connectStatusLine(claude, true)}>
              {busy ? "Connecting…" : "Connect"}
            </button>
          {/if}
        </div>
      {/if}
      <p class="muted small">
        Connect adds Playdown's meter in front of your status line in <code>~/.claude/settings.json</code> (a backup is
        kept; Disconnect puts it back).
        <button class="link-btn" class:busy={meters.providersBusy} disabled={meters.providersBusy} onclick={() => meters.loadProviders()}>
          {meters.providersBusy ? "Checking…" : "Check again"}
        </button>
      </p>
    </section>

    <section>
      <h3>Voice input <span class="muted-inline">(beta)</span></h3>
      {#if !IS_MAC_UI}
        <p class="muted small">macOS only for now.</p>
      {:else}
        <div class="setting-row">
          <span>Hold right Option to talk</span>
          <div class="seg">
            <button
              class:on={settings.voiceEnabled}
              disabled={!voiceInfo?.cli || !voiceInfo.models.length}
              onclick={enableVoice}>On</button
            >
            <button class:on={!settings.voiceEnabled} onclick={() => settings.setVoice({ enabled: false })}>Off</button>
          </div>
        </div>
        {#if voiceInfo}
          <div class="setting-row">
            <span>whisper.cpp {#if voiceInfo.cli}<span class="state-badge ok">Installed</span>{/if}</span>
            {#if voiceInfo.cli}
              <code class="voice-path" title={voiceInfo.cli}>{voiceInfo.cli}</code>
            {:else if voiceInstalling}
              <span class="voice-job">
                <button class="btn-primary busy" disabled>Installing…</button>
                <button class="link-btn" onclick={() => stopJob("install")}>Stop</button>
              </span>
            {:else}
              <button class="btn-primary" disabled={!voiceInfo.brew} onclick={installCli}>Install</button>
            {/if}
          </div>
          {#if !voiceInfo.cli}
            <p class="muted small">
              {#if voiceInstalling}Homebrew is installing whisper.cpp: this takes a few minutes.
              {:else if voiceInfo.brew}The speech-to-text engine, installed with Homebrew. It runs on this Mac only.
              {:else}Needs Homebrew: install it from brew.sh, then press Refresh below.{/if}
            </p>
          {/if}
          {#if voiceError.install}<p class="muted small phone-error">{voiceError.install}</p>{/if}
          <div class="setting-row">
            <span>Model</span>
            {#if voiceInfo.models.length}
              <select
                class="setting-input"
                value={settings.voiceModel}
                onchange={(e) => settings.setVoice({ model: (e.currentTarget as HTMLSelectElement).value })}
              >
                {#if !voiceInfo.models.includes(settings.voiceModel)}<option value="">Choose…</option>{/if}
                {#each voiceInfo.models as m (m)}<option value={m}>{m}</option>{/each}
              </select>
            {:else if voiceDownloading}
              <span class="voice-job">
                <span class="muted small">{mb(progress?.done ?? 0)} / {mb(progress?.total ?? 574_041_195)} MB</span>
                <button class="link-btn" onclick={() => stopJob("download")}>Stop</button>
              </span>
            {:else}
              <button class="btn-primary" onclick={downloadModel}>Download (574 MB)</button>
            {/if}
          </div>
          {#if voiceDownloading}
            <div class="dl-bar" title="Downloading the model">
              <span style="width: {progress ? Math.min(100, (progress.done / progress.total) * 100) : 0}%"></span>
            </div>
            <p class="muted small">Checked against its published checksum when done, then ready to use.</p>
          {:else if !voiceInfo.models.length}
            <p class="muted small">
              Whisper large-v3 turbo, the recommended model, into <code>{voiceInfo.models_dir}</code>. Downloaded once;
              voice input then works offline.
            </p>
          {:else if !voiceInfo.models.includes(TURBO)}
            <p class="muted small">
              <button class="link-btn" onclick={downloadModel}>Get the recommended model</button> (574 MB, more accurate).
            </p>
          {/if}
          {#if voiceError.download}<p class="muted small phone-error">{voiceError.download}</p>{/if}
          <div class="setting-row">
            <span>Language</span>
            <div class="seg">
              {#each LANGS as [code, name] (code)}
                <button class:on={settings.voiceLang === code} onclick={() => settings.setVoice({ lang: code })}>{name}</button>
              {/each}
            </div>
          </div>
          <div class="setting-row">
            <span class="muted-inline">Installed something? Check again.</span>
            <button class="btn-secondary" onclick={loadVoice}>Refresh</button>
          </div>
        {/if}
        <p class="muted small">
          Or tap right Option to start and tap again to stop; Esc cancels. A shortcut set under Shortcuts >
          Voice input works the same way. The text goes where the cursor was, or
          into the terminal, and is never sent with Enter. Audio stays on this Mac: one whisper-cli run per clip,
          nothing kept. A fixed language skips detection and is about twice as fast.
        </p>
      {/if}
    </section>
    {/if}

    {#if tab === "remote"}
    <section>
      <h3>Remote access</h3>
      <div class="setting-row">
        <span>Remote access <span class="muted-inline">(phone · Telegram · companions)</span></span>
        <div class="seg">
          <button class:on={settings.remoteAccess} onclick={toggleRemote(true)}>On</button>
          <button class:on={!settings.remoteAccess} onclick={toggleRemote(false)}>Off</button>
        </div>
      </div>
      {#if phoneError}
        <p class="muted small phone-error">{phoneError}</p>
      {/if}
      {#if (!settings.remoteAccess && !companionInstalled) || (settings.remoteAccess && settings.companionMissing)}
        <p class="muted small">
          {settings.remoteAccess ? "Bridge is on. For phone access" : "Phone access needs"} the
          <a href="https://github.com/z-alamsyah/playdown-remote" target="_blank" rel="noreferrer">playdown-remote</a>
          companion.
        </p>
        <div class="setting-row">
          <span class="muted-inline">
            {installing ? "Downloading the latest release from GitHub…" : "Downloads its latest release from GitHub (no sudo)."}
          </span>
          <button class="btn-primary" class:busy={installing} disabled={installing} onclick={installCompanion}>
            {installing ? "Installing…" : "Install playdown-remote"}
          </button>
        </div>
        <p class="muted small qr-url">
          Or run it yourself: <code>{INSTALL_CMD}</code>
          <button class="btn-secondary" onclick={() => copyFor("cmd", INSTALL_CMD)}>{copied === "cmd" ? "Copied" : "Copy"}</button>
          {#if settings.remoteAccess}
            <button class="btn-secondary" class:busy={rechecking} disabled={rechecking} onclick={recheckCompanion}>
              {rechecking ? "Checking…" : "Check again"}
            </button>
          {/if}
        </p>
      {/if}
      {#if installNote && companionInstalled}
        <p class="muted small"><span class="state-badge ok">Installed</span> {installNote.replace(/^Installed\s*/, "")}</p>
      {/if}
      {#if settings.remoteAccess && settings.companionStopped}
        <p class="muted small">
          The phone companion stopped (disconnected or exited), so its QR no longer works.
        </p>
        <p class="muted small qr-url">
          <button class="btn-secondary" class:busy={rechecking} disabled={rechecking} onclick={recheckCompanion}>
            {rechecking ? "Starting…" : "Start again"}
          </button>
        </p>
      {/if}
      {#if settings.remoteAccess && settings.companion}
        <div class="setting-row">
          <span>
            playdown-remote
            <span class="muted-inline">
              {settings.companion.version ? `v${settings.companion.version}` : "version unknown"}{companionUpdate?.newer
                ? ` · v${companionUpdate.latest} available`
                : ""}
            </span>
          </span>
          {#if companionUpdate?.newer}
            <button class="btn-primary" class:busy={updating} disabled={updating} onclick={updateCompanion}>
              {updating ? "Updating…" : `Update to v${companionUpdate.latest}`}
            </button>
          {:else}
            <button class="btn-secondary" class:busy={checkingUpdate} disabled={checkingUpdate} onclick={checkCompanionUpdate}>
              {checkingUpdate ? "Checking…" : "Check for update"}
            </button>
          {/if}
        </div>
        {#if companionUpdate?.newer}
          <p class="muted small">
            Updating restarts the companion. Paired devices come back by themselves; the one-time link changes.
          </p>
        {/if}
      {/if}
    </section>

    {#if settings.remoteAccess && settings.companion}
    <section>
      <div class="section-head">
        <h3>Devices</h3>
        {#if canPair}
          <button class="btn-primary" onclick={() => (pairOpen = true)}>Pair a device…</button>
        {/if}
      </div>
      {#if !canPair}
        <p class="muted small">This playdown-remote cannot pair devices yet: update it above.</p>
      {:else}
        <p class="muted small">
          A paired phone or tablet opens this computer without a new link: a browser on the HTTPS
          address, the Playdown app over Tailscale or Wi-Fi. It stays paired, also after a restart of
          this computer, until you remove it here.
        </p>
        {#if canHttps}
          <div class="setting-row">
            <span>HTTPS via Tailscale <span class="muted-inline">(what a browser is paired on)</span></span>
            <div class="seg">
              <button class:on={settings.remoteHttps} disabled={httpsBusy} onclick={() => setHttps(true)}>On</button>
              <button class:on={!settings.remoteHttps} disabled={httpsBusy} onclick={() => setHttps(false)}>Off</button>
            </div>
          </div>
          {#if httpsError}
            <p class="muted small phone-error">{httpsError}</p>
          {/if}
          {#if !settings.remoteHttps}
            <p class="muted small">
              One address that works at home and away. Needs Tailscale on this computer and on the
              phone.
            </p>
          {:else if pairing.https?.state === "ready" && pairing.https.url}
            {@const url = pairing.https.url}
            <p class="muted small qr-url">
              <code>{url}</code>
              <button class="btn-secondary" onclick={() => copyFor("https", url)}>{copied === "https" ? "Copied" : "Copy"}</button>
            </p>
            <p class="muted small">
              On the phone, Tailscale must be on, with "Use Tailscale DNS settings" enabled. The address
              stays set up when Playdown is closed, and is removed when this or Remote access is turned
              off.
            </p>
          {:else if pairing.https?.state === "error"}
            <p class="muted small phone-error">{pairing.https.error}</p>
            {#if pairing.https.hint}<p class="muted small">{pairing.https.hint}</p>{/if}
          {:else}
            <p class="muted small">Setting up the address…</p>
          {/if}
        {/if}
        <div class="section-head dev-paired">
          <h3>Paired</h3>
        </div>
        <PairedDevices canSetAccess={canApps} />
      {/if}
      <details class="setting-more" open={linkOpen}>
        <summary
          onclick={(e) => {
            e.preventDefault();
            linkAsked = !linkOpen;
          }}
        >
          One-time link and QR code <span class="muted-inline">(without pairing)</span>
        </summary>
        <div class="setting-row">
          <span class="muted-inline">Scan from your phone</span>
          <div class="seg">
            {#each settings.companion.urls as u, i (u.url)}
              <button class:on={qrTab === i} onclick={() => (qrTab = i)}>
                {u.kind === "tailscale" ? "Tailscale" : "Wi-Fi"}
              </button>
            {/each}
          </div>
        </div>
        {#if settings.companion.urls[qrTab]}
          {@const cur = settings.companion.urls[qrTab]}
          {#if cur.qr}<pre class="qr">{cur.qr}</pre>{/if}
          <p class="muted small qr-url">
            <code>{cur.url}</code>
            <button class="btn-secondary" onclick={() => copyFor("url", cur.url)}>{copied === "url" ? "Copied" : "Copy"}</button>
          </p>
          <p class="muted small">
            {cur.kind === "tailscale"
              ? "Works from anywhere — both devices on Tailscale."
              : "Phone must be on the same Wi-Fi."} New link on every start.
          </p>
        {/if}
      </details>
    </section>
    {/if}

    {#if settings.remoteAccess}
    <section>
      <details class="setting-more" bind:open={advancedOpen}>
        <summary>Advanced</summary>
        {#if settings.companion}
          <div class="setting-row">
            <span>Companion arguments <span class="muted-inline">(optional, e.g. --telegram …)</span></span>
            <input
              class="setting-input"
              value={settings.remoteArgs}
              onchange={(e) => settings.setRemoteArgs((e.currentTarget as HTMLInputElement).value)}
              placeholder="--view-only"
              spellcheck="false"
            />
          </div>
        {/if}
        <div class="section-head">
          <h3>Connected</h3>
          <button class="link-btn" onclick={refreshClients}>refresh</button>
        </div>
        {#if clients.length === 0}
          <p class="muted small">Nothing attached to the bridge right now.</p>
        {:else}
          {#each clients as c (c.id)}
            <div class="setting-row client-row">
              <span>
                <b>{c.name}</b>
                <span class="muted-inline">
                  {[
                    c.version ? `v${c.version}` : null,
                    `${c.viewers} device${c.viewers === 1 ? "" : "s"}`,
                    `up ${connectedFor(c.since)}`,
                    c.pid ? `pid ${c.pid}` : null,
                  ]
                    .filter(Boolean)
                    .join(" · ")}
                </span>
              </span>
              <button class="btn-secondary" onclick={() => disconnectClient(c.id)}>Disconnect</button>
            </div>
          {/each}
          <p class="muted small">
            Disconnecting tells the companion to stop, so it exits instead of
            reconnecting — no process left behind.
          </p>
        {/if}
        {#if settings.bridgeSocket}
          <p class="muted small">Bridge socket: <code>{settings.bridgeSocket}</code> — protocol in <code>BRIDGE_PROTOCOL.md</code></p>
        {/if}
      </details>
    </section>
    {/if}
    {/if}

    {#if tab === "general"}
    <section>
      <h3>JSON</h3>
      <div class="setting-row">
        <span>Sort keys on format / minify</span>
        <div class="seg">
          <button class:on={settings.jsonSortKeys} onclick={() => settings.setJsonSortKeys(true)}>On</button>
          <button class:on={!settings.jsonSortKeys} onclick={() => settings.setJsonSortKeys(false)}>Off</button>
        </div>
      </div>
    </section>

    {/if}

    {#if tab === "shortcuts"}
    <section>
      <div class="section-head">
        <h3>Shortcuts</h3>
        <button class="link-btn" onclick={() => keymap.resetAll()}>reset all</button>
      </div>
      <div class="shortcut-list">
        {#each ACTIONS as a (a.id)}
          <div class="shortcut-row">
            <span class="sc-label">{a.label}</span>
            <button
              class="sc-key"
              class:capturing={capturing === a.id}
              onclick={() => (capturing = a.id)}
            >
              {capturing === a.id ? "Press keys…" : prettyCombo(keymap.combo(a.id)) || "not set"}
            </button>
          </div>
        {/each}
      </div>
      <p class="muted small">Click a shortcut, then press the new combo. Esc cancels.</p>
    </section>
    {/if}
  </div>
</div>
