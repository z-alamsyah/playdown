<script lang="ts">
  import type { Row } from "./model.svelte";
  import type { ClaudeUiSession } from "./session.svelte";
  import { hiddenTool, fmtDuration } from "./tools";
  import Markdown from "./Markdown.svelte";
  import StreamText from "./StreamText.svelte";
  import ToolCard from "./ToolCard.svelte";
  import WorkflowCard from "./WorkflowCard.svelte";

  let { rows, session, depth = 0 }: { rows: Row[]; session: ClaudeUiSession; depth?: number } = $props();
</script>

{#each rows as r (r.key)}
  {#if r.kind === "text"}
    <div class="cu-text" class:streaming={r.streaming}>{#if r.streaming}<StreamText text={r.text} />{:else}<Markdown text={r.text} />{/if}</div>
  {:else if r.kind === "thinking"}
    <details class="cu-thinking">
      <summary>
        {#if r.streaming}Thinking…{:else}Thought{r.ms ? ` for ${fmtDuration(r.ms)}` : ""}{/if}
      </summary>
      {#if r.text}<div class="cu-thinking-body">{r.text}</div>{/if}
    </details>
  {:else if r.kind === "notice"}
    <div class="cu-notice {r.level}">{r.text}</div>
  {:else if r.kind === "compact"}
    <details class="cu-compact">
      <summary>Conversation compacted</summary>
      {#if r.summary}<div class="cu-thinking-body">{r.summary}</div>{/if}
    </details>
  {:else if r.kind === "taskline"}
    <div class="cu-taskline" class:bad={!r.ok}>
      <span class="cu-wf-dot {r.ok ? 'ok' : 'err'}"></span>
      <span class="cu-tl-what">{r.what}</span>
      {#if r.name}<span class="cu-tl-name">“{r.name}”</span>{/if}
      {#if r.end}<span class="cu-tl-end">{r.end}</span>{/if}
    </div>
  {:else if r.kind === "tool" && r.name === "Workflow" && (r.wf || !r.done)}
    <WorkflowCard tool={r} {session} />
  {:else if r.kind === "tool" && !hiddenTool(r.name)}
    <ToolCard tool={r} {session} {depth} />
  {/if}
{/each}
