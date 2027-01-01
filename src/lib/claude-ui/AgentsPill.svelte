<script lang="ts">
  import type { Running, ToolRow } from "./model.svelte";
  import type { ClaudeUiSession } from "./session.svelte";
  import { ticking } from "./ticking.svelte";
  import { agentStep } from "./tools";
  import { agentLine, agentRunning, shortDuration, wfRunning } from "./workflow";

  // The bar above the composer: what works in the background, wherever the chat is
  // scrolled to. A click lists all of it, and a row there jumps to its card.
  let { session, revealTool }: { session: ClaudeUiSession; revealTool: (id: string) => Promise<void> } = $props();

  let open = $state(false);

  const chat = $derived(session.chat);
  const runs = $derived(chat.wfTools.filter((t) => wfRunning(t.wf)));
  const agents = $derived(chat.running.filter((r) => r.kind === "agent"));
  const commands = $derived(chat.running.filter((r) => r.kind === "command"));
  const total = $derived(runs.length + agents.length + commands.length);
  const clock = ticking(() => total > 0);

  const count = (n: number, what: string) => `${n} ${what}${n === 1 ? "" : "s"}`;
  const since = (from: number) => shortDuration(Math.max(0, clock.now - from));
  /** The agent's type, when it says something ("general-purpose" does not). */
  const typeOf = (t: ToolRow | undefined) => String(t?.input?.subagent_type ?? "").replace(/^general-purpose$/, "");
  const step = (r: Running) => agentStep(chat.toolRow(r.toolId), session.cwd);

  const headline = $derived.by(() => {
    const active = runs.reduce((n, t) => n + (t.wf?.agents.filter(agentRunning).length ?? 0), 0);
    return [
      runs.length ? `${count(runs.length, "workflow")} running (${count(active, "agent")})` : "",
      agents.length ? `${count(agents.length, "agent")} running` : "",
      commands.length ? count(commands.length, "command") + (runs.length || agents.length ? "" : " in background") : "",
    ].filter(Boolean).join(" · ");
  });
  /** One thing running: what it is and does. More: their names. */
  const detail = $derived.by(() => {
    if (agents.length === 1) return [typeOf(chat.toolRow(agents[0].toolId)) || agents[0].name, step(agents[0])].filter(Boolean).join(" · ");
    if (agents.length) return agents.map((r) => r.name).join(", ");
    if (runs.length) return runs.map((t) => t.wf?.name ?? "Workflow").join(", ");
    return commands.map((r) => r.name).join(", ");
  });
  const oldest = $derived(Math.min(...[...(agents.length ? agents : runs.length ? [] : commands)].map((r) => r.startedAt), ...runs.map((t) => t.wf?.startedAt ?? Infinity)));

  $effect(() => {
    if (!total) open = false;
  });

  async function jump(card: "wf" | "cu-tool", toolId: string | undefined, block: ScrollLogicalPosition) {
    open = false;
    if (!toolId) return;
    await revealTool(toolId);
    document.getElementById(`${card}-${toolId}`)?.scrollIntoView({ behavior: "smooth", block });
  }
</script>

{#snippet ring()}
  <svg class="tt-spin cu-wf-ring" viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round"><path d="M8 1.5a6.5 6.5 0 1 1-4.6 1.9" /></svg>
{/snippet}

{#if total}
  <div class="cu-run-wrap">
    {#if open}
      <div class="cu-pop" role="dialog" aria-label="Running in the background">
        {#each runs as t (t.id)}
          {@const live = t.wf?.agents.filter(agentRunning) ?? []}
          <button class="cu-pop-wf" onclick={() => jump("wf", t.id, "start")}>
            <span class="cu-pop-name">{t.wf?.name ?? "Workflow"}</span>
            <span class="cu-faint">{live.length} active</span>
          </button>
          {#each live as a (a.agentId ?? a.index)}
            <button class="cu-pop-agent" onclick={() => jump("wf", t.id, "start")}>
              {@render ring()}
              <span class="cu-pop-label">{a.label}</span>
              <span class="cu-pop-line">{agentLine(a)}</span>
            </button>
          {:else}
            <div class="cu-pop-agent cu-faint">Between agents…</div>
          {/each}
        {/each}
        {#each agents as r (r.id)}
          <button class="cu-pop-agent" onclick={() => jump("cu-tool", r.toolId, "center")}>
            {@render ring()}
            <span class="cu-pop-label" title={typeOf(chat.toolRow(r.toolId))}>{r.name}</span>
            <span class="cu-pop-line">{step(r)}</span>
            <span class="cu-run-time">{since(r.startedAt)}</span>
          </button>
        {/each}
        {#each commands as r (r.id)}
          <button class="cu-pop-agent" onclick={() => jump("cu-tool", r.toolId, "center")}>
            <span class="cu-run-dot"></span>
            <span class="cu-pop-label">{r.name}</span>
            <span class="cu-pop-line">command</span>
            <span class="cu-run-time">{since(r.startedAt)}</span>
          </button>
        {/each}
      </div>
    {/if}
    <button class="cu-run" class:quiet={!chat.agentsRunning && !runs.length} onclick={() => (open = !open)} aria-expanded={open}>
      {#if chat.agentsRunning || runs.length}{@render ring()}{:else}<span class="cu-run-dot"></span>{/if}
      <span class="cu-run-head">{headline}</span>
      <span class="cu-run-detail">{detail}</span>
      {#if Number.isFinite(oldest)}<span class="cu-run-time">{since(oldest)}</span>{/if}
      <span class="cu-chev" class:open>›</span>
    </button>
  </div>
{/if}
