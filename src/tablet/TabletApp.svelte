<script lang="ts">
  // The app's screens: Computers (home) → Add (scan or type) → Pairing → back
  // home → Workspace. In a plain browser (development, tests) there is no Rust
  // core to pair with, so a small address + token form stands in for them.
  import { onMount, untrack } from "svelte";
  import { invoke, Channel } from "@real-tauri/core";
  import Workspace from "./Workspace.svelte";
  import Settings from "./Settings.svelte";
  import { settings } from "../lib/stores/settings.svelte";
  import { listen } from "@real-tauri/event";
  import { link } from "../remote/link.svelte";
  import { recentFolders, rememberFolder, folderName, seenProjects, rememberSeen, forgetSeen, type Project } from "./project";
  import { pushLayer, unwind } from "./nav";
  import { pullRefresh } from "./pull";
  import { parsePairLink, parseAddrs, pairErrorText } from "./paircode";
  import Icon from "./Icon.svelte";

  interface Addr {
    addr: string;
    kind: string;
  }
  interface Computer {
    id: string;
    name: string;
    addrs: Addr[];
    access: string;
    added: number;
  }

  const inApp = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

  type Screen = "home" | "add" | "pair" | "projects" | "workspace";
  let screen = $state<Screen>("home");
  let computers = $state<Computer[]>([]);
  let computer = $state<Computer | null>(null);
  let current = $state<Project | null>(null);

  async function refresh() {
    if (inApp) computers = await invoke<Computer[]>("computers_list").catch(() => []);
  }
  // The computer's `hello` says what this device may do right now (Settings
  // there can switch it between full and look-only): the list shows it.
  $effect(() => link.on("hello", () => void refresh()));
  // The status and navigation bars take the page's colours.
  $effect(() => {
    const t = settings.theme;
    if (!inApp) return;
    setTimeout(() => {
      const bg = getComputedStyle(document.documentElement).getPropertyValue("--bg").trim();
      if (/^#[0-9a-f]{6}$/i.test(bg)) void invoke("system_bars", { color: bg, light: t === "light" }).catch(() => {});
    }, 50);
  });

  let settingsOpen = $state(false);
  let releaseSettings: (() => void) | undefined;
  function openSettings() {
    if (settingsOpen) return;
    settingsOpen = true;
    releaseSettings = pushLayer(() => {
      releaseSettings = undefined;
      settingsOpen = false;
    });
  }
  function closeSettings() {
    if (releaseSettings) {
      const r = releaseSettings;
      releaseSettings = undefined;
      settingsOpen = false;
      r();
    } else settingsOpen = false;
  }
  onMount(() => {
    // The theme applies to every screen, not just the workspace.
    void settings.load();
    void refresh();
  });

  // ---- a tapped notification: go to that computer's project ----
  interface OpenReq {
    computer: string;
    ws: string;
    session: string;
  }
  let want = $state<OpenReq | null>(null);
  function handleOpen(r: OpenReq | null) {
    if (!r?.computer) return;
    closeSettings();
    if (computer && computer.id !== r.computer && screen !== "home") {
      // Another computer's editor state must not leak into this one.
      sessionStorage.setItem("pd-open", JSON.stringify(r));
      link.disconnect();
      location.reload();
      return;
    }
    const c = computers.find((x) => x.id === r.computer);
    if (!c) return;
    if (!computer || computer.id !== c.id || link.state !== "up") open(c);
    want = r;
    setTimeout(() => (want = want === r ? null : want), 15000);
  }
  onMount(() => {
    if (!inApp) return;
    let off: (() => void) | undefined;
    void (async () => {
      await refresh();
      const stashed = sessionStorage.getItem("pd-open");
      sessionStorage.removeItem("pd-open");
      handleOpen(stashed ? JSON.parse(stashed) : await invoke<OpenReq | null>("open_request_take"));
      off = await listen<OpenReq>("notify-open", (e) => {
        void invoke("open_request_take");
        handleOpen(e.payload);
      });
    })();
    return () => off?.();
  });
  $effect(() => {
    if (!want || !computer || computer.id !== want.computer || link.state !== "up") return;
    const w = link.workspaces.find((x) => x.ws === want!.ws);
    if (!w) return;
    const session = want.session || undefined;
    want = null;
    untrack(() => openProject({ name: w.name, root: w.root, ws: w.ws, session }));
  });

  // ---- computer → its projects → a project ----
  let recent = $state<string[]>([]);
  let folderText = $state("");

  function open(c: Computer) {
    link.connectComputer(c.id);
    computer = c;
    recent = recentFolders(c.id);
    screen = "projects";
    pushLayer(leave);
  }

  function openProject(p: Project) {
    if (!p.ws && computer) recent = rememberFolder(computer.id, p.root);
    current = p;
    screen = "workspace";
    pushLayer(toProjects);
  }

  // Projects seen open on this computer are remembered, so a closed one can be
  // opened again from here.
  let seen = $state<{ root: string; name: string }[]>([]);
  $effect(() => {
    const ws = link.workspaces;
    const c = computer;
    if (!c) return;
    untrack(() => {
      rememberSeen(c.id, ws.map((w) => ({ root: w.root, name: w.name })));
      seen = seenProjects(c.id);
    });
  });
  /** Closed on the computer: seen before or typed before, and not open now. */
  const closed = $derived.by(() => {
    const open = new Set(link.workspaces.map((w) => w.root));
    const out = new Map<string, string>();
    for (const p of seen) if (!open.has(p.root)) out.set(p.root, p.name);
    for (const r of recent) if (!open.has(r) && !out.has(r)) out.set(r, folderName(r));
    return [...out.entries()].map(([root, name]) => ({ root, name }));
  });

  // Ask the computer to open a folder as a new Playdown window (a project with
  // its own terminals), then go into it once the computer reports it.
  let opening = $state<string | null>(null);
  let openErr = $state("");
  async function openOnComputer(root: string) {
    if (opening) return;
    opening = root;
    openErr = "";
    try {
      const r = await link.rpc<{ ws: string }>("workspace_open", { path: root });
      if (computer) recent = rememberFolder(computer.id, root);
      const t0 = Date.now();
      while (Date.now() - t0 < 15000) {
        const w = link.workspaces.find((x) => x.ws === r.ws && x.root);
        if (w) {
          folderText = "";
          openProject({ name: w.name || folderName(w.root), root: w.root, ws: w.ws });
          return;
        }
        await new Promise((res) => setTimeout(res, 250));
      }
      openErr = "The computer opened a window but has not reported its folder yet. It will appear above when it does.";
    } catch (e) {
      const m = String(e).replace(/^Error: /, "");
      openErr = m === "no such folder" ? `There is no folder ${root} on ${computer?.name ?? "the computer"}.` : m;
    } finally {
      opening = null;
    }
  }

  function openTyped() {
    const root = folderText.trim();
    if (!root) return;
    void openOnComputer(root);
  }
  function browseTyped() {
    const root = folderText.trim();
    if (root) openProject({ name: folderName(root), root });
  }
  function dropRecent(root: string) {
    if (!computer) return;
    forgetSeen(computer.id, root);
    seen = seenProjects(computer.id);
    recent = recentFolders(computer.id);
  }

  /** Back to the projects of the computer (the link stays up). */
  function toProjects() {
    screen = "projects";
  }
  /** Back arrow in the UI = the Back key. */
  const back = () => history.back();

  // The desktop UI's singletons (editor state) belong to one computer, so
  // leaving a computer starts clean; switching projects within it does not.
  function leave() {
    unwind();
    link.disconnect();
    location.reload();
  }

  async function forget(c: Computer) {
    if (!window.confirm(`Forget “${c.name}”? You'll have to pair again to use it.`)) return;
    await invoke("computer_forget", { id: c.id });
    await refresh();
  }

  function goAdd() {
    screen = "add";
    pushLayer(() => {
      // Back from the pairing screen also abandons the attempt.
      if (screen === "pair") {
        cancelled = true;
        void invoke("computer_pair_cancel").catch(() => {});
      }
      screen = "home";
    });
  }

  // ---- add: scan or type ----
  let manualOpen = $state(false);
  let addrText = $state("");
  let codeText = $state("");
  let deviceName = $state(
    localStorage.getItem("pd-device-name") ?? (/Android [\d.]+; ([^)]+?)(?: Build|\))/.exec(navigator.userAgent)?.[1] ?? "Android tablet"),
  );
  let scanNote = $state("");

  /** A plugin error can be a string, an Error or a plain object. */
  const errText = (e: unknown): string =>
    typeof e === "string" ? e : e instanceof Error ? e.message : (() => { try { return JSON.stringify(e); } catch { return String(e); } })();

  // The camera runs behind the page (`windowed`), so the page draws its own
  // frame and a close button; Android's Back key closes the scanner too.
  let scanning = $state(false);
  async function scan() {
    scanNote = "";
    let m: typeof import("@tauri-apps/plugin-barcode-scanner");
    try {
      m = await import("@tauri-apps/plugin-barcode-scanner");
      let perm = await m.checkPermissions();
      if (perm !== "granted") perm = await m.requestPermissions();
      if (perm !== "granted") {
        scanNote = "Camera permission was not given. You can enter the code manually instead.";
        return;
      }
    } catch (e) {
      scanNote = `Couldn't open the camera (${String(e)}). You can enter the code manually instead.`;
      return;
    }
    let closed = false;
    const release = pushLayer(() => {
      closed = true;
      void m.cancel().catch(() => {});
    });
    scanning = true;
    document.documentElement.classList.add("pd-scanning");
    let content: string | null = null;
    try {
      content = (await m.scan({ windowed: true, formats: [m.Format.QRCode] })).content;
    } catch (e) {
      const msg = errText(e);
      if (!/cancel/i.test(msg)) {
        scanNote = `Couldn't scan (${msg}). You can enter the code manually instead.`;
        // The plugin leaves the camera on when a scan fails: turn it off.
        void m.cancel().catch(() => {});
      }
    } finally {
      scanning = false;
      document.documentElement.classList.remove("pd-scanning");
      if (!closed) release();
    }
    if (content == null) return;
    const link = parsePairLink(content);
    if (!link) {
      scanNote = "That QR code isn't a Playdown pairing code. On the computer: Settings ▸ Remote ▸ Pair a device.";
      return;
    }
    void startPair(link.addrs, link.code);
  }

  function manual() {
    const addrs = parseAddrs(addrText);
    if (!addrs.length || !codeText.trim()) return;
    void startPair(addrs, codeText.trim());
  }

  // ---- pairing ----
  type Stage =
    | { s: "connecting"; addrs: string[] }
    | { s: "waiting"; confirm: string; computerName: string; kind: string; addr: string }
    | { s: "done"; computer: Computer }
    | { s: "error"; text: string };
  let stage = $state<Stage>({ s: "connecting", addrs: [] });
  let last = $state<{ addrs: string[]; code: string } | null>(null);
  let cancelled = false;

  async function startPair(addrs: string[], code: string) {
    last = { addrs, code };
    cancelled = false;
    localStorage.setItem("pd-device-name", deviceName);
    stage = { s: "connecting", addrs };
    screen = "pair";
    const ch = new Channel<Record<string, any>>();
    ch.onmessage = (m) => {
      if (m.stage === "waiting") stage = { s: "waiting", confirm: m.confirm, computerName: m.computerName, kind: m.kind, addr: m.addr };
    };
    try {
      const c = await invoke<Computer>("computer_pair", { addrs, code, deviceName, onEvent: ch });
      await refresh();
      stage = { s: "done", computer: c };
    } catch (e) {
      if (cancelled) return; // the user pressed Cancel: already on the Add screen
      stage = { s: "error", text: pairErrorText(String(e)) };
    }
  }

  async function cancelPair() {
    cancelled = true;
    stage = { s: "error", text: "Cancelled." };
    await invoke("computer_pair_cancel").catch(() => {});
    screen = "add";
  }

  const digits = (s: string) => (s.length === 6 ? `${s.slice(0, 3)} ${s.slice(3)}` : s);
  const kindLabel = (k: string) => (k === "tailscale" ? "Tailscale" : "Wi‑Fi");

  // ---- browser development: address + token ----
  const q = new URLSearchParams(location.search);
  let devAddr = $state(q.get("addr") ?? "");
  let devToken = $state(q.get("token") ?? "");
  let devRoot = $state(q.get("root") ?? "");
  onMount(() => {
    if (!inApp && devAddr && devToken) devGo();
  });
  function devGo() {
    link.connect(devAddr, devToken);
    computer = { id: `dev:${devAddr}`, name: devAddr, addrs: [], access: "full", added: 0 };
    if (devRoot) openProject({ name: folderName(devRoot), root: devRoot });
    else screen = "projects";
  }
