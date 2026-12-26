<script lang="ts">
  // One side of the explorer: the folder open on this computer, or on the
  // server. With both on screen (`head`) each has its own header, folds by
  // itself and scrolls by itself.
  import { workspace, type OpenFolder } from "../stores/workspace.svelte";
  import { servers, shortHost } from "../stores/servers.svelte";
  import { drag } from "../stores/drag.svelte";
  import { ui } from "../stores/ui.svelte";
  import { moveEntries } from "../fileActions";
  import { splitRemote } from "../tauri/fs";
  import FileTree from "./FileTree.svelte";
  import FolderActions from "./FolderActions.svelte";

  let { folder, head = false }: { folder: OpenFolder; head?: boolean } = $props();

  const at = $derived(splitRemote(folder.root));
  /** The server this side is on; null = this computer. */
  const host = $derived(folder === workspace.local ? null : (at?.host ?? servers.host));
  let folded = $state(false);

  // Asked to show a file in here (explorerReveal.ts): not while folded.
  $effect(() => {
    if (ui.revealTarget && folder.holds(ui.revealTarget)) folded = false;
  });

  // The destination folder is resolved on every pointer move (see dnd.ts) and
  // published on the drag store, so the highlight and this drop always agree.
  function onUp() {
    const d = drag.data;
    if (d?.kind === "node" && drag.dropPath) void moveEntries(d.paths ?? [d.path], drag.dropPath);
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="explorer-root" class:own-head={head} class:folded={head && folded} data-root={folder.root} onpointerup={onUp}>
  {#if head}
    <div class="root-head">
      <button
        class="side-sec-toggle"
        aria-expanded={!folded}
        title={at ? `${at.path} on ${at.host}` : (folder.root ?? "")}
        onclick={() => (folded = !folded)}
      >
        <svg class="side-chev" width="10" height="10" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="3" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m9 6 6 6-6 6" /></svg>
        <span class="srv-badge" class:here={!host}>{host ? shortHost(host) : "Local"}</span>
        <span class="root-name">{folder.root ? folder.name : "no folder open"}</span>
      </button>
      <FolderActions {folder} />
    </div>
  {/if}
  <div class="tree" class:root-drop={drag.dropPath !== null && drag.dropPath === folder.root}>
    {#if folder.loading}
      <div class="muted">Loading…</div>
    {:else if !folder.root}
      <div class="muted">
        {#if host}
          <button class="link-btn" onclick={() => servers.askFolder()}>Open a folder</button> on {shortHost(host)}.
        {:else}
          Open a folder, or drag one onto the window.
        {/if}
      </div>
    {:else if folder.error}
      <div class="muted">Can't show this folder: {folder.error}</div>
    {:else if folder.tree.length === 0}
      <div class="muted">No markdown files found.</div>
    {:else}
      <FileTree nodes={folder.tree} depth={0} />
      {#if folder.truncated}
        <div class="muted small tree-note">This folder is very large: only part of it is shown.</div>
      {/if}
    {/if}
  </div>
</div>
