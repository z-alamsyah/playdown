<script lang="ts">
  import { onMount, onDestroy } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import Sidebar from "./lib/components/Sidebar.svelte";
  import Outline from "./lib/components/Outline.svelte";
  import Layout from "./lib/components/Layout.svelte";
  import StatusBar from "./lib/components/StatusBar.svelte";
  import QuickOpen from "./lib/components/QuickOpen.svelte";
  import GlobalSearch from "./lib/components/GlobalSearch.svelte";
  import CommandPalette from "./lib/components/CommandPalette.svelte";
  import Settings from "./lib/components/Settings.svelte";
  import ContextMenu from "./lib/components/ContextMenu.svelte";
  import PromptModal from "./lib/components/PromptModal.svelte";
  import TerminalPanel from "./lib/components/TerminalPanel.svelte";
  import ServerPicker from "./lib/components/ServerPicker.svelte";
  import SkillsPicker from "./lib/components/SkillsPicker.svelte";
  import PrPicker from "./lib/components/PrPicker.svelte";
  import { servers } from "./lib/stores/servers.svelte";
  import AnnotationPanel from "./lib/components/AnnotationPanel.svelte";
  import logoUrl from "./lib/assets/logo.png";
  import { workspace } from "./lib/stores/workspace.svelte";
  import { groups } from "./lib/stores/groups.svelte";
  import { terminal } from "./lib/stores/terminal.svelte";
  import { drag } from "./lib/stores/drag.svelte";
  import { resolveDropTarget } from "./lib/fileActions";
  import { annotations } from "./lib/stores/annotations.svelte";
  import { settings } from "./lib/stores/settings.svelte";
  import { keymap, IS_MAC, type Action } from "./lib/stores/keymap.svelte";
  import { ui } from "./lib/stores/ui.svelte";
  import { copyText } from "./lib/tauri/clipboard";
  import { splitRemote } from "./lib/tauri/fs";
  import { uploads } from "./lib/stores/uploads.svelte";
  import { applyZoom, zoomIn, zoomOut, zoomReset, zoomBy } from "./lib/tauri/zoom";

  let quickOpen = $state(false);
  let searchOpen = $state(false);
  let paletteOpen = $state(false);
  let settingsOpen = $state(false);
  let skillsOpen = $state(false);
  let prsOpen = $state(false);
  let unlistenCli: (() => void) | undefined;
  let unlistenDrop: (() => void) | undefined;
  let unlistenFs: (() => void) | undefined;
  let unlistenFsModified: (() => void) | undefined;
  let fsRefreshTimer: ReturnType<typeof setTimeout> | undefined;

  // Mount the terminal lazily on first open, then keep it mounted (just
  // hidden) so toggling the panel never kills running shell sessions.
  let terminalMounted = $state(false);
  $effect(() => {
    if (settings.terminalOpen) terminalMounted = true;
  });

  const outlineSide = $derived(settings.sidebarSide === "left" ? "right" : "left");
  const showWelcome = $derived(
    !workspace.root && !groups.groups.some((g) => g.tabs.length),
  );
  // No file open + terminal open → let the terminal fill the whole main area
  // instead of stranding an empty editor pane above it. Opening a file flips
  // this off, so the editor reappears and the layout auto-splits.
  const termFull = $derived(
    settings.terminalOpen && !groups.groups.some((g) => g.tabs.length),
  );

  onMount(async () => {
    await settings.load();
    await annotations.load();
    void servers.loadRecent();
    keymap.hydrate(settings.keymap);
    applyZoom();

    if (settings.lastFolder) await workspace.setRoot(settings.lastFolder);
    const restored = await groups.restore(settings.session);
    if (!restored) groups.ensureInitial();

    // CLI: `playdown <dir>` — open the launch folder, and respond to later invocations.
    try {
      const launch = await invoke<string | null>("get_launch_path");
      if (launch) await workspace.setRoot(launch);
    } catch {
      /* not launched via CLI */
    }
    unlistenCli = await listen<string>("cli-open", (e) => {
      if (e.payload) void workspace.setRoot(e.payload);
    });

    // Drag from Finder/Explorer: a folder opens as the workspace; a file dropped
    // onto a sidebar folder is copied in, otherwise it opens as a tab.
    unlistenDrop = await getCurrentWebview().onDragDropEvent(async (e) => {
      // OS drag positions are physical pixels; the DOM is in CSS pixels, which
      // the webview's own zoom also scales. Dividing by dpr alone drifted with
      // zoom (a few rows off near the bottom of the tree at 95%), which is how
      // drops used to miss the folder under the cursor.
      const scale = (window.devicePixelRatio || 1) * (settings.zoom || 1);
      const hitAt = (pos?: { x: number; y: number } | null) =>
        pos ? resolveDropTarget(pos.x / scale, pos.y / scale, null) : null;

      // Show the destination while the OS drag is still in the air, the same
      // highlight an in-app drag gets.
      if (e.payload.type === "enter" || e.payload.type === "over") {
        const hit = hitAt(e.payload.position);
        drag.dropPath = hit?.dir ?? null;
        drag.dropLabel = hit?.label ?? "";
        return;
      }
      if (e.payload.type === "leave") {
        drag.dropPath = null;
        drag.dropLabel = "";
        return;
      }
      if (e.payload.type !== "drop") return;
      // Land where the highlight promised: a folder row, the folder holding a
      // hovered file, or the workspace root for empty tree space. Outside the
      // sidebar there is no target, so the file opens as a tab instead.
      const targetDir = hitAt(e.payload.position)?.dir ?? null;
      drag.dropPath = null;
      drag.dropLabel = "";
      // A server folder: upload everything dropped, folders included.
      const remote = splitRemote(targetDir);
      if (remote) {
        void uploads.start(remote.host, remote.path, e.payload.paths);
        return;
      }
      let openedFolder = false;
      let imported = false;
      for (const p of e.payload.paths) {
        try {
          if (await invoke<boolean>("is_dir", { path: p })) {
            if (!openedFolder) {
              await workspace.setRoot(p);
              openedFolder = true;
            }
          } else if (targetDir) {
            await invoke("copy_into", { src: p, dir: targetDir });
            imported = true;
          } else {
            await groups.openFile(p);
          }
        } catch (err) {
          console.error("drop handling failed:", p, err);
        }
      }
      if (imported) void workspace.refresh();
    });

    // Auto-reload files edited on disk (e.g. by an AI agent) + refresh the tree.
    const reloadOpen = (paths: string[] | null) => {
      for (const p of paths ?? []) if (groups.documents[p]) void groups.reloadFromDisk(p);
    };
    unlistenFs = await listen<string[]>("fs-change", (e) => {
      reloadOpen(e.payload);
      clearTimeout(fsRefreshTimer);
      fsRefreshTimer = setTimeout(() => void workspace.refresh(), 150);
    });
    // A server file changed in place (nothing added, removed or moved): the
    // tree stays as it is.
    unlistenFsModified = await listen<string[]>("fs-modified", (e) => reloadOpen(e.payload));

    window.addEventListener("wheel", onWheel, { passive: false });
  });

  onDestroy(() => {
    unlistenCli?.();
    unlistenDrop?.();
    unlistenFs?.();
    unlistenFsModified?.();
    clearTimeout(fsRefreshTimer);
    window.removeEventListener("wheel", onWheel);
  });

  // Persist the editor session (layout + open tabs) whenever it changes.
  // Debounced so dragging split dividers doesn't flood the store.
  let sessionTimer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    if (!settings.loaded) return;
    const snap = groups.serialize();
    clearTimeout(sessionTimer);
    sessionTimer = setTimeout(() => void settings.setSession(snap), 300);
  });

  // Trackpad pinch emits a wheel event with ctrlKey set.
  function onWheel(e: WheelEvent) {
    if (e.ctrlKey) {
      e.preventDefault();
      zoomBy(e.deltaY > 0 ? -0.05 : 0.05);
    }
  }

  function runAction(a: Action) {
    switch (a) {
      case "openFolder": void workspace.openFolder(); break;
      case "quickOpen": quickOpen = true; break;
      case "globalSearch": searchOpen = true; break;
      case "commandPalette": paletteOpen = true; break;
      case "save": void groups.saveActive(); break;
      case "gotoLine": groups.gotoLine(); break;
      case "toggleAnnotate": {
        annotations.enabled = !annotations.enabled;
        const g = groups.activeGroup;
        if (annotations.enabled && g && g.viewMode === "edit") {
          groups.setViewMode(g.id, "preview");
        }
        break;
      }
      case "toggleView": groups.toggleViewActive(); break;
      case "toggleSidebar": settings.toggleSidebar(); break;
      case "toggleOutline": settings.toggleOutline(); break;
      // ⌘\ splits whatever has focus: the terminal when you're in it, else
      // the editor (same key VSCode uses for both).
      case "splitRight":
        if (terminalFocused()) terminal.toggleSplit();
        else groups.splitActive("right");
        break;
      case "nextTab": groups.nextTab(); break;
      case "prevTab": groups.prevTab(); break;
      // ⌘⌥→ / ⌘⌥← move between split panes when you're in the terminal,
      // between editor groups otherwise.
      case "focusNextGroup":
        if (!(terminalFocused() && terminal.focusPane(1))) groups.focusAdjacentGroup(1);
        break;
      case "focusPrevGroup":
        if (!(terminalFocused() && terminal.focusPane(0))) groups.focusAdjacentGroup(-1);
        break;
      case "switchTerminalPane":
        if (!settings.terminalOpen) settings.setTerminalOpen(true);
        if (!terminal.focusOtherPane()) ui.flash("The terminal isn't split - press ⌘\\ in the terminal to split it.", "ok");
        break;
      case "zoomIn": zoomIn(); break;
      case "zoomOut": zoomOut(); break;
      case "zoomReset": zoomReset(); break;
      case "formatDoc": groups.formatActive(); break;
      case "minifyDoc": groups.minifyActive(); break;
      case "toggleTerminal": settings.toggleTerminal(); break;
      case "focusTerminal":
        if (terminalFocused()) {
          groups.focusActiveEditor();
        } else {
          if (!settings.terminalOpen) settings.setTerminalOpen(true);
          terminal.requestFocus();
        }
        break;
      case "newTerminal":
        if (!settings.terminalOpen) settings.setTerminalOpen(true);
        terminal.create();
        break;
      case "nextTerminal": if (settings.terminalOpen) terminal.cycle(1); break;
      case "prevTerminal": if (settings.terminalOpen) terminal.cycle(-1); break;
      case "closeTerminal":
        if (terminal.activeId) {
          terminal.close(terminal.activeId);
          if (terminal.sessions.length === 0) settings.setTerminalOpen(false);
        }
        break;
      case "openSettings": settingsOpen = true; break;
      case "browseSkills": skillsOpen = true; break;
      case "browsePrs": prsOpen = true; break;
      case "closeTab": {
        const g = groups.activeGroup;
        if (g && g.activeIndex >= 0) groups.closeTab(g.id, g.activeIndex);
        break;
      }
      case "closeOtherTabs": {
        const g = groups.activeGroup;
        if (g && g.activeIndex >= 0) groups.closeOthers(g.id, g.activeIndex);
        break;
      }
      case "closeAllTabs": {
        const g = groups.activeGroup;
        if (g) groups.closeAll(g.id);
        break;
      }
    }
  }

  // True when keyboard focus is inside the terminal panel (its xterm textarea).
  function terminalFocused(): boolean {
    return !!(document.activeElement as HTMLElement | null)?.closest(".terminal-panel");
  }

  function handleKeydown(e: KeyboardEvent) {
    if (quickOpen || searchOpen || paletteOpen || settingsOpen || skillsOpen || prsOpen || servers.pickerOpen) return;

    // Copy the selected sidebar path with ⌘C/Ctrl+C — unless the user is
    // copying selected text or typing in a form field (then let it pass).
    if ((e.metaKey || e.ctrlKey) && (e.key === "c" || e.key === "C") && ui.selectedPath) {
      const ae = document.activeElement as HTMLElement | null;
      const tag = ae?.tagName;
      const hasTextSelection = (window.getSelection()?.toString().length ?? 0) > 0;
      if (tag !== "INPUT" && tag !== "TEXTAREA" && !hasTextSelection) {
        e.preventDefault();
        void copyText(splitRemote(ui.selectedPath)?.path ?? ui.selectedPath);
        return;
      }
    }

    // Find in the active editor (focus it first so ⌘F works from anywhere).
    if ((e.metaKey || e.ctrlKey) && (e.key === "f" || e.key === "F") && !e.shiftKey && !e.altKey) {
      if (groups.openSearch()) {
        e.preventDefault();
        return;
      }
    }

    const primary = IS_MAC ? e.metaKey : e.ctrlKey;
    if (primary && !e.altKey && !e.shiftKey && /^[1-9]$/.test(e.key)) {
      e.preventDefault();
      groups.selectTab(parseInt(e.key, 10) - 1);
      return;
    }

    const action = keymap.match(e);
    if (!action) return;
    // ⌘X/Ctrl+X stays "cut" in editors & inputs — only close a terminal when
    // the terminal itself is focused.
    if (action === "closeTerminal" && !terminalFocused()) return;
    e.preventDefault();
    runAction(action);
  }
