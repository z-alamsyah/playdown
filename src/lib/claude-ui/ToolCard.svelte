<script lang="ts">
  import type { ToolRow } from "./model.svelte";
  import type { ClaudeUiSession } from "./session.svelte";
  import { toolTitle, toolDiff, isAgentTool, relPath, bgPhase, BG_LABEL, agentStep, fmtTokens, fmtDuration } from "./tools";
  import { ticking } from "./ticking.svelte";
  import { shortDuration } from "./workflow";
  import { keptState } from "./kept.svelte";
  import Markdown from "./Markdown.svelte";
  import Rows from "./Rows.svelte";

  let { tool, session, depth = 0 }: { tool: ToolRow; session: ClaudeUiSession; depth?: number } = $props();

  const OPEN_BY_DEFAULT = new Set(["Edit", "MultiEdit", "Write", "TodoWrite", "ExitPlanMode", "AskUserQuestion"]);
  // svelte-ignore state_referenced_locally
  const view = keptState(tool, () => ({ open: OPEN_BY_DEFAULT.has(tool.name) && depth === 0, full: false }));
  const open = $derived(view.open);
  const full = $derived(view.full);

  const title = $derived(toolTitle(tool, session.cwd));
  const phase = $derived(tool.background ? bgPhase(tool) : null);
  // A background Agent call is done as soon as it is launched; it is running until its report arrives.
  const running = $derived(phase ? phase === "running" : !tool.done);
  const agent = $derived(isAgentTool(tool.name));
  /** A working agent says what it does and for how long, also while its card is closed. */
  const atWork = $derived(agent && running);
  const clock = ticking(() => atWork);
  const report = $derived(tool.bg?.result ?? tool.result);
  const stats = $derived(
    [
      tool.bg?.tokens ? `${fmtTokens(tool.bg.tokens)} tokens` : "",
      tool.bg?.toolUses ? `${tool.bg.toolUses} tool call${tool.bg.toolUses === 1 ? "" : "s"}` : "",
      tool.bg?.ms ? fmtDuration(tool.bg.ms) : "",
    ].filter(Boolean).join(" · "),
  );
  const diff = $derived(open ? toolDiff(tool) : null);
  const i = $derived(tool.input ?? {});
  const output = $derived.by(() => {
    const m = tool.meta;
    if (tool.name === "Bash" && m && (typeof m.stdout === "string" || typeof m.stderr === "string")) {
      return [m.stdout, m.stderr].filter(Boolean).join("\n");
    }
    return tool.result ?? "";
  });

  const CLAMP = 14;
  function clamp(text: string): { shown: string; more: number } {
    const lines = text.replace(/\n+$/, "").split("\n");
    if (full || lines.length <= CLAMP) return { shown: lines.join("\n"), more: 0 };
    return { shown: lines.slice(0, CLAMP).join("\n"), more: lines.length - CLAMP };
  }

  function toggle() {
    view.open = !view.open;
  }

  // History: an open Agent card fetches its subagent's work once.
  $effect(() => {
    if (open && agent && tool.done && phase !== "running" && !tool.children.length && !tool.childrenLoaded) void session.loadSubagent(tool);
  });

  const todoGlyph = (s: string) => (s === "completed" ? "✓" : s === "in_progress" ? "▸" : "○");
</script>

