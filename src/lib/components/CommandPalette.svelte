<script lang="ts">
  import { onMount } from "svelte";
  import { ACTIONS, keymap, prettyCombo, type Action } from "../stores/keymap.svelte";
  import { nextSplitDir, splitDirLabel } from "../termSplit";
  import { settings } from "../stores/settings.svelte";
  import { workspace } from "../stores/workspace.svelte";
  import { terminal } from "../stores/terminal.svelte";
  import { closeFolder } from "../fileActions";
  import { splitRemote } from "../tauri/fs";
  import { servers, shortHost } from "../stores/servers.svelte";
  import { worktrees } from "../stores/worktrees.svelte";
  import { ui } from "../stores/ui.svelte";

  let { onRun, onClose }: { onRun: (a: Action) => void; onClose: () => void } = $props();

  let query = $state("");
  let selected = $state(0);
  let inputEl: HTMLInputElement;

  onMount(() => {
    inputEl?.focus();
    void worktrees.refresh();
  });

  interface Cmd {
    id: string;
    label: string;
    hint: string;
    run: () => void;
  }

  const commands = $derived.by(() => {
    // Pull requests need a local git folder (and a signed-in gh, which the
    // picker itself explains).
    const cmds: Cmd[] = ACTIONS.filter((a) => a.id !== "browsePrs" || worktrees.available).map((a) => ({
      id: a.id,
      label: a.label,
      hint: prettyCombo(keymap.combo(a.id)),
      run: () => onRun(a.id),
    }));
    cmds.push({
      id: "newAgentTerminal",
      label: `New agent terminal (${settings.agentCommand})`,
      hint: "",
      run: () => {
        if (!settings.terminalOpen) void settings.setTerminalOpen(true);
        terminal.create(settings.agentCommand);
      },
    });
    cmds.push({
      id: "splitTerminal",
      label: terminal.splitIds ? "Split terminal: add a pane" : "Split terminal",
      hint: "⌘\\ in terminal",
      run: () => {
        if (!settings.terminalOpen) void settings.setTerminalOpen(true);
        terminal.addPane();
      },
    });
    if (terminal.splitIds) {
      const panes = terminal.splitIds.length;
      cmds.push({
        id: "rotateTerminalSplit",
        label: splitDirLabel(nextSplitDir(settings.splitDir, panes), panes),
        hint: "",
        run: () => terminal.arrangeNext(),
      });
    }
    cmds.push({
      id: "connectServer",
      label: servers.info ? "Connect to another server…" : "Connect to server…",
      hint: "SSH",
      run: () => (servers.pickerOpen = true),
    });
    if (servers.host && servers.info) {
      const name = shortHost(servers.host);
      cmds.push({
        id: "disconnectServer",
        label: `Disconnect from ${name} (closes its terminals here)`,
        hint: "",
        run: () => void servers.disconnect(),
      });
      if (workspace.host !== servers.host) {
        const host = servers.host;
        cmds.push({
          id: "showServerFolder",
          label: `Show ${name}'s folder in the explorer`,
          hint: servers.cwd,
          run: () => void servers.showFolder(host, servers.cwd),
        });
      }
      cmds.push({
        id: "openServerFolder",
        label: `Open a folder on ${name}…`,
        hint: "",
        run: () => servers.askFolder(),
      });
      cmds.push({
        id: "newLocalTerminal",
        label: "New local terminal (on this computer)",
        hint: "",
        run: () => {
          if (!settings.terminalOpen) void settings.setTerminalOpen(true);
          terminal.create(undefined, true);
        },
      });
    }
    if (worktrees.available) {
      cmds.push({
        id: "newWorktree",
        label: "New worktree + agent…",
        hint: "git",
        run: () =>
          ui.showPrompt({
            title: "New worktree",
            placeholder: "branch name, e.g. fix/login",
            confirmLabel: "Create",
            onSubmit: (value) => {
              ui.closePrompt();
              void worktrees.createWithAgent(value);
            },
          }),
      });
      for (const wt of worktrees.list) {
        if (wt.current) continue;
        const name = wt.branch ?? wt.head.slice(0, 7);
        cmds.push({
          id: `wt-switch:${wt.path}`,
          label: `Switch to worktree: ${name}`,
          hint: wt.path,
          run: () => void workspace.setRoot(wt.path),
        });
        if (!wt.main) {
          cmds.push({
            id: `wt-remove:${wt.path}`,
            label: `Remove worktree: ${name}`,
            hint: wt.path,
            run: () => void worktrees.remove(wt),
          });
        }
      }
    }
    if (workspace.root) {
      cmds.push({ id: "closeFolder", label: "Close folder", hint: workspace.root, run: () => void closeFolder() });
    }
    if (workspace.host) {
      cmds.push({
        id: "closeServerFolder",
        label: `Close ${shortHost(workspace.host)}'s folder in the explorer`,
        hint: splitRemote(workspace.server.root)?.path ?? "",
        run: () => void closeFolder(workspace.server),
      });
    }
    for (const p of settings.recentFolders) {
      if (p === workspace.root) continue;
      const name = p.split(/[/\\]/).filter(Boolean).pop() ?? p;
      cmds.push({
        id: `recent:${p}`,
        label: `Open recent: ${name}`,
        hint: p,
        run: () => void workspace.setRoot(p),
      });
    }
    return cmds;
  });

  /** Subsequence fuzzy match; lower score = better, -1 = no match. */
  function fuzzyScore(q: string, text: string): number {
    let ti = 0;
    let score = 0;
    let last = -1;
    for (const ch of q) {
      const found = text.indexOf(ch, ti);
      if (found === -1) return -1;
      score += found - last - 1;
      last = found;
      ti = found + 1;
    }
    return score + (text.length - q.length) * 0.05;
  }

  const results = $derived.by(() => {
    const q = query.trim().toLowerCase();
    if (!q) return commands;
    return commands
      .map((c) => ({ c, s: fuzzyScore(q, c.label.toLowerCase()) }))
      .filter((x) => x.s >= 0)
      .sort((a, b) => a.s - b.s)
      .map((x) => x.c);
  });

  $effect(() => {
    if (selected >= results.length) selected = Math.max(0, results.length - 1);
  });

  function choose(i: number) {
    const c = results[i];
    if (!c) return;
    onClose();
    c.run();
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
      choose(selected);
    }
  }
</script>

<div class="quickopen-backdrop" role="presentation" onclick={onClose}></div>
<div class="quickopen" role="dialog" aria-modal="true">
  <input
    bind:this={inputEl}
    bind:value={query}
    onkeydown={onKey}
    placeholder="Run a command…"
    spellcheck="false"
  />
  <ul>
    {#each results as c, i (c.id)}
      <!-- svelte-ignore a11y_click_events_have_key_events -->
      <li
        class:sel={i === selected}
        role="option"
        aria-selected={i === selected}
        tabindex="-1"
        onclick={() => choose(i)}
        onmouseenter={() => (selected = i)}
      >
        <span class="qo-name">{c.label}</span>
        <span class="qo-rel cp-hint">{c.hint}</span>
      </li>
    {/each}
    {#if results.length === 0}
      <li class="qo-empty">No matching command</li>
    {/if}
  </ul>
</div>
