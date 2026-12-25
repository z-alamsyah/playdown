<script lang="ts">
  import { confirm } from "@tauri-apps/plugin-dialog";
  import { agentcfg } from "./store.svelte";

  // The pane only mounts this while the dialog is open.
  const d = $derived(agentcfg.rule!);
  const project = $derived(d.root !== null);
  const all = $derived(agentcfg.scan?.agents ?? []);
  const shown = $derived(all.filter((a) => agentcfg.showAll || a.present));
  /** An edit is saved for everyone who had the rule when the dialog opened. */
  const holders = $derived(all.filter((a) => d.agents[a.id]));
  const chosen = $derived(shown.filter((a) => d.agents[a.id] && !a.rules_locked));
  const typed = $derived(d.row ? d.body !== (d.row.body ?? "") : d.title.trim() !== "" || d.body.trim() !== "");
  const ready = $derived(
    !d.saving && d.title.trim() !== "" && d.body.trim() !== "" && (d.row ? typed : chosen.length > 0),
  );

  let titleEl: HTMLInputElement | undefined = $state();
  let textEl: HTMLTextAreaElement | undefined = $state();
  $effect(() => {
    (titleEl ?? textEl)?.focus();
  });

  /** What was typed is not thrown away by a stray click or key. */
  async function close() {
    if (d.saving) return;
    if (typed && !(await confirm("Discard what you typed?", { title: "Agent setup", okLabel: "Discard" }))) return;
    agentcfg.closeRule();
  }

  function onKey(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.preventDefault();
      void close();
    } else if (e.key === "Enter" && (e.metaKey || e.ctrlKey) && ready) {
      e.preventDefault();
      void agentcfg.saveRule();
    }
  }
</script>

<svelte:window onkeydown={onKey} />

<div class="modal-backdrop" role="presentation"></div>
<div class="modal ac-rule" role="dialog" aria-modal="true" aria-label={d.row ? "Edit a rule" : "Add a rule"}>
  <div class="modal-header">
    <h2>{d.row ? `Edit the rule "${d.row.name}"` : "Add a rule"}</h2>
    <button class="link-btn" disabled={d.saving} onclick={close}>Close</button>
  </div>
  <div class="modal-body">
    {#if !d.row}
      <label class="ac-field" for="ac-rule-title">Title</label>
      <input
        id="ac-rule-title"
        bind:this={titleEl}
        class="setting-input"
        type="text"
        value={d.title}
        oninput={(e) => (d.title = e.currentTarget.value)}
        placeholder="For example: Commit messages"
        maxlength="120"
        autocomplete="off"
        disabled={d.saving}
      />
    {/if}
    <label class="ac-field" for="ac-rule-text">Text</label>
    <textarea
      id="ac-rule-text"
      bind:this={textEl}
      class="setting-input ac-rule-text"
      value={d.body}
      oninput={(e) => (d.body = e.currentTarget.value)}
      placeholder="What the agent should do, in plain words or Markdown."
      spellcheck="false"
      disabled={d.saving}
    ></textarea>
    <p class="muted small">
      The rule is saved as a "## " section with this title. Lines that start with "# " or "## " cannot be part of the
      text: they would start another section.
    </p>

    {#if d.row}
      <p class="ac-why">
        Saved for {holders.map((a) => a.name).join(", ")}. To give the rule to another agent, click its mark in the
        table.
      </p>
    {:else}
      <span class="ac-field" id="ac-rule-for">For</span>
      <div class="ac-rule-agents" role="group" aria-labelledby="ac-rule-for">
        {#each shown as a (a.id)}
          <label class="ac-all" title={a.rules_locked ?? ""}>
            <input
              type="checkbox"
              checked={!!d.agents[a.id] && !a.rules_locked}
              disabled={!!a.rules_locked || d.saving}
              onchange={(e) => (d.agents[a.id] = e.currentTarget.checked)}
            />
            {a.name}
          </label>
        {/each}
      </div>
      {#if project}
        <p class="ac-why">
          In a project the rule goes to AGENTS.md, which these agents share. With Claude Code chosen, its own file gets
          the line @AGENTS.md if it does not read AGENTS.md yet. The steps are shown before anything is written.
        </p>
      {/if}
    {/if}

    {#if d.error}<p class="ac-band bad">{d.error}</p>{/if}
    <div class="ac-rule-foot">
      <button class="btn-secondary" disabled={d.saving} onclick={close}>Cancel</button>
      <button class="btn-primary" disabled={!ready} onclick={() => agentcfg.saveRule()}>
        {d.saving ? "Saving…" : d.row ? "Save…" : "Add rule…"}
      </button>
    </div>
  </div>
</div>
