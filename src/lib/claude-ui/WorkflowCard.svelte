<script lang="ts">
  import { tick } from "svelte";
  import type { ToolRow } from "./model.svelte";
  import type { ClaudeUiSession } from "./session.svelte";
  import { keptState } from "./kept.svelte";
  import { agentFailed, agentLine, agentNumbers, agentRunning, fmtTokens, phaseView, shortDuration, wfRunning, type WfAgent } from "./workflow";

  // A Workflow call: its phases, its agents and what each is doing (see
  // workflow.ts for where that comes from).
  let { tool, session }: { tool: ToolRow; session: ClaudeUiSession } = $props();

  const MAX_SHOWN = 3;

  // svelte-ignore state_referenced_locally
  const kept = keptState(tool, () => ({
    open: true,
    phasesOpen: false,
    everyAgent: false,
    /** Agent rows opened / closed by hand (by index); running agents start open. */
    toggled: {} as Record<number, boolean>,
    allShown: {} as Record<number, boolean>,
  }));
  const { toggled, allShown } = kept;
  const open = $derived(kept.open);
  const phasesOpen = $derived(kept.phasesOpen);
  const everyAgent = $derived(kept.everyAgent);
  let now = $state(Date.now());

  const wf = $derived(tool.wf);
  const running = $derived(wfRunning(wf));
  const view = $derived(wf ? phaseView(wf) : null);
  const agents = $derived(wf?.agents ?? []);
  const shown = $derived(everyAgent || agents.length <= MAX_SHOWN + 1 ? agents : agents.slice(-MAX_SHOWN));
  const hidden = $derived(agents.length - shown.length);
  const live = $derived(agents.filter(agentRunning));
  const doing = $derived.by(() => {
    const a = [...live].reverse().find((x) => x.steps?.length);
    return a ? `${a.phase ?? a.label}: ${a.steps![a.steps!.length - 1].text}` : "";
  });
  const elapsed = $derived(wf?.ms ?? (wf?.startedAt ? (wf.endedAt ?? now) - wf.startedAt : 0));

  // A resumed chat: fill the run from its files once.
  $effect(() => {
    if (wf && !wf.loaded && !running && tool.done) void session.loadWorkflow(tool);
  });
  $effect(() => {
    if (!running) return;
    const t = setInterval(() => (now = Date.now()), 1000);
    return () => clearInterval(t);
  });

  const isOpen = (a: WfAgent) => toggled[a.index] ?? (running && agentRunning(a) && live.length <= 2);

  function toggleAgent(a: WfAgent) {
    const next = !isOpen(a);
    toggled[a.index] = next;
    if (next && !a.steps?.length) void session.loadAgentSteps(tool, a, false);
  }

  async function showAll(a: WfAgent, box: HTMLElement | null) {
    allShown[a.index] = !allShown[a.index];
    if (!allShown[a.index]) return;
    await session.loadAgentSteps(tool, a, true);
    await tick();
    const list = box?.querySelector(".cu-wf-all");
    if (list) list.scrollTop = list.scrollHeight;
  }

  const counts = $derived.by(() => {
    const c = { run: 0, done: 0, failed: 0 };
    for (const a of agents) {
      if (agentRunning(a)) c.run++;
      else if (agentFailed(a)) c.failed++;
      else c.done++;
    }
    return c;
  });

  const statusWord = $derived(
    running ? "Started in the background" : wf?.status === "completed" ? "Completed" : wf?.status === "unknown" ? "Not finished in this session" : wf?.status ? wf.status[0].toUpperCase() + wf.status.slice(1) : "",
  );
</script>