</script>

{#if scanning}
  <div class="scan-ui md" role="dialog" aria-label="Scan the QR code">
    <div class="md-topbar scan-top">
      <button class="md-icon-btn lead" onclick={() => history.back()} aria-label="Close the scanner" title="Close"><Icon name="close" /></button>
      <h1 class="md-title">Scan the QR code</h1>
    </div>
    <div class="scan-frame"></div>
    <p class="scan-hint">On the computer: Playdown ▸ Settings ▸ Remote ▸ <b>Pair a device…</b> ▸ <b>In the Playdown app</b></p>
  </div>
{/if}
{#if settingsOpen}<Settings onClose={closeSettings} />{/if}
{#if screen === "workspace" && current && computer}
  <Workspace title={computer.name} project={current} onLeave={back} onSwitch={(p) => (current = p)} onSettings={openSettings} />
  {#if link.state === "refused" && link.error === "revoked"}
    <div class="md md-scrim">
      <div class="md-dialog" role="alertdialog" aria-label="Removed from {computer.name}">
        <h2>Removed from {computer.name}</h2>
        <p class="md-body">That computer no longer lists this device. Pair again from Settings ▸ Remote ▸ Pair a device.</p>
        <div class="md-actions">
          <button class="md-btn text md-state" onclick={leave}>Back to computers</button>
        </div>
      </div>
    </div>
  {/if}
{:else if !inApp && screen === "home"}
  <div class="md page narrow">
    <div class="md-topbar"><h1 class="md-title">Playdown <small>(browser test mode)</small></h1></div>
    <div class="body">
      <p class="md-body">The app pairs through its Rust core; in a browser, connect with an address and the per-run token.</p>
      <label class="md-field"><input bind:value={devAddr} placeholder="127.0.0.1:7433" autocapitalize="off" /><span>Address</span></label>
      <label class="md-field"><input bind:value={devToken} type="password" autocapitalize="off" /><span>Token</span></label>
      <label class="md-field"><input bind:value={devRoot} placeholder="/Users/me/project" autocapitalize="off" /><span>Project folder</span></label>
      <button class="md-btn filled md-state" disabled={!devAddr || !devToken} onclick={devGo}>Connect</button>
    </div>
  </div>
{:else if screen === "home"}
  <div class="md page home">
    <div class="md-topbar">
      <h1 class="md-title t-only">Computers</h1>
      <span class="grow p-only"></span>
      <button class="md-icon-btn" onclick={openSettings} aria-label="Settings" title="Settings"><Icon name="settings" /></button>
    </div>
    <h1 class="md-headline p-only">Computers</h1>
    <div class="body">
      {#if computers.length === 0}
        <div class="empty">
          <span class="md-avatar big"><Icon name="laptop" size={32} /></span>
          <p class="md-item-title">No computers yet</p>
          <p class="md-body">On the computer open Playdown ▸ Settings ▸ Remote and choose “Pair a device…”, then “In the Playdown app”, then scan its QR code here.</p>
        </div>
      {:else}
        <div class="grid">
          {#each computers as c (c.id)}
            <div class="md-card comp">
              <div class="row">
                <span class="md-avatar"><Icon name="laptop" /></span>
                <div class="meta">
                  <h2 class="md-item-title">{c.name}</h2>
                  <div class="chips">
                    {#each c.addrs as a (a.addr)}<span class="md-chip"><Icon name={a.kind === "tailscale" ? "lock" : "wifi"} />{kindLabel(a.kind)}</span>{/each}
                    <span class="md-chip"><Icon name={c.access === "view" ? "visibility" : "edit"} />{c.access === "view" ? "View only" : "Full access"}</span>
                  </div>
                </div>
              </div>
              <div class="actions">
                <button class="md-btn text md-state" onclick={() => forget(c)}>Forget</button>
                <button class="md-btn filled md-state" onclick={() => open(c)}>Open</button>
              </div>
            </div>
          {/each}
        </div>
      {/if}
    </div>
    <button class="md-fab md-state" onclick={goAdd}><Icon name="add" />Add a computer</button>
  </div>
{:else if screen === "projects" && computer}
  <div class="md page" use:pullRefresh={() => link.send({ op: "sessions" })}>
    <div class="md-topbar">
      <button class="md-icon-btn lead" onclick={back} aria-label="Back" title="Back"><Icon name="back" /></button>
      <h1 class="md-title">{computer.name}</h1>
      <span class="md-chip status" class:warn={link.state !== "up"}>
        <span class="md-dot {link.state}"></span>
        {link.state === "up" ? "Connected" : link.state === "refused" ? "Not allowed" : "Connecting…"}
      </span>
      <button class="md-icon-btn" onclick={openSettings} aria-label="Settings" title="Settings"><Icon name="settings" /></button>
    </div>
    <div class="body">
      {#if link.state === "refused" && link.error === "revoked"}
        <div class="banner"><Icon name="error" /><span>This computer removed this device. Pair again from Settings ▸ Remote ▸ Pair a device.</span></div>
      {/if}
      <div class="cols">
      <div class="main-col">
      <h3 class="md-subhead">Open on the computer</h3>
      {#if link.workspaces.length === 0}
        <p class="md-body pad">{link.state === "up" ? "No Playdown window is open on the computer." : "Waiting for the computer…"}</p>
      {:else}
        <div class="grid">
          {#each link.workspaces as w (w.ws)}
            <button class="md-card proj md-state" onclick={() => openProject({ name: w.name, root: w.root, ws: w.ws })}>
              <span class="md-avatar"><Icon name="folder" /></span>
              <span class="meta">
                <span class="md-item-title">{w.name || w.root}</span>
                <span class="md-item-sub path">{w.root}</span>
                <span class="md-item-sub counts">
                  <Icon name="terminal" size={16} />{w.sessions} terminal{w.sessions === 1 ? "" : "s"}
                  {#if w.blocked}<span class="md-chip error small">{w.blocked} needs you</span>{/if}
                </span>
              </span>
              <Icon name="chevronRight" />
            </button>
          {/each}
        </div>
      {/if}
      </div>
      <div class="side-col">
      <!-- A look-only device reads only inside the folders open in Playdown (the
           list on the left): no recent folders, no typed path. -->
      {#if closed.length && !link.viewOnly}
        <h3 class="md-subhead">Recently open</h3>
        <div class="grid">
          {#each closed as p (p.root)}
            <div class="md-card outlined closed">
              <div class="row">
                <span class="md-avatar muted"><Icon name="folderOpen" /></span>
                <span class="meta">
                  <span class="md-item-title">{p.name}</span>
                  <span class="md-item-sub path">{p.root}</span>
                </span>
                <button class="md-icon-btn" aria-label="Remove from the list" title="Remove from the list" onclick={() => dropRecent(p.root)}><Icon name="close" /></button>
              </div>
              <div class="actions">
                <button class="md-btn outlined md-state" disabled={link.state !== "up"} onclick={() => openProject({ name: p.name, root: p.root })}>Browse files</button>
                <button class="md-btn tonal md-state" disabled={!!opening || link.state !== "up"} onclick={() => openOnComputer(p.root)}>
                  <Icon name="launch" />{opening === p.root ? "Opening…" : "Open on the computer"}
                </button>
              </div>
            </div>
          {/each}
        </div>
      {/if}
      {#if !link.viewOnly}
      <h3 class="md-subhead">Another folder</h3>
      <div class="md-card another">
        <label class="md-field"><input bind:value={folderText} placeholder="/Users/me/project" autocapitalize="off" autocorrect="off" onkeydown={(e) => e.key === "Enter" && openTyped()} /><span>Folder on the computer</span></label>
        <p class="md-body help">“Open on the computer” opens a Playdown window there, with its own terminals. “Browse files” only reads the folder.</p>
        {#if openErr}<p class="err">{openErr}</p>{/if}
        <div class="actions">
          <button class="md-btn outlined md-state" disabled={!folderText.trim() || link.state !== "up"} onclick={browseTyped}>Browse files</button>
          <button class="md-btn filled md-state" disabled={!folderText.trim() || link.state !== "up" || !!opening} onclick={openTyped}>
            {opening && opening === folderText.trim() ? "Opening…" : "Open on the computer"}
          </button>
        </div>
      </div>
      {/if}
      </div>
      </div>
    </div>
  </div>
{:else if screen === "add"}
  <div class="md page narrow">
    <div class="md-topbar">
      <button class="md-icon-btn lead" onclick={back} aria-label="Back" title="Back"><Icon name="back" /></button>
      <h1 class="md-title">Add a computer</h1>
    </div>
    <div class="body">
      <p class="md-body">On the computer: Playdown ▸ Settings ▸ Remote ▸ <b>Pair a device…</b> ▸ <b>In the Playdown app</b></p>
      <button class="md-btn filled big md-state" onclick={scan}><Icon name="qr" />Scan QR code</button>
      {#if scanNote}<p class="err">{scanNote}</p>{/if}
      <button class="md-btn outlined big md-state" onclick={() => (manualOpen = !manualOpen)}><Icon name="keyboard" />Enter code manually</button>
      {#if manualOpen}
        <div class="fields">
          <label class="md-field"><input bind:value={addrText} placeholder="100.88.14.7:7423" autocapitalize="off" autocorrect="off" /><span>Address</span></label>
          <label class="md-field"><input bind:value={codeText} placeholder="K7Q2-9XMF" autocapitalize="characters" autocorrect="off" /><span>Code</span></label>
          <label class="md-field"><input bind:value={deviceName} /><span>This device's name</span></label>
          <button class="md-btn filled md-state" disabled={!addrText.trim() || !codeText.trim()} onclick={manual}>Connect</button>
        </div>
      {/if}
    </div>
  </div>
{:else if screen === "pair"}
  <div class="md page narrow center">
    <div class="body">
      {#if stage.s === "connecting"}
        <span class="md-avatar big"><Icon name="laptop" size={32} /></span>
        <h1 class="md-headline small">Connecting…</h1>
        <p class="md-body">Reaching {stage.addrs.join(" or ")}</p>
        <button class="md-btn text md-state" onclick={cancelPair}>Cancel</button>
      {:else if stage.s === "waiting"}
        <h1 class="md-headline small">Approve on “{stage.computerName}”</h1>
        <div class="digits" aria-label="Confirmation code">{digits(stage.confirm)}</div>
        <p class="md-body">Press <b>Approve</b> on the computer only if it shows this same number.</p>
        <p class="md-body"><span class="md-chip" class:warn={stage.kind !== "tailscale"}><Icon name={stage.kind === "tailscale" ? "lock" : "wifi"} />{kindLabel(stage.kind)}{stage.kind === "tailscale" ? " — encrypted" : " — not encrypted"}</span> {stage.addr}</p>
        <button class="md-btn text md-state" onclick={cancelPair}>Cancel</button>
      {:else if stage.s === "done"}
        <span class="md-avatar big ok"><Icon name="check" size={32} /></span>
        <h1 class="md-headline small">Paired with {stage.computer.name}</h1>
        <p class="md-body">{stage.computer.access === "view" ? "View only." : "Full access."} Choose its project folder on the next screen.</p>
        <button class="md-btn filled md-state" onclick={() => { unwind(); screen = "home"; }}>Done</button>
      {:else}
        <span class="md-avatar big bad"><Icon name="error" size={32} /></span>
        <h1 class="md-headline small">Couldn't pair</h1>
        <p class="err">{stage.text}</p>
        <div class="actions center">
          <button class="md-btn text md-state" onclick={() => (screen = "add")}>Back</button>
          {#if last}<button class="md-btn filled md-state" onclick={() => last && startPair(last.addrs, last.code)}>Try again</button>{/if}
        </div>
      {/if}
    </div>
  </div>
{/if}

<style>
  .page {
    box-sizing: border-box;
    width: 100%;
    min-height: 100%;
    max-width: 980px;
    margin: 0 auto;
    display: flex;
    flex-direction: column;
    background: var(--md-surface);
    padding-bottom: 96px;
  }
  .narrow {
    max-width: 520px;
  }
  .body {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 0 16px;
  }
  .center .body {
    align-items: center;
    text-align: center;
    padding-top: 12vh;
    gap: 16px;
  }
  .grow {
    flex: 1;
  }
  .md-title small {
    font-size: 12px;
    opacity: 0.6;
  }
  .md-headline.small {
    padding: 0;
    font-size: 24px;
    line-height: 32px;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(340px, 1fr));
    gap: 12px;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 16px;
    min-width: 0;
  }
  .meta {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin-top: 8px;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 8px;
  }
  .actions.center {
    justify-content: center;
  }
  .comp,
  .closed {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  .proj {
    display: flex;
    align-items: center;
    gap: 16px;
    padding: 16px 12px 16px 16px;
  }
  .proj > :global(.md-ico) {
    color: var(--md-on-surface-variant);
  }
  .path {
    font-family: var(--mono);
    font-size: 12.5px;
    word-break: break-all;
  }
  .counts {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-top: 4px;
  }
  .md-chip.small {
    height: 24px;
    padding: 0 8px;
    font-size: 12px;
    margin-left: 4px;
  }
  .md-chip.status {
    gap: 6px;
    padding: 0 12px;
  }
  .md-avatar.big {
    width: 64px;
    height: 64px;
  }
  .md-avatar.muted {
    background: var(--md-surface-highest);
    color: var(--md-on-surface-variant);
  }
  .md-avatar.ok {
    background: color-mix(in srgb, var(--md-success) 20%, transparent);
    color: var(--md-success);
  }
  .md-avatar.bad {
    background: var(--md-error-container);
    color: var(--md-error);
  }
  .another {
    display: flex;
    flex-direction: column;
    gap: 12px;
    --md-field-bg: var(--md-surface-container);
  }
  .help {
    font-size: 12px;
    line-height: 16px;
    padding: 0 4px;
  }
  .fields {
    display: flex;
    flex-direction: column;
    gap: 16px;
    margin-top: 8px;
  }
  .md-btn.big {
    width: 100%;
  }
  .empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    text-align: center;
    gap: 12px;
    padding: 48px 24px;
  }
  .pad {
    padding: 0 16px;
  }
  .banner {
    display: flex;
    gap: 12px;
    align-items: flex-start;
    padding: 16px;
    border-radius: 12px;
    background: var(--md-error-container);
    color: var(--md-on-error-container);
    font-size: 14px;
    line-height: 20px;
  }
  .banner :global(.md-ico) {
    color: var(--md-error);
  }
  .err {
    color: var(--md-error);
    font-size: 14px;
    margin: 0;
  }
  .digits {
    font-size: 56px;
    letter-spacing: 0.14em;
    font-weight: 500;
    font-family: var(--mono);
    padding: 8px 0;
  }
  .t-only {
    display: none;
  }
  .cols,
  .main-col,
  .side-col {
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-width: 0;
  }
  /* QR scanner: the camera is behind the page; only the scanner's own UI shows. */
  :global(html.pd-scanning),
  :global(html.pd-scanning body) {
    background: transparent !important;
  }
  :global(html.pd-scanning #app > :not(.scan-ui)) {
    visibility: hidden;
  }
  .scan-ui {
    position: fixed;
    inset: 0;
    z-index: 100;
    display: flex;
    flex-direction: column;
    align-items: center;
    overflow: hidden;
    color: #fff;
  }
  .scan-top {
    align-self: stretch;
    position: relative;
    z-index: 2;
    background: rgba(0, 0, 0, 0.45);
    color: #fff;
  }
  .scan-top .md-icon-btn {
    color: #fff;
  }
  .scan-frame {
    margin: auto 0 0;
    width: min(70vw, 70vh, 320px);
    aspect-ratio: 1;
    border-radius: 24px;
    border: 3px solid #fff;
    /* Darkens everything around the frame. */
    box-shadow: 0 0 0 100vmax rgba(0, 0, 0, 0.55);
  }
  .scan-hint {
    position: relative;
    z-index: 2;
    margin: 24px 24px auto;
    max-width: 420px;
    text-align: center;
    font-size: 14px;
    line-height: 20px;
  }
  @media (max-width: 700px) {
    .grid {
      grid-template-columns: 1fr;
    }
  }
  /* Tablet: the whole width with slim gutters, the title in the top bar, no
     big headline; the computer page in two columns (its projects | other
     folders). Phones keep the layout above. */
  @media (min-width: 701px) {
    .page {
      max-width: none;
      padding: 0 16px 24px;
    }
    .page.narrow {
      max-width: 600px;
    }
    .page.home {
      padding-bottom: 96px;
    }
    .p-only {
      display: none;
    }
    .t-only {
      display: block;
    }
    .body {
      padding: 0 4px;
    }
    .md-subhead {
      padding: 8px 4px 4px;
    }
    .cols {
      display: grid;
      grid-template-columns: minmax(0, 1fr) clamp(320px, 32vw, 420px);
      gap: 24px;
      align-items: start;
    }
    .side-col .grid {
      grid-template-columns: 1fr;
    }
    .grid {
      grid-template-columns: repeat(auto-fill, minmax(320px, 1fr));
    }
    .md-fab {
      right: 24px;
      bottom: calc(24px + env(safe-area-inset-bottom, 0px));
    }
  }
</style>