{#snippet clamped(text: string, cls = "")}
  {@const c = clamp(text)}
  <pre class="cu-out {cls}">{c.shown}</pre>
  {#if c.more}
    <button class="cu-more" onclick={() => (view.full = true)}>Show {c.more} more line{c.more === 1 ? "" : "s"}</button>
  {/if}
{/snippet}

<div class="cu-tool" id="cu-tool-{tool.id}" class:err={tool.isError || phase === "failed"} class:agent>
  <button class="cu-tool-head" onclick={toggle} aria-expanded={open}>
    <span class="cu-tool-state">
      {#if running}
        <svg class="tt-spin" viewBox="0 0 16 16" width="11" height="11" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round"><path d="M8 1.5a6.5 6.5 0 1 1-4.6 1.9" /></svg>
      {:else if tool.isError || phase === "failed"}
        <span class="cu-x">✕</span>
      {:else if phase === "stopped" || phase === "unknown"}
        <span class="cu-faint">○</span>
      {:else}
        <span class="cu-ok">●</span>
      {/if}
    </span>
    <span class="cu-tool-verb">{title.verb}</span>
    <span class="cu-tool-detail">{title.detail}</span>
    {#if atWork}
      <span class="cu-tool-note">{shortDuration(Math.max(0, clock.now - tool.startedAt))}</span>
    {:else if phase && tool.bg?.ms}
      <span class="cu-tool-note">{shortDuration(tool.bg.ms)}</span>
    {/if}
    {#if phase}<span class="cu-tool-bg {phase}">{BG_LABEL[phase]}</span>
    {:else if tool.bg}<span class="cu-tool-bg">{tool.bg.status}</span>{/if}
    {#if tool.name === "Read" && tool.meta?.file?.numLines}
      <span class="cu-tool-note">{tool.meta.file.numLines} lines</span>
    {/if}
    <span class="cu-chev" class:open>›</span>
  </button>
  {#if atWork && !open}
    <div class="cu-agent-now">{agentStep(tool, session.cwd)}</div>
  {/if}

  {#if open}
    <div class="cu-tool-body">
      {#if tool.partial && !Object.keys(i).length}
        <pre class="cu-out cu-faint">{tool.partial}</pre>
      {:else if tool.name === "Bash"}
        <pre class="cu-cmd"><span class="cu-prompt">$</span> {i.command ?? ""}</pre>
        {#if output}{@render clamped(output, tool.isError ? "cu-errtext" : "")}{/if}
      {:else if diff}
        {#if tool.name === "Write" && i.file_path}<div class="cu-file">{relPath(i.file_path, session.cwd)}</div>{/if}
        <div class="cu-diff">
          {#each full ? diff : diff.slice(0, 60) as l, n (n)}
            <div class="cu-dl {l.kind}"><span class="cu-dg">{l.kind === "add" ? "+" : l.kind === "del" ? "-" : " "}</span>{l.text}</div>
          {/each}
        </div>
        {#if !full && diff.length > 60}
          <button class="cu-more" onclick={() => (view.full = true)}>Show {diff.length - 60} more lines</button>
        {/if}
        {#if tool.isError && tool.result}{@render clamped(tool.result, "cu-errtext")}{/if}
      {:else if tool.name === "TodoWrite" && Array.isArray(i.todos)}
        <ul class="cu-todos">
          {#each i.todos as t, n (n)}
            <li class={t.status}><span class="cu-todo-g">{todoGlyph(t.status)}</span>{t.status === "in_progress" ? t.activeForm || t.content : t.content}</li>
          {/each}
        </ul>
      {:else if agent}
        {#if i.prompt}
          <details class="cu-prompt-box"><summary>Prompt</summary><Markdown text={String(i.prompt)} /></details>
        {/if}
        {#if tool.children.length}
          <div class="cu-children"><Rows rows={tool.children} {session} depth={depth + 1} /></div>
        {:else if tool.done && !tool.childrenLoaded && phase !== "running"}
          <div class="cu-faint cu-pad">Loading the agent's work…</div>
        {/if}
        {#if report}
          <div class="cu-agent-result"><Markdown text={report} /></div>
        {:else if phase === "running"}
          <div class="cu-faint cu-pad">Working in the background. Its report appears here when it finishes.</div>
        {:else if phase === "unknown"}
          <div class="cu-faint cu-pad">This transcript has no report from the agent.</div>
        {/if}
        {#if stats}<div class="cu-faint cu-pad cu-bg-stats">{stats}</div>{/if}
      {:else if tool.name === "ExitPlanMode"}
        <Markdown text={String(i.plan ?? "")} />
        {#if tool.result}<div class="cu-faint cu-pad">{tool.result.split("\n")[0]}</div>{/if}
      {:else if tool.name === "AskUserQuestion" && Array.isArray(i.questions)}
        {#each i.questions as q, n (n)}
          <div class="cu-q">{q.question}</div>
        {/each}
        {#if tool.result}<div class="cu-faint cu-pad">{tool.result}</div>{/if}
      {:else if tool.name === "Read"}
        {#if tool.isError && tool.result}{@render clamped(tool.result, "cu-errtext")}{:else}
          <div class="cu-faint cu-pad">{relPath(i.file_path, session.cwd)}{i.offset ? ` from line ${i.offset}` : ""}</div>
        {/if}
      {:else}
        {#if Object.keys(i).length && !["Grep", "Glob", "WebSearch", "WebFetch"].includes(tool.name)}
          <pre class="cu-out cu-faint">{JSON.stringify(i, null, 2)}</pre>
        {/if}
        {#if output}{@render clamped(output, tool.isError ? "cu-errtext" : "")}{/if}
      {/if}
    </div>
  {/if}
</div>
