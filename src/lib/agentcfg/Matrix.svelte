<script lang="ts">
  import type { AgentInfo, Cell, CellState, Kind, Place, Row } from "./types";
  import { agentcfg } from "./store.svelte";
  import { groups } from "../stores/groups.svelte";
  import { ui } from "../stores/ui.svelte";
  import { reveal, REVEAL_LABEL } from "../reveal";

  let {
    rows,
    agents,
    kind,
    home,
    empty,
  }: { rows: Row[]; agents: AgentInfo[]; kind: Kind; home: string; empty: string } = $props();

  const GLYPH: Record<CellState, string> = { on: "●", off: "○", differs: "≠", unknown: "?" };
  const READS: Record<CellState, string> = {
    on: "reads it",
    off: "does not read it",
    differs: "reads a copy with different content",
    unknown: "may or may not read it",
  };
  /** The subagent preview is cut at this many characters by the backend. */
  const PREVIEW = 300;

  // A column is an agent plus its position in every row's cells.
  const cols = $derived(
    agents.map((agent, at) => ({ agent, at })).filter((c) => agentcfg.showAll || c.agent.present),
  );
  // Skills that Claude Code manages itself sit in a folded group at the end.
  const managed = (r: Row) => r.source?.kind === "plugin" || r.source?.kind === "synced";
  const own = $derived(rows.filter((r) => !managed(r)));
  const theirs = $derived(rows.filter(managed));

  const short = (path: string) =>
    home && path.startsWith(home + "/") ? "~" + path.slice(home.length) : path;

  function cellTitle(agent: AgentInfo, cell: Cell): string {
    let text = `${agent.name} ${READS[cell.state]}`;
    if (cell.via === "claude") text += ", through Claude Code's file";
    return cell.locked ? `${text}. ${cell.locked}` : `${text}.`;
  }

  // Skills and rules can be changed from here. Subagents are shown only, and
  // so are the skills that Claude Code manages itself.
  const canChange = (row: Row) => kind !== "subagents" && !row.read_only;
  const rules = $derived(kind === "rules");
  const HINT: Record<CellState, string> = {
    on: "Click to take it away.",
    off: "Click to add it.",
    differs: "Click to see the copies.",
    unknown: "Click to add it.",
  };

  function clickCell(row: Row, agent: AgentInfo, cell: Cell) {
    if (cell.state === "differs") {
      // Which copy wins is the user's call: show them.
      const key = `${kind}:${row.id}`;
      if (!agentcfg.open[key]) agentcfg.toggleRow(key);
      return;
    }
    const on = cell.state !== "on";
    if (rules) {
      // The text that is added is the one on screen, named by its mark.
      void agentcfg.act(
        { do: "rule_set", title: row.name, agent: agent.id, on, text: on ? agentcfg.mainMark(row) : undefined },
        on ? `Add the rule "${row.name}" for ${agent.name}?` : `Remove the rule "${row.name}" for ${agent.name}?`,
      );
      return;
    }
    void agentcfg.act(
      { do: "skill_set", name: row.name, agent: agent.id, on },
      on ? `Give ${row.name} to ${agent.name}?` : `Take ${row.name} away from ${agent.name}?`,
      row,
    );
  }

  const differs = (row: Row) => row.places.some((p) => p.variant > 0);

  /** The main copy next to this one: SKILL.md of a skill, the text of a rule. */
  function compare(row: Row, p: Place) {
    if (rules) {
      void agentcfg.ruleCompare(row, p);
      return;
    }
    const main = row.places.find((m) => m.variant === 0 && !m.broken);
    if (main) groups.openDiff(`${main.path}/SKILL.md`, `${p.path}/SKILL.md`);
  }

  function keep(row: Row, p: Place) {
    if (rules) {
      void agentcfg.act(
        { do: "rule_keep", title: row.name, text: p.mark ?? "" },
        `Give this text of "${row.name}" to every agent that has the rule?`,
      );
      return;
    }
    void agentcfg.act(
      { do: "skill_keep", name: row.name, keep: p.variant },
      `Keep this copy of ${row.name} and drop the others?`,
      row,
    );
  }

  // The shown agents whose rule file can be changed, and whether one of them
  // does not have the row's main text yet.
  const free = (row: Row) => cols.filter((c) => !row.cells[c.at].locked);
  const lacking = (row: Row) => free(row).some((c) => row.cells[c.at].state !== "on");

  function giveAll(row: Row) {
    const to = free(row);
    void agentcfg.act(
      { do: "rule_put", title: row.name, body: row.body ?? "", agents: to.map((c) => c.agent.id) },
      `Give the rule "${row.name}" to ${to.map((c) => c.agent.name).join(", ")}?`,
    );
  }

  async function open(p: Place) {
    try {
      await groups.openFile(kind === "skills" ? `${p.path}/SKILL.md` : p.path);
      // The same short wait as search results: the pane has to mount first.
      if (p.line) setTimeout(() => groups.scrollToLine(p.line! - 1), 80);
    } catch (e) {
      ui.flash(`Couldn't open it: ${e}`);
    }
  }
