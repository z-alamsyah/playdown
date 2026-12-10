<script lang="ts">
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { workspace } from "../stores/workspace.svelte";
  import { groups } from "../stores/groups.svelte";
  import { settings } from "../stores/settings.svelte";
  import { terminal } from "../stores/terminal.svelte";
  import { IS_MAC } from "../stores/keymap.svelte";
  import { fuzzyScore } from "../fuzzy";
  import type { SkillEntry } from "../types";

  let { onClose }: { onClose: () => void } = $props();

  let query = $state("");
  let selected = $state(0);
  let inputEl: HTMLInputElement;
  let entries = $state<SkillEntry[]>([]);
  let loading = $state(true);

  onMount(async () => {
    inputEl?.focus();
    try {
      // A server folder has no skills on this computer to look at.
      entries = await invoke<SkillEntry[]>("list_skills", {
        root: workspace.host ? null : workspace.root,
      });
    } catch {
      entries = [];
    }
    loading = false;
  });

  /** "plugin:tools@market" -> "tools". */
  function scopeLabel(scope: string): string {
    return scope.startsWith("plugin:") ? scope.slice(7).split("@")[0] : scope;
  }

  /** What to type in the agent: plugin entries are namespaced. */
  function slashName(e: SkillEntry): string {
    return e.scope.startsWith("plugin:") ? `${scopeLabel(e.scope)}:${e.name}` : e.name;
  }

  const results = $derived.by(() => {
    const q = query.trim().toLowerCase();
    if (!q) return entries.slice(0, 100);
    return entries
      .map((e) => {
        const name = e.name.toLowerCase();
        const byName = fuzzyScore(q, name);
        const byText = fuzzyScore(q, `${name} ${e.description.toLowerCase()}`);
        // A name match beats one that only hits the description.
        return { e, s: byName >= 0 ? byName : byText >= 0 ? byText + 100 : -1 };
      })
      .filter((x) => x.s >= 0)
      .sort((a, b) => a.s - b.s)
      .slice(0, 100)
      .map((x) => x.e);
  });

  $effect(() => {
    if (selected >= results.length) selected = Math.max(0, results.length - 1);
  });

  function open(i: number) {
    const e = results[i];
    if (!e) return;
    // Every skill file is called SKILL.md: label the tab with the skill.
    const label = e.kind === "skill" ? `${e.name}/SKILL.md` : undefined;
    void groups.openFile(e.path, label);
    onClose();
  }

  /** Type "/name " in the active terminal, ready for the agent. Not run: the
   *  paste is bracketed, so no Enter is sent. Agents are not slash commands. */
  function insert(i: number) {
    const e = results[i];
    if (!e || e.kind === "agent") return;
    if (!settings.terminalOpen) void settings.setTerminalOpen(true);
    terminal.requestPaste(`/${slashName(e)} `);
    onClose();
  }

  function onKey(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.preventDefault();
      onClose();
    } else if (e.key === "ArrowDown") {
      e.preventDefault();
      selected = Math.min(selected + 1, results.length - 1);
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      selected = Math.max(selected - 1, 0);
    } else if (e.key === "Enter") {
      e.preventDefault();
      if (IS_MAC ? e.metaKey : e.ctrlKey) insert(selected);
      else open(selected);
    }
  }
</script>

<div class="quickopen-backdrop" role="presentation" onclick={onClose}></div>
<div class="quickopen" role="dialog" aria-modal="true">
  <input
    bind:this={inputEl}
    bind:value={query}
    onkeydown={onKey}
    placeholder="Search skills, agents and commands…"
    spellcheck="false"
  />
  <ul>
    {#each results as e, i (e.path)}
      <!-- svelte-ignore a11y_click_events_have_key_events -->
      <li
        class:sel={i === selected}
        role="option"
        aria-selected={i === selected}
        tabindex="-1"
        title={e.path}
        onclick={() => open(i)}
        onmouseenter={() => (selected = i)}
      >
        <span class="sk-kind">{e.kind}</span>
        <span class="qo-name">{e.name}</span>
        <span class="qo-rel">{e.description}</span>
        <span class="qo-rel cp-hint">{scopeLabel(e.scope)}</span>
      </li>
    {/each}
    {#if loading}
      <li class="qo-empty">Looking…</li>
    {:else if results.length === 0}
      <li class="qo-empty">
        {entries.length === 0
          ? "No skills found in ~/.claude/skills or this project"
          : "Nothing matches"}
      </li>
    {/if}
  </ul>
  <div class="sk-foot">
    {IS_MAC ? "↵" : "Enter"} open file · {IS_MAC ? "⌘↵" : "Ctrl+Enter"} type /name in the terminal (skills and commands)
  </div>
</div>
