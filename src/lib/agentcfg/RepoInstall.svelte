<script lang="ts">
  import { invoke } from "@tauri-apps/api/core";
  import { agentcfg } from "./store.svelte";
  import type { RepoFile, RepoSkill } from "./types";
  import { groups } from "../stores/groups.svelte";
  import { ui } from "../stores/ui.svelte";

  /** A long SKILL.md is cut for the screen. */
  const MAX_PREVIEW = 20000;

  // The pane only mounts this while the dialog is open.
  const d = $derived(agentcfg.repo!);
  let opened = $state<Record<string, boolean>>({});
  /** SKILL.md of the opened skills, as plain text: never rendered. */
  let texts = $state<Record<string, string>>({});
  let inputEl: HTMLInputElement | undefined = $state();

  const busy = $derived(d.phase === "fetching" || d.phase === "installing");
  const chosen = $derived(d.listing ? d.listing.skills.filter((s) => d.picks[s.name] && !s.blocked) : []);
  const replaces = $derived(chosen.filter((s) => s.installed).length);

  $effect(() => {
    inputEl?.focus();
  });
  // Another fetch: the texts read before belong to the copy that is gone.
  $effect(() => {
    void d.listing;
    opened = {};
    texts = {};
  });

  async function toggle(s: RepoSkill) {
    opened[s.name] = !opened[s.name];
    if (!opened[s.name] || texts[s.name] !== undefined) return;
    try {
      const text = await invoke<string>("read_file", { path: `${s.dir}/SKILL.md` });
      texts[s.name] = text.length > MAX_PREVIEW ? `${text.slice(0, MAX_PREVIEW)}\n…` : text;
    } catch (e) {
      texts[s.name] = `Couldn't read it: ${e}`;
    }
  }

  function size(n: number): string {
    if (n < 1024) return `${n} B`;
    return n < 1024 * 1024 ? `${(n / 1024).toFixed(1)} KB` : `${(n / 1024 / 1024).toFixed(1)} MB`;
  }

  function installedNote(s: RepoSkill): string {
    const c = s.installed;
    if (!c) return "";
    const n = c.changed.length + c.added.length + c.removed.length;
    if (n === 0) return "installed, same content";
    return `installed, ${n} ${n === 1 ? "file differs" : "files differ"}`;
  }

  function mark(s: RepoSkill, f: RepoFile): string {
    if (s.installed?.changed.includes(f.path)) return "changed";
    if (s.installed?.added.includes(f.path)) return "new";
    return "";
  }

  async function openFile(s: RepoSkill, f: RepoFile) {
    try {
      await groups.openFile(`${s.dir}/${f.path}`);
    } catch (e) {
      ui.flash(`Couldn't open it: ${e}`);
    }
  }

  function onKey(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.preventDefault();
      agentcfg.repoClose();
    }
  }
</script>

<svelte:window onkeydown={onKey} />