</script>

<svelte:window onkeydown={handleKeydown} />

{#if quickOpen}
  <QuickOpen onClose={() => (quickOpen = false)} />
{/if}
{#if searchOpen}
  <GlobalSearch onClose={() => (searchOpen = false)} />
{/if}
{#if paletteOpen}
  <CommandPalette onRun={runAction} onClose={() => (paletteOpen = false)} />
{/if}
{#if settingsOpen}
  <Settings onClose={() => (settingsOpen = false)} />
{/if}
{#if servers.pickerOpen}
  <ServerPicker />
{/if}
{#if skillsOpen}
  <SkillsPicker onClose={() => (skillsOpen = false)} />
{/if}
{#if prsOpen}
  <PrPicker onClose={() => (prsOpen = false)} />
{/if}

<ContextMenu />
<PromptModal />

{#if drag.data}
  <div class="drag-ghost" style="left: {drag.x}px; top: {drag.y}px">
    {drag.data.label}{#if drag.dropLabel}<span class="ghost-dest"> -&gt; {drag.dropLabel}</span>{/if}
  </div>
{/if}

{#if ui.notice}
  <div class="toast {ui.notice.kind}">{ui.notice.text}</div>
{/if}

{#snippet sidePanel(side: "left" | "right")}
  {#if annotations.enabled}
    <AnnotationPanel {side} />
  {:else if settings.outlineVisible}
    <Outline {side} />
  {/if}
{/snippet}

{#snippet mainArea()}
  <main class="main">
    <div class="main-body" class:dock-right={settings.terminalSide === "right"} class:term-full={termFull}>
    {#if !termFull}
    <div class="editor-area">
    {#if showWelcome}
      <div class="empty">
        <img class="empty-logo" src={logoUrl} alt="Playdown" />
        <h1>Playdown</h1>
        <p class="empty-sub">Lightweight markdown editor &amp; viewer</p>
        <button class="primary" onclick={() => workspace.openFolder()}>
          Open Folder
        </button>
        <div class="empty-hints">
          <span><kbd>⌘O</kbd> open folder</span>
          <span><kbd>⌘P</kbd> find file</span>
          <span><kbd>⌘⇧F</kbd> search</span>
          <span><kbd>⌘⇧P</kbd> commands</span>
          <span><kbd>⌘,</kbd> settings</span>
        </div>
        {#if settings.recentFolders.length}
          <div class="recent-folders">
            <div class="recent-title">Recent</div>
            {#each settings.recentFolders.slice(0, 5) as p (p)}
              <button class="recent-row" onclick={() => void workspace.setRoot(p)}>
                <span class="recent-name">{p.split(/[/\\]/).filter(Boolean).pop()}</span>
                <span class="recent-path">{p}</span>
              </button>
            {/each}
          </div>
        {/if}
      </div>
    {:else if groups.layout}
      <Layout node={groups.layout} />
    {/if}
    </div>
    {/if}
    {#if terminalMounted}
      <TerminalPanel hidden={!settings.terminalOpen} />
    {/if}
    </div>
    <StatusBar onOpenSettings={() => (settingsOpen = true)} />
  </main>
{/snippet}

<div class="window">
  <div class="titlebar" data-tauri-drag-region>
    <img class="titlebar-logo" src={logoUrl} alt="" />
    <span class="titlebar-title">Playdown</span>
    {#if groups.activeTab}
      <span class="titlebar-file">— {groups.activeTab.name}</span>
    {/if}
  </div>

  <div class="app">
    {#if settings.sidebarSide === "left"}
      {#if settings.sidebarVisible}<Sidebar side="left" />{/if}
      {@render mainArea()}
      {@render sidePanel("right")}
    {:else}
      {@render sidePanel("left")}
      {@render mainArea()}
      {#if settings.sidebarVisible}<Sidebar side="right" />{/if}
    {/if}
  </div>
</div>