{#snippet ring(state: "run" | "ok" | "err" | "idle")}
  {#if state === "run"}
    <svg class="tt-spin cu-wf-ring" viewBox="0 0 16 16" width="11" height="11" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round"><path d="M8 1.5a6.5 6.5 0 1 1-4.6 1.9" /></svg>
  {:else}
    <span class="cu-wf-dot {state}"></span>
  {/if}
{/snippet}

<div class="cu-tool cu-wf" id="wf-{tool.id}" class:err={wf?.status === "failed"}>
  <button class="cu-tool-head" onclick={() => (kept.open = !open)} aria-expanded={open} title={String(tool.input?.scriptPath ?? "")}>
    <span class="cu-tool-state">{@render ring(running ? "run" : wf?.status === "failed" ? "err" : wf?.status === "completed" ? "ok" : "idle")}</span>
    <span class="cu-tool-verb">Workflow</span>
    <span class="cu-tool-detail">{[wf?.name, wf?.taskId].filter(Boolean).join(" · ") || "starting…"}</span>
    <span class="cu-tool-note">
      {agents.length ? `${agents.length} agent${agents.length === 1 ? "" : "s"}` : ""}{elapsed >= 1000 ? ` · ${shortDuration(elapsed)}` : ""}{wf?.tokens ? ` · ${fmtTokens(wf.tokens)} tokens` : ""}
    </span>
    <span class="cu-chev" class:open>›</span>
  </button>

  {#if open && wf}
    {#if running && doing}
      <div class="cu-wf-doing">{doing}</div>
    {/if}

    {#if view && view.phases.length}
      {@const cur = view.current >= 0 ? view.phases[view.current] : null}
      <div class="cu-wf-phases" class:open={phasesOpen}>
        <button class="cu-wf-phline" onclick={() => (kept.phasesOpen = !phasesOpen)} aria-expanded={phasesOpen}>
          {@render ring(cur?.state === "now" ? "run" : cur?.state === "failed" ? "err" : cur ? "ok" : "idle")}
          <span class="cu-wf-phtext">
            <b>{view.current >= 0 ? `Phase ${view.current + 1} of ${view.phases.length}` : `${view.phases.length} phase${view.phases.length === 1 ? "" : "s"}`}</b>{cur ? ` · ${cur.title}` : ""}{view.next ? ` · next: ${view.next}` : ""}
          </span>
          <svg class="cu-wf-phchev" width="12" height="12" viewBox="0 0 12 12" aria-hidden="true"><path d="M4 2.5 7.5 6 4 9.5" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" /></svg>
        </button>
        {#if phasesOpen}
          <div class="cu-wf-steps-row">
            {#each view.phases as p, n (n)}
              {#if n}<span class="cu-wf-arrow">→</span>{/if}
              <span class="cu-wf-phase {p.state}">{p.state === "done" ? "✓ " : p.state === "now" ? "● " : p.state === "failed" ? "✕ " : p.state === "stopped" ? "■ " : ""}{p.title}</span>
            {/each}
          </div>
        {/if}
      </div>
    {/if}

    {#if agents.length}
      <div class="cu-wf-agents">
        {#if hidden > 0}
          <button class="cu-wf-more" onclick={() => (kept.everyAgent = true)}>Show {hidden} earlier agent{hidden === 1 ? "" : "s"}</button>
        {/if}
        {#each shown as a (a.agentId ?? a.index)}
          {@const opened = isOpen(a)}
          <div class="cu-wf-agent" class:open={opened}>
            <button class="cu-wf-arow" onclick={() => toggleAgent(a)} aria-expanded={opened}>
              {@render ring(agentRunning(a) ? (running ? "run" : "idle") : agentFailed(a) ? "err" : "ok")}
              <span class="cu-wf-aname">
                <span class="cu-wf-label">{a.label}</span>{#if a.type}<span class="cu-wf-type">{a.type}</span>{/if}
                {#if !opened}<span class="cu-wf-aline" class:bad={agentFailed(a)}>{agentLine(a)}</span>{/if}
              </span>
              <span class="cu-wf-num">{agentNumbers(a, now)}</span>
            </button>
            {#if opened}
              {@const steps = a.steps ?? []}
              <div class="cu-wf-asteps">
                {#if !agentRunning(a)}<div class="cu-wf-aline" class:bad={agentFailed(a)}>{agentLine(a)}</div>{/if}
                {#each steps as s, n (n)}
                  <div class="cu-wf-step" class:now={n === steps.length - 1 && agentRunning(a)}>{s.text}</div>
                {:else}
                  <div class="cu-wf-step cu-faint">{agentRunning(a) ? "Starting…" : "No steps recorded."}</div>
                {/each}
                {#if a.agentId && wf.runId && (a.toolCalls ?? 0) > steps.length}
                  <button class="cu-wf-all-btn" onclick={(e) => void showAll(a, (e.currentTarget as HTMLElement).parentElement)}>
                    {allShown[a.index] ? "Hide steps" : `Show all ${a.toolCalls} steps`}
                  </button>
                  {#if allShown[a.index]}
                    <ol class="cu-wf-all">
                      {#each a.allSteps ?? [] as s, n (n)}<li>{s.text}</li>{:else}<li class="cu-faint">{a.allError ? "Could not read the steps." : a.allSteps ? "No steps recorded." : "Loading…"}</li>{/each}
                    </ol>
                    {#if a.allTruncated}<div class="cu-faint cu-wf-note">The oldest steps are left out.</div>{/if}
                  {/if}
                {/if}
              </div>
            {/if}
          </div>
        {/each}
      </div>
    {:else if running}
      <div class="cu-faint cu-pad cu-wf-pad">Starting agents…</div>
    {/if}

    <div class="cu-wf-foot">
      {statusWord}{wf.taskId && running ? ` · ${wf.taskId}` : ""}
      {#if agents.length}
        · {[counts.run && `${counts.run} running`, counts.done && `${counts.done} done`, counts.failed && `${counts.failed} failed`].filter(Boolean).join(" · ")}
      {/if}
      {#if wf.toolUses}· {wf.toolUses} tool uses{/if}
    </div>
  {/if}
</div>
