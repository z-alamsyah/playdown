<script lang="ts">
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { terminal } from "../stores/terminal.svelte";
  import { settings } from "../stores/settings.svelte";
  import { ui } from "../stores/ui.svelte";
  import { keymap, prettyCombo } from "../stores/keymap.svelte";
  import { drag } from "../stores/drag.svelte";
  import { draggable } from "../actions/dnd";
  import { MAX_PANES, boxStyle, dividerStyle, dropAt, dropBox, nextSplitDir, place, resized, splitDirLabel, type Divider, type Drop } from "../termSplit";
  import { shortHost } from "../stores/servers.svelte";
  import TerminalView from "./TerminalView.svelte";
  import { claudeUi, type TermClaude } from "../claude-ui/store.svelte";

  // The chat UI (and its stylesheet) is fetched when the first chat session
  // exists, so a Playdown that never opens one does not pay for it at startup.
  type ChatView = typeof import("../claude-ui/ClaudeView.svelte").default;
  let ClaudeView = $state<ChatView | null>(null);
  $effect(() => {
    if (!ClaudeView && terminal.sessions.some((s) => s.kind === "claude-ui")) {
      void import("../claude-ui/ClaudeView.svelte").then((m) => (ClaudeView = m.default));
    }
  });
  import { copyText } from "../tauri/clipboard";

  function promptRename(id: string, current: string) {
    ui.showPrompt({
      title: "Rename terminal",
      value: current,
      placeholder: "e.g. verifier",
      confirmLabel: "Rename",
      onSubmit: (name) => {
        ui.closePrompt();
        terminal.rename(id, name);
      },
    });
  }

  let { hidden = false }: { hidden?: boolean } = $props();

  // ＋: a terminal, or a Claude session (chat UI / terminal), or a past one.
  function newMenu(e: MouseEvent) {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const items = [
      { label: "New terminal  ⌘T", action: () => terminal.create() },
      { label: "New Claude session (chat UI)", action: () => void claudeUi.open(), separator: true },
      { label: "New Claude session (terminal)", action: () => terminal.create(settings.agentCommand || "claude") },
      { label: "Resume Claude session…", action: () => (claudeUi.pickerOpen = true), separator: true },
    ];
    ui.showMenu(Math.max(8, r.right - 240), r.bottom + 4, items);
  }

  // Whether the active terminal runs Claude Code, which offers "Show as chat
  // UI". Checked when the tab or its activity changes; nothing polls.
  const active = $derived(terminal.sessions.find((x) => x.id === terminal.activeId));
  let claudeHere = $state(false);
  let checkedId: string | null = null;
  $effect(() => {
    const s = active;
    const id = s && !s.kind && !s.server ? s.id : null;
    const status = s?.status; // re-check when Claude starts, finishes a turn or exits
    if (!id) {
      claudeHere = false;
      checkedId = null;
      return;
    }
    // Mid-turn on the same tab: keep the last answer.
    if (status === "working" && id === checkedId) return;
    checkedId = id;
    let stale = false;
    invoke<TermClaude | null>("term_claude", { id }).then(
      (c) => !stale && (claudeHere = !!c),
      () => !stale && (claudeHere = false),
    );
    return () => (stale = true);
  });

  /** A row on screen in a split can leave it and go on as a tab. */
  const splitItems = (id: string) =>
    terminal.splitIds?.includes(id) ? [{ label: "Hide from split", action: () => terminal.hidePane(id) }] : [];

  // Right-click on a row: rename, switch a Claude session's view, kill.
  async function rowMenu(e: MouseEvent, s: import("../stores/terminal.svelte").TermSession) {
    if (s.kind !== "claude-ui") {
      if (s.server) return;
      e.preventDefault();
      const { clientX: x, clientY: y } = e;
      const c = await invoke<TermClaude | null>("term_claude", { id: s.id }).catch(() => null);
      ui.showMenu(x, y, [
        { label: "Rename…", action: () => promptRename(s.id, terminal.displayName(s)) },
        ...splitItems(s.id),
        ...(c
          ? [
              {
                label: c.busy || s.status === "working" ? "Show as chat UI (when Claude is idle)" : "Show as chat UI",
                action: () => void claudeUi.fromTerminal(s.id),
                separator: true,
              },
            ]
          : []),
        { label: "Kill", action: () => terminal.close(s.id), danger: true, separator: true },
      ]);
      return;
    }
    e.preventDefault();
    const cs = claudeUi.get(s.id);
    const sid = cs?.sessionId;
    ui.showMenu(e.clientX, e.clientY, [
      { label: "Rename…", action: () => promptRename(s.id, terminal.displayName(s)) },
      ...splitItems(s.id),
      {
        label: cs?.canHandOff ? "Show as terminal" : "Show as terminal (when Claude is idle)",
        action: () => void claudeUi.handOff(s.id),
        separator: true,
      },
      ...(sid ? [{ label: "Copy session id", action: () => void copyText(sid) }] : []),
      { label: "Kill", action: () => terminal.close(s.id), danger: true, separator: true },
    ]);
  }

  onMount(async () => {
    try {
      terminal.shellName = await invoke<string>("default_shell");
    } catch {
      /* keep default label */
    }
    terminal.ensureOne();
  });

  const clamp = (v: number, a: number, b: number) => Math.max(a, Math.min(b, v));

  // ---- split view ----------------------------------------------------------
  // Every TerminalView stays mounted in the one stage (moving it to another
  // parent would remount it and kill its PTY), so a split is pure placement:
  // the visible sessions get an inline position (termSplit.ts) and the rest
  // stay hidden. Each pane has a slim header to tell them apart and to drag
  // it by.
  const HEAD = 22;
  let stage: HTMLDivElement;
  const layout = $derived(terminal.split ? place(terminal.split) : null);

  function paneLayout(id: string): string {
    const p = layout?.panes.find((p) => p.id === id);
    return p ? boxStyle(p, HEAD) : "";
  }

  /** A pointer's place on the stage, as shares of it. */
  function onStage(e: PointerEvent): { x: number; y: number } {
    const r = stage.getBoundingClientRect();
    return { x: (e.clientX - r.left) / r.width, y: (e.clientY - r.top) / r.height };
  }

  function startSplitDrag(e: PointerEvent, d: Divider) {
    e.preventDefault();
    const move = (ev: PointerEvent) => {
      if (terminal.split) terminal.split = resized(terminal.split, d, onStage(ev)[d.dir === "row" ? "x" : "y"]);
    };
    const up = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
  }

  // A terminal dragged by its tab or its pane's header, over the stage.
  let drop = $state<Drop | null>(null);
  const RIM = 14; // px along each side of the stage
  const dropTree = $derived(terminal.split ?? terminal.activeId);
  function findDrop(e: PointerEvent): Drop | null {
    if (drag.data?.kind !== "term" || !dropTree) return null;
    const { x, y } = onStage(e);
    const to = dropAt(dropTree, x, y, { x: RIM / terminal.stageW, y: RIM / terminal.stageH });
    return to?.id === drag.data.id ? null : to; // onto itself: nothing to do
  }
  function onDrop(e: PointerEvent) {
    const to = findDrop(e);
    drop = null;
    if (to && drag.data?.kind === "term") terminal.dropPane(drag.data.id, to);
  }

  function startResize(e: PointerEvent) {
    e.preventDefault();
    const bottom = settings.terminalSide === "bottom";
    const start = bottom ? e.clientY : e.clientX;
    const startSize = bottom ? settings.terminalHeight : settings.terminalWidth;
    const move = (ev: PointerEvent) => {
      const cur = bottom ? ev.clientY : ev.clientX;
      const next = startSize + (start - cur);
      if (bottom) settings.terminalHeight = clamp(next, 120, window.innerHeight * 0.85);
      else settings.terminalWidth = clamp(next, 240, window.innerWidth * 0.8);
    };
    const up = () => {
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      if (bottom) void settings.setTerminalHeight(settings.terminalHeight);
      else void settings.setTerminalWidth(settings.terminalWidth);
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
  }
</script>

{#snippet mark(s: import("../stores/terminal.svelte").TermSession)}
  {#if s.status === "working"}
    <svg class="tt-spin" viewBox="0 0 16 16" width="11" height="11" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round">
      <path d="M8 1.5a6.5 6.5 0 1 1-4.6 1.9" />
    </svg>
  {:else}
    <span class="tt-dot {s.status}"></span>
  {/if}
{/snippet}

{#snippet tab(s: import("../stores/terminal.svelte").TermSession, i: number)}
  <button
    class="term-tab"
    class:on={s.id === terminal.activeId}
    class:shown={s.id !== terminal.activeId && terminal.isVisible(s.id)}
    title="{i + 1}: {terminal.displayName(s)}{s.server ? ` on ${s.server}` : ""} — {s.status} (double-click to rename, drag into the panel to split)"
    use:draggable={() => ({ kind: "term", id: s.id, label: terminal.displayName(s) })}
    onclick={() => terminal.setActive(s.id)}
    ondblclick={() => promptRename(s.id, terminal.displayName(s))}
    oncontextmenu={(e) => rowMenu(e, s)}
  >
    {@render mark(s)}
    {#if s.server}<span class="tt-host">{shortHost(s.server)}</span>{/if}
    {#if s.kind === "claude-ui"}<span class="tt-kind" title="Claude chat UI">UI</span>{/if}
    <span class="tt-name">{i + 1}: {terminal.displayName(s)}</span>
    {#if s.lastExit}<span class="tt-exit" title="The last command exited with code {s.lastExit}">x{s.lastExit}</span>{/if}
    <span
      class="tt-kill"
      role="button"
      tabindex="0"
      title="Kill"
      onclick={(e) => {
        e.stopPropagation();
        terminal.close(s.id);
      }}
      onkeydown={(e) => e.key === "Enter" && terminal.close(s.id)}
    >×</span>
  </button>
{/snippet}

{#snippet actions()}
  <button
    class="icon-btn"
    class:on={terminal.splitIds !== null}
    title={terminal.splitIds ? `Add a pane, up to ${MAX_PANES} (⌘\\ in terminal)` : "Split terminal (⌘\\ in terminal)"}
    onclick={() => terminal.addPane()}
    aria-label="Split terminal"
  >
    {#if (terminal.split && typeof terminal.split !== "string" ? terminal.split.dir === "row" : settings.splitDir !== "rows")}
      <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
        <rect x="3" y="4" width="18" height="16" rx="2" /><line x1="12" y1="4" x2="12" y2="20" />
      </svg>
    {:else}
      <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
        <rect x="3" y="4" width="18" height="16" rx="2" /><line x1="3" y1="12" x2="21" y2="12" />
      </svg>
    {/if}
  </button>
  {#if terminal.splitIds}
    <button
      class="icon-btn"
      title="Arrange: {splitDirLabel(nextSplitDir(settings.splitDir, terminal.splitIds.length), terminal.splitIds.length)}"
      onclick={() => terminal.arrangeNext()}
      aria-label="Arrange panes"
    >
      <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
        <path d="M21 12a9 9 0 1 1-3-6.7" /><path d="M21 3v6h-6" />
      </svg>
    </button>
    <button
      class="icon-btn"
      title="Unsplit: show only the focused pane ({prettyCombo(keymap.combo("unsplitTerminal"))} in terminal)"
      onclick={() => terminal.unsplit()}
      aria-label="Unsplit terminal"
    >
      <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
        <rect x="3" y="4" width="18" height="16" rx="2" />
      </svg>
    </button>
  {/if}
  {#if active && (active.kind === "claude-ui" || claudeHere)}
    <button
      class="icon-btn"
      class:on={active.kind === "claude-ui"}
      title={active.kind === "claude-ui" ? "Show this Claude session as a terminal" : "Show this Claude session as chat UI"}
      onclick={() => void claudeUi.toggleView(active.id)}
      aria-label="Switch between chat UI and terminal"
    >
      <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
        <path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z" />
      </svg>
    </button>
  {/if}
  <button class="icon-btn" title="New terminal or Claude session" onclick={newMenu} aria-label="New terminal or Claude session">
    <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
      <path d="M5 12h14" /><path d="M12 5v14" />
    </svg>
  </button>
  <button
    class="icon-btn"
    title={settings.terminalSide === "bottom" ? "Dock right" : "Dock bottom"}
    onclick={() => settings.toggleTerminalSide()}
    aria-label="Toggle dock side"
  >
    {#if settings.terminalSide === "bottom"}
      <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
        <rect x="3" y="3" width="18" height="18" rx="2" />
        <line x1="15" y1="3" x2="15" y2="21" />
      </svg>
    {:else}
      <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
        <rect x="3" y="3" width="18" height="18" rx="2" />
        <line x1="3" y1="15" x2="21" y2="15" />
      </svg>
    {/if}
  </button>
  <button class="icon-btn" title="Close (Ctrl+`)" onclick={() => settings.setTerminalOpen(false)}>×</button>
{/snippet}

<div
  class="terminal-panel {settings.terminalSide}"
  class:hidden
  style={settings.terminalSide === "bottom"
    ? `height: ${settings.terminalHeight}px`
    : `width: ${settings.terminalWidth}px`}
>
  <button
    class="terminal-resize {settings.terminalSide}"
    aria-label="Resize terminal"
    onpointerdown={startResize}
  ></button>

  <div class="terminal-body {settings.terminalSide}">
    {#if settings.terminalSide === "right"}
      <div class="terminal-header">
        <span class="th-title">TERMINAL</span>
        <div class="terminal-tabs-strip">
          {#each terminal.sessions as s, i (s.id)}{@render tab(s, i)}{/each}
        </div>
        <div class="th-actions">{@render actions()}</div>
      </div>
    {/if}

    <!-- Persistent stage — kept mounted across dock toggles so PTYs survive. -->
    <div class="terminal-stage" bind:this={stage} bind:clientWidth={terminal.stageW} bind:clientHeight={terminal.stageH}>
      {#each terminal.sessions as s (s.id)}
        {#if s.kind === "claude-ui"}
          {#if ClaudeView}
            <ClaudeView id={s.id} visible={terminal.isVisible(s.id)} focused={s.id === terminal.activeId} layout={paneLayout(s.id)} />
          {/if}
        {:else}
          <TerminalView
            id={s.id}
            visible={terminal.isVisible(s.id)}
            focused={s.id === terminal.activeId}
            layout={paneLayout(s.id)}
          />
        {/if}
      {/each}
      {#if layout}
        {#each layout.panes as p (p.id)}
          {@const i = terminal.sessions.findIndex((x) => x.id === p.id)}
          {@const s = terminal.sessions[i]}
          {#if s}
            <!-- svelte-ignore a11y_no_static_element_interactions -->
            <div
              class="pane-head"
              class:on={s.id === terminal.activeId}
              style="{boxStyle(p)};bottom:auto;height:{HEAD}px"
              title="Drag to move this terminal"
              use:draggable={() => ({ kind: "term", id: s.id, label: terminal.displayName(s) })}
              onpointerup={(e) => {
                if (drag.data || e.button !== 0 || (e.target as HTMLElement).closest(".close")) return;
                terminal.setActive(s.id);
                terminal.requestFocus();
              }}
              oncontextmenu={(e) => rowMenu(e, s)}
            >
              {@render mark(s)}
              <span class="tt-name">{i + 1}: {terminal.displayName(s)}</span>
              <button class="close" title="Hide from split (the terminal goes on as a tab)" aria-label="Hide from split" onclick={() => terminal.hidePane(s.id)}>×</button>
            </div>
          {/if}
        {/each}
        {#each layout.dividers as d (d.path)}
          <button
            class="term-split-divider"
            class:cols={d.dir === "row"}
            style={dividerStyle(d)}
            aria-label="Resize split"
            onpointerdown={(e) => startSplitDrag(e, d)}
            ondblclick={() => terminal.split && (terminal.split = resized(terminal.split, d, null))}
          ></button>
        {/each}
      {/if}
      {#if drag.data?.kind === "term"}
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <div class="term-drop" onpointermove={(e) => (drop = findDrop(e))} onpointerleave={() => (drop = null)} onpointerup={onDrop}>
          {#if drop && dropTree}<div class="drop-overlay" style={boxStyle(dropBox(dropTree, drop))}></div>{/if}
        </div>
      {/if}
      {#if terminal.sessions.length === 0}
        <div class="muted term-empty">No terminal sessions</div>
      {/if}
    </div>

    {#if settings.terminalSide === "bottom"}
      <div class="terminal-tabs">
        <div class="terminal-tabs-head">
          <span class="th-title">TERMINAL</span>
          <div class="th-actions">{@render actions()}</div>
        </div>
        <div class="terminal-tabs-list">
          {#each terminal.sessions as s, i (s.id)}{@render tab(s, i)}{/each}
        </div>
      </div>
    {/if}
  </div>
</div>
