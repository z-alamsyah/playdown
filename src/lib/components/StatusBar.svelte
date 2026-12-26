<script lang="ts">
  import { untrack } from "svelte";
  import { groups } from "../stores/groups.svelte";
  import { AGENT_SETUP_PATH } from "../fileKind";
  import { settings } from "../stores/settings.svelte";
  import { workspace } from "../stores/workspace.svelte";
  import { terminal } from "../stores/terminal.svelte";
  import { servers, shortHost } from "../stores/servers.svelte";
  import { meters } from "../stores/meters.svelte";
  import { voice } from "../stores/voice.svelte";
  import { keepAwake, type AwakeMode } from "../stores/keepAwake.svelte";
  import { ui } from "../stores/ui.svelte";
  import { pct, gib } from "../meters/format";

  // The chip polls only while it is switched on (and the window is visible).
  $effect(() => {
    if (!settings.metersChip) return;
    return untrack(() => meters.acquireSys());
  });

  // Agent status summary — visible even when the terminal panel is hidden.
  const agentCounts = $derived.by(() => {
    let working = 0, blocked = 0, done = 0;
    for (const s of terminal.sessions) {
      if (s.status === "working") working++;
      else if (s.status === "blocked") blocked++;
      else if (s.status === "done") done++;
    }
    return { working, blocked, done };
  });

  function openAgents() {
    if (!settings.terminalOpen) void settings.setTerminalOpen(true);
    const target =
      terminal.sessions.find((s) => s.status === "blocked") ??
      terminal.sessions.find((s) => s.status === "done");
    if (target) terminal.setActive(target.id);
  }

  // Keep awake "while agents are working" follows the terminals of all windows.
  $effect(() => keepAwake.agents(agentCounts.working > 0));

  // Minutes left of a timed keep-awake session, refreshed twice a minute.
  let now = $state(Date.now());
  $effect(() => {
    if (!keepAwake.until) return;
    const t = setInterval(() => (now = Date.now()), 30_000);
    now = Date.now();
    return () => clearInterval(t);
  });
  const awakeLabel = $derived.by(() => {
    if (keepAwake.mode === "agents") return keepAwake.held ? "Awake · agents" : "Agents";
    if (!keepAwake.until) return "Awake";
    const m = Math.max(0, Math.ceil((keepAwake.until - now) / 60_000));
    return m >= 60 ? `Awake ${Math.floor(m / 60)}h ${m % 60}m` : `Awake ${m}m`;
  });

  function awakeMenu(e: MouseEvent) {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const mark = (on: boolean, label: string) => (on ? `✓ ${label}` : label);
    const pick = (mode: AwakeMode, label: string) => ({
      label: mark(keepAwake.mode === mode, label),
      action: () => void keepAwake.set(mode),
    });
    ui.showMenu(r.left, r.top - 8 * 30 - 6, [
      pick("agents", "While agents are working"),
      pick(60, "For 1 hour"),
      pick(120, "For 2 hours"),
      pick(240, "For 4 hours"),
      pick("until-off", "Until I turn it off"),
      {
        label: mark(keepAwake.display, "Keep the screen on too"),
        action: () => void keepAwake.setDisplay(!keepAwake.display),
        separator: true,
      },
      { ...pick("off", "Off"), separator: true },
    ]);
  }

  let { onOpenSettings }: { onOpenSettings: () => void } = $props();

  // The Agent setup table is a tab without a file: no path, no word count.
  const tab = $derived(groups.activeTab?.path === AGENT_SETUP_PATH ? null : groups.activeTab);
  // A diff tab's path is an internal "diff://a\u001fb" key: show its name.
  const relPath = $derived(!tab ? "" : /^(diff|gitdiff):\/\//.test(tab.path) ? tab.name : workspace.relativeOf(tab.path));

  const stats = $derived.by(() => {
    const c = tab ? groups.docContent(tab.path) : "";
    const trimmed = c.trim();
    return {
      words: trimmed ? trimmed.split(/\s+/).length : 0,
      chars: c.length,
      lines: c ? c.split("\n").length : 0,
    };
  });
</script>

<div class="statusbar">
  <div class="left">
    {#if tab}
      <span class="file" title={tab.path}>{relPath}</span>
      {#if groups.isDirtyPath(tab.path)}<span class="dot" title="Unsaved">●</span>{/if}
    {/if}
  </div>

  <div class="right">
    {#if tab}
      <span class="counts">{stats.words}w · {stats.chars}c · {stats.lines}L</span>
    {/if}
    {#if voice.state !== "idle"}
      <span class="voice-pill {voice.state}" title="Voice input: release (or tap) right Option to finish, Esc to cancel">
        {#if voice.state === "transcribing"}
          Transcribing…
        {:else}
          <span class="voice-dot"></span>{Math.floor(voice.seconds)}s
          <span class="voice-level"><span style="width: {Math.min(100, Math.round(voice.level * 600))}%"></span></span>
        {/if}
      </span>
    {/if}
    <span class="counts">{Math.round(settings.zoom * 100)}%</span>
    {#if settings.metersChip}
      <button
        class="status-btn meter-chip h-{meters.health}"
        title="CPU {pct(meters.cpuSmooth)} ({meters.cpuHealth === 'ok' ? 'normal' : meters.cpuHealth}), memory {meters.memHealth === 'ok' ? 'normal' : meters.memHealth}{meters.sys?.pressure ? ' (macOS memory pressure)' : ''}. Click for Meters."
        onclick={() => settings.showSideView("meters")}
      >
        <span class="mt-dot"></span>
        CPU {pct(meters.cpuSmooth ?? meters.sys?.cpu_busy)} · RAM {gib(meters.sys?.mem_used)}/{gib(meters.sys?.mem_total)} GB
        {#if meters.health !== "ok"}<span class="chip-word">{meters.health === "critical" ? "Critical" : "Busy"}</span>{/if}
      </button>
    {/if}
    {#if agentCounts.working + agentCounts.blocked + agentCounts.done > 0}
      <button class="status-btn agent-chip" title="Agent status — click to open" onclick={openAgents}>
        {#if agentCounts.working > 0}
          <span class="ac working">
            <svg class="tt-spin" viewBox="0 0 16 16" width="10" height="10" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round">
              <path d="M8 1.5a6.5 6.5 0 1 1-4.6 1.9" />
            </svg>{agentCounts.working}
          </span>
        {/if}
        {#if agentCounts.blocked > 0}
          <span class="ac blocked">●{agentCounts.blocked}</span>
        {/if}
        {#if agentCounts.done > 0}
          <span class="ac done">●{agentCounts.done}</span>
        {/if}
      </button>
    {/if}
    {#if servers.host}
      <button
        class="status-btn srv-chip"
        title="{servers.host}: {servers.phase ?? ""} (click for options)"
        onclick={() => (servers.pickerOpen = true)}
      >
        <span class="srv-dot {servers.phase}"></span>{shortHost(servers.host)}
      </button>
    {/if}
    <button class="status-btn" title="Toggle terminal (Ctrl+`)" onclick={() => settings.toggleTerminal()}>❯_</button>
    <!-- Beside the theme icon and the same size: found at a glance. -->
    {#if keepAwake.supported}
      <button
        class="status-btn awake-chip"
        class:on={keepAwake.mode !== "off"}
        class:held={keepAwake.held}
        title={keepAwake.mode === "off"
          ? "Keep awake: off. Click to keep the Mac from sleeping during a long run"
          : `Keep awake: ${keepAwake.held ? "the Mac will not idle-sleep" : "waiting for an agent to start"}${keepAwake.display ? ", screen kept on" : ""}. Closing the lid still sleeps it.`}
        onclick={awakeMenu}
      >
        <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
          <path d="M17 8h1a4 4 0 1 1 0 8h-1" /><path d="M3 8h14v9a4 4 0 0 1-4 4H7a4 4 0 0 1-4-4Z" />
          <path d="M6 2v2" /><path d="M10 2v2" /><path d="M14 2v2" />
        </svg>
        {#if keepAwake.mode !== "off"}<span>{awakeLabel}</span>{/if}
      </button>
    {/if}
    <button
      class="status-btn"
      title={settings.themeAuto ? `Theme: ${settings.theme} (auto)` : "Cycle theme"}
      onclick={() => settings.toggleTheme()}
    >
      {settings.theme === "dark" ? "🌙" : settings.theme === "dim" ? "🌗" : "☀️"}
    </button>
    <button class="status-btn" title="Settings (⌘,)" onclick={onOpenSettings}>⚙</button>
  </div>
</div>