</script>

{#snippet rowView(row: Row)}
  {@const key = `${kind}:${row.id}`}
  {@const isOpen = !!agentcfg.open[key]}
  <tr class="ac-row" class:open={isOpen}>
    <td class="ac-name">
      <button class="ac-rowbtn" aria-expanded={isOpen} onclick={() => agentcfg.toggleRow(key)}>
        <svg class="ac-chev" width="10" height="10" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="3" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m9 6 6 6-6 6" /></svg>
        <span class="ac-title">{row.name}</span>
        {#if row.source?.kind === "plugin"}<span class="ac-tag">{row.source.label}</span>{/if}
        {#if row.source?.kind === "synced"}<span class="ac-tag">claude.ai</span>{/if}
        {#if row.read_only && !managed(row)}<span class="ac-tag">shown only</span>{/if}
        {#if row.description}<span class="ac-desc">{row.description}</span>{/if}
      </button>
    </td>
    {#each cols as c (c.agent.id)}
      {@const cell = row.cells[c.at]}
      <td class="ac-cell">
        <!-- Not `disabled` when it cannot be changed: a disabled button
             shows no tooltip and cannot be reached with the keyboard. -->
        {#if canChange(row) && !cell.locked}
          <button
            class="ac-dot act s-{cell.state}"
            class:via={!!cell.via}
            aria-label="{row.name}, {cellTitle(c.agent, cell)} {HINT[cell.state]}"
            title="{cellTitle(c.agent, cell)} {HINT[cell.state]}"
            onclick={() => clickCell(row, c.agent, cell)}
          >{GLYPH[cell.state]}</button>
        {:else}
          <button
            class="ac-dot s-{cell.state}"
            class:via={!!cell.via}
            aria-disabled="true"
            aria-label="{row.name}, {cellTitle(c.agent, cell)}"
            title={cellTitle(c.agent, cell)}
          >{GLYPH[cell.state]}</button>
        {/if}
      </td>
    {/each}
  </tr>
  {#if isOpen}
    <tr class="ac-detail">
      <td colspan={cols.length + 1}>
        {#if row.read_only}<p class="ac-why">{row.read_only}</p>{/if}
        {#if row.source?.kind === "skills-cli"}
          <p class="ac-why">Installed with the skills CLI from {row.source.label}.</p>
        {:else if row.source?.kind === "repo"}
          <p class="ac-why">Installed here from {row.source.label}.</p>
        {/if}
        {#if canChange(row) && differs(row)}
          {#if rules}
            <p class="ac-why">The agents do not have the same text for this rule. Keep one: it replaces the others, in the files that hold them.</p>
          {:else}
            <p class="ac-why">The copies do not have the same content. Keep one: the others go to the Trash, and every agent that reads this skill now reads the kept one.</p>
          {/if}
        {/if}
        <ul class="ac-places">
          {#each row.places as p (p.path + ":" + (p.line ?? 0))}
            <li>
              <span class="ac-path" title={p.path}>{short(p.path)}{p.line ? `:${p.line}` : ""}</span>
              {#if p.broken}
                <span class="ac-tag bad">link to a folder that is gone</span>
              {:else if p.link_to}
                <span class="ac-tag">link to {short(p.link_to)}</span>
              {/if}
              {#if p.variant > 0}<span class="ac-tag warn">{rules ? "different text" : "different content"}</span>{/if}
              {#if p.note}<span class="ac-tag">{p.note}</span>{/if}
              {#if !p.broken}<button class="link-btn" onclick={() => open(p)}>Open</button>{/if}
              <button class="link-btn" onclick={() => reveal(p.path)}>{REVEAL_LABEL}</button>
              {#if canChange(row) && differs(row) && !p.broken}
                {#if p.variant > 0}<button class="link-btn" onclick={() => compare(row, p)}>{rules ? "Compare with the main text" : "Compare with the main copy"}</button>{/if}
                <button class="link-btn" onclick={() => keep(row, p)}>{rules ? "Keep this text" : "Keep this one"}</button>
              {/if}
            </li>
          {/each}
        </ul>
        {#if row.body}
          <pre class="ac-body">{row.body}{kind === "subagents" && row.body.length >= PREVIEW ? "…" : ""}</pre>
        {/if}
        {#if rules && canChange(row)}
          <div class="ac-acts">
            {#if agentcfg.ruleHolders(row).length}
              <button
                class="btn-secondary"
                title="Change the text for every agent that has this rule"
                onclick={() => agentcfg.openRule(row)}
              >Edit…</button>
            {/if}
            {#if lacking(row)}
              <button
                class="btn-secondary"
                title="Every agent in the table gets this rule, with the text shown here"
                onclick={() => giveAll(row)}
              >Give to all agents shown…</button>
            {/if}
            <button
              class="btn-secondary"
              onclick={() => agentcfg.act({ do: "rule_delete", title: row.name }, `Delete the rule "${row.name}" for every agent?`)}
            >Delete…</button>
          </div>
        {/if}
        {#if kind === "skills"}
          <div class="ac-acts">
            {#if canChange(row)}
              {#if row.source?.kind === "repo" || row.source?.kind === "skills-cli"}
                <button
                  class="btn-secondary"
                  title="Fetch {row.source.label} again and show what changed"
                  onclick={() => agentcfg.openRepo(row.source?.label)}
                >Update from its repository…</button>
              {/if}
              <button
                class="btn-secondary"
                onclick={() => agentcfg.act({ do: "skill_delete", name: row.name }, `Delete ${row.name} for every agent?`, row)}
              >Delete…</button>
            {:else if managed(row)}
              <button
                class="btn-secondary"
                title="The other agents read the shared folder"
                onclick={() => agentcfg.act({ do: "skill_adopt", row: row.id }, `Copy ${row.name} to the shared skills folder?`)}
              >Copy to the shared folder…</button>
            {/if}
          </div>
        {/if}
      </td>
    </tr>
  {/if}
{/snippet}

<table class="ac-table">
  <thead>
    <tr>
      <th class="ac-name" scope="col">Name</th>
      {#each cols as c (c.agent.id)}
        {@const lock = kind === "rules" ? c.agent.rules_locked : null}
        <th scope="col" class:absent={!c.agent.present} title={lock ?? `Config folder: ${short(c.agent.dir)}`}>
          {c.agent.name}
          {#if lock}
            <svg class="ac-lock" width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-label="Locked"><rect x="4" y="11" width="16" height="10" rx="2" /><path d="M8 11V7a4 4 0 0 1 8 0v4" /></svg>
          {/if}
        </th>
      {/each}
    </tr>
  </thead>
  <tbody>
    {#each own as row (row.id)}
      {@render rowView(row)}
    {/each}
    {#if own.length === 0}
      <tr class="ac-empty"><td colspan={cols.length + 1}>{empty}</td></tr>
    {/if}
    {#if theirs.length}
      <tr class="ac-group">
        <td colspan={cols.length + 1}>
          <button
            class="ac-rowbtn"
            aria-expanded={agentcfg.showManaged}
            onclick={() => (agentcfg.showManaged = !agentcfg.showManaged)}
          >
            <svg class="ac-chev" class:down={agentcfg.showManaged} width="10" height="10" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="3" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m9 6 6 6-6 6" /></svg>
            <span class="ac-title">Managed by Claude Code ({theirs.length})</span>
            <span class="ac-desc">From your claude.ai account or a plugin. Shown only.</span>
          </button>
        </td>
      </tr>
      {#if agentcfg.showManaged}
        {#each theirs as row (row.id)}
          {@render rowView(row)}
        {/each}
      {/if}
    {/if}
  </tbody>
</table>