<div class="modal-backdrop" role="presentation" onclick={() => agentcfg.repoClose()}></div>
<div class="modal ac-repo" role="dialog" aria-modal="true" aria-label="Install skills from a repository">
  <div class="modal-header">
    <h2>Install skills from a repository</h2>
    <button class="link-btn" disabled={d.phase === "installing"} onclick={() => agentcfg.repoClose()}>Close</button>
  </div>
  <div class="modal-body">
    <form
      class="ac-repo-src"
      onsubmit={(e) => {
        e.preventDefault();
        void agentcfg.repoFetch();
      }}
    >
      <input
        bind:this={inputEl}
        class="setting-input"
        type="text"
        value={d.source}
        oninput={(e) => (d.source = e.currentTarget.value)}
        placeholder="owner/repo, or the address of a git repository"
        aria-label="Repository"
        spellcheck="false"
        autocomplete="off"
        disabled={busy}
      />
      {#if d.phase === "fetching"}
        <button type="button" class="btn-secondary" onclick={() => agentcfg.repoCancel()}>Cancel</button>
      {:else}
        <button type="submit" class="btn-primary" disabled={busy || !d.source.trim()}>Fetch</button>
      {/if}
    </form>
    <p class="muted small">
      {d.phase === "fetching"
        ? "git is fetching a copy…"
        : "Fetch runs git once, to this address. Nothing is installed until you choose below."}
    </p>
    {#if d.error}<p class="ac-band bad">{d.error}</p>{/if}

    {#if d.listing}
      <p class="ac-band">
        Skills are instructions and scripts that your agents follow with your permissions. Read SKILL.md and the
        scripts first. Playdown does not scan them.
      </p>
      <ul class="ac-repo-list">
        {#each d.listing.skills as s (s.name)}
          <li>
            <div class="ac-repo-row">
              <input
                type="checkbox"
                checked={!!d.picks[s.name]}
                disabled={!!s.blocked || busy}
                aria-label="Install {s.name}"
                onchange={(e) => (d.picks[s.name] = e.currentTarget.checked)}
              />
              <button class="ac-rowbtn" aria-expanded={!!opened[s.name]} onclick={() => toggle(s)}>
                <svg class="ac-chev" class:down={opened[s.name]} width="10" height="10" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="3" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m9 6 6 6-6 6" /></svg>
                <span class="ac-title">{s.name}</span>
                {#if s.blocked}
                  <span class="ac-tag bad">cannot be installed</span>
                {:else if s.installed}
                  <span class="ac-tag warn">{installedNote(s)}</span>
                {/if}
                {#if s.description}<span class="ac-desc">{s.description}</span>{/if}
              </button>
            </div>
            {#if opened[s.name]}
              <div class="ac-repo-more">
                {#if s.blocked}<p class="ac-why">{s.blocked}</p>{/if}
                <pre class="ac-body">{texts[s.name] ?? "Reading…"}</pre>
                <ul class="ac-places">
                  {#each s.files as f (f.path)}
                    <li>
                      <span class="ac-path">{f.path}</span>
                      <span class="muted-inline">{size(f.size)}</span>
                      {#if f.link}
                        <span class="ac-tag">a link, not copied</span>
                      {:else}
                        {#if f.script}<span class="ac-tag warn">script</span>{/if}
                        {#if mark(s, f)}<span class="ac-tag">{mark(s, f)}</span>{/if}
                        <button class="link-btn" onclick={() => openFile(s, f)}>Open</button>
                        {#if s.installed?.changed.includes(f.path)}
                          <button
                            class="link-btn"
                            onclick={() => groups.openDiff(`${s.installed!.dir}/${f.path}`, `${s.dir}/${f.path}`)}
                          >View changes</button>
                        {/if}
                      {/if}
                    </li>
                  {/each}
                </ul>
                {#if s.more > 0}
                  <p class="ac-why">And {s.more} more {s.more === 1 ? "file" : "files"}.</p>
                {/if}
                {#if s.installed?.removed.length}
                  <p class="ac-why">Not in this version any more: {s.installed.removed.join(", ")}</p>
                {/if}
              </div>
            {/if}
          </li>
        {/each}
      </ul>

      {#if replaces > 0}
        <label class="ac-all">
          <input
            type="checkbox"
            checked={d.replace}
            disabled={busy}
            onchange={(e) => (d.replace = e.currentTarget.checked)}
          />
          Replace the installed {replaces === 1 ? "copy" : "copies"}. The old {replaces === 1 ? "folder goes" : "folders go"} to
          the Trash.
        </label>
      {/if}
      <div class="ac-repo-foot">
        <span class="muted small">
          New skills go to the shared skills folder, with a link for Claude Code, so every agent reads them. Change
          that per agent in the table afterwards.
        </span>
        <button
          class="btn-primary"
          disabled={busy || chosen.length === 0 || (replaces > 0 && !d.replace)}
          onclick={() => agentcfg.repoInstall()}
        >{d.phase === "installing" ? "Installing…" : chosen.length > 1 ? `Install ${chosen.length} skills` : "Install"}</button>
      </div>
    {/if}
  </div>
</div>
