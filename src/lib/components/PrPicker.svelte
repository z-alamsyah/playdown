<script lang="ts">
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { workspace } from "../stores/workspace.svelte";
  import { settings } from "../stores/settings.svelte";
  import { terminal } from "../stores/terminal.svelte";
  import { worktrees } from "../stores/worktrees.svelte";
  import { ui } from "../stores/ui.svelte";
  import { IS_MAC } from "../stores/keymap.svelte";
  import { copyText } from "../tauri/clipboard";
  import { fuzzyScore } from "../fuzzy";
  import type { PullRequest, Worktree } from "../types";

  let { onClose }: { onClose: () => void } = $props();

  let query = $state("");
  let selected = $state(0);
  let inputEl: HTMLInputElement;
  let prs = $state<PullRequest[]>([]);
  let loading = $state(true);
  let error = $state("");
  /** Number of the PR being checked out; the list is locked meanwhile. */
  let busy = $state<number | null>(null);

  /** gh-missing / gh-auth are codes from the backend; anything else is gh's own text. */
  function friendly(code: string): string {
    if (code === "gh-missing") return "GitHub CLI not found. Install it from https://cli.github.com, then run: gh auth login";
    if (code === "gh-auth") return "GitHub CLI is not signed in. Run: gh auth login";
    return code;
  }

  onMount(async () => {
    inputEl?.focus();
    try {
      prs = await invoke<PullRequest[]>("gh_pr_list", { root: workspace.root });
    } catch (e) {
      error = friendly(String(e));
    }
    loading = false;
  });

  const results = $derived.by(() => {
    const q = query.trim().toLowerCase();
    if (!q) return prs;
    return prs
      .map((p) => ({ p, s: fuzzyScore(q, `#${p.number} ${p.title} ${p.author} ${p.branch}`.toLowerCase()) }))
      .filter((x) => x.s >= 0)
      .sort((a, b) => a.s - b.s)
      .map((x) => x.p);
  });

  $effect(() => {
    if (selected >= results.length) selected = Math.max(0, results.length - 1);
  });

  const REVIEW: Record<string, string> = {
    APPROVED: "approved",
    CHANGES_REQUESTED: "changes requested",
    REVIEW_REQUIRED: "review required",
  };

  /** Pasted into the agent by the user, not typed for them: agents differ in
   *  how long they take to be ready, so a timed paste would land in the shell. */
  function reviewPrompt(p: PullRequest): string {
    return (
      `You are in a git worktree checked out to pull request #${p.number} ("${p.title}").\n` +
      `Read the review with \`gh pr view ${p.number} --comments\` and the inline comments with\n` +
      `\`gh api repos/{owner}/{repo}/pulls/${p.number}/comments\`. Address each unresolved\n` +
      `comment, run the project's checks, then summarize what you changed.\n` +
      `Do not push until I confirm.`
    );
  }

  async function checkout(p: PullRequest) {
    const root = workspace.root;
    if (!root || busy !== null) return;
    busy = p.number;
    try {
      const wt = await invoke<Worktree>("gh_pr_worktree", { root, number: p.number });
      if (!settings.terminalOpen) void settings.setTerminalOpen(true);
      // local: the worktree is on this computer (see worktrees.createWithAgent).
      terminal.create(settings.agentCommand, true, { cwd: wt.path, custom: `PR #${p.number}` });
      await copyText(reviewPrompt(p));
      void worktrees.refresh();
      ui.flash(`PR #${p.number} is ready in a new terminal. Review prompt copied - paste it into the agent.`, "ok", 6000);
      onClose();
    } catch (e) {
      busy = null;
      const msg = String(e);
      if (msg === "gh-missing" || msg === "gh-auth") error = friendly(msg);
      else ui.flash(msg, "error", 6000);
    }
  }

  function viewOnGitHub(p: PullRequest) {
    void openUrl(p.url);
    onClose();
  }

  function onKey(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.preventDefault();
      onClose();
      return;
    }
    if (busy !== null) {
      e.preventDefault();
      return;
    }
    if (e.key === "ArrowDown") {
      e.preventDefault();
      selected = Math.min(selected + 1, results.length - 1);
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      selected = Math.max(selected - 1, 0);
    } else if (e.key === "Enter") {
      e.preventDefault();
      const p = results[selected];
      if (!p) return;
      if (IS_MAC ? e.metaKey : e.ctrlKey) viewOnGitHub(p);
      else void checkout(p);
    }
  }
</script>

<div class="quickopen-backdrop" role="presentation" onclick={onClose}></div>
<div class="quickopen" role="dialog" aria-modal="true">
  <input
    bind:this={inputEl}
    bind:value={query}
    onkeydown={onKey}
    readonly={busy !== null}
    placeholder="Search open pull requests…"
    spellcheck="false"
  />
  <ul>
    {#each results as p, i (p.number)}
      <!-- svelte-ignore a11y_click_events_have_key_events -->
      <li
        class:sel={i === selected}
        role="option"
        aria-selected={i === selected}
        tabindex="-1"
        title={p.url}
        onclick={() => checkout(p)}
        onmouseenter={() => busy === null && (selected = i)}
      >
        <span class="qo-name">#{p.number} {p.title}</span>
        {#if p.draft}<span class="sk-kind">draft</span>{/if}
        <span class="qo-rel">{p.author} · {p.branch}</span>
        <span class="qo-rel cp-hint">
          {#if p.checks.pass}{p.checks.pass} ok{/if}
          {#if p.checks.fail}<span class="pr-fail">{p.checks.fail} failed</span>{/if}
          {#if p.checks.pending}{p.checks.pending} pending{/if}
          {#if REVIEW[p.review]}{REVIEW[p.review]}{/if}
        </span>
      </li>
    {/each}
    {#if loading}
      <li class="qo-empty">Asking GitHub…</li>
    {:else if error}
      <li class="qo-empty">{error}</li>
    {:else if results.length === 0}
      <li class="qo-empty">{prs.length === 0 ? "No open pull requests" : "Nothing matches"}</li>
    {/if}
  </ul>
  <div class="sk-foot">
    {#if busy !== null}
      Checking out #{busy}…
    {:else}
      {IS_MAC ? "↵" : "Enter"} check out in a new worktree · {IS_MAC ? "⌘↵" : "Ctrl+Enter"} open on GitHub
    {/if}
  </div>
</div>
