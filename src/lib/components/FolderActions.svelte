<script lang="ts">
  // The buttons of one side of the explorer: new file, new folder, refresh and
  // close for the folder open there, and open another one.
  import { device } from "../device";
  import { servers } from "../stores/servers.svelte";
  import { workspace, type OpenFolder } from "../stores/workspace.svelte";
  import { closeFolder, promptNewEntry, selectedDir } from "../fileActions";

  let { folder }: { folder: OpenFolder } = $props();

  const here = $derived(folder === workspace.local);
</script>

<div class="sidebar-actions">
  {#if folder.root}
    <button class="icon-btn" title="New file" onclick={() => promptNewEntry(selectedDir(folder)!, false)} aria-label="New file">
      <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
        <path d="M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z" />
        <path d="M14 2v5h5" />
        <path d="M12 11v6" /><path d="M9 14h6" />
      </svg>
    </button>
    <button class="icon-btn" title="New folder" onclick={() => promptNewEntry(selectedDir(folder)!, true)} aria-label="New folder">
      <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
        <path d="M4 20h16a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.66-.9l-.82-1.2A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13c0 1.1.9 2 2 2Z" />
        <path d="M12 10v6" /><path d="M9 13h6" />
      </svg>
    </button>
    <button class="icon-btn" title="Refresh" onclick={() => folder.refresh()} aria-label="Refresh">
      <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
        <path d="M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8" />
        <path d="M21 3v5h-5" />
        <path d="M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16" />
        <path d="M8 16H3v5" />
      </svg>
    </button>
    {#if !device.remote}
      <button class="icon-btn" title="Close folder" onclick={() => closeFolder(folder)} aria-label="Close folder">
        <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
          <path d="M4 20h16a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.66-.9l-.82-1.2A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13c0 1.1.9 2 2 2Z" />
          <path d="m9.5 10.5 5 5" /><path d="m14.5 10.5-5 5" />
        </svg>
      </button>
    {/if}
  {/if}
  <!-- A device switches projects from its own screens, not here. -->
  {#if !device.remote}
    <button
      class="icon-btn"
      title={here ? "Open folder (⌘O)" : "Open a folder on the server"}
      onclick={() => (here ? void workspace.openFolder() : servers.askFolder())}
      aria-label="Open folder"
    >
      <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
        <path d="m6 14 1.5-2.9A2 2 0 0 1 9.24 10H20a2 2 0 0 1 1.94 2.5l-1.54 6a2 2 0 0 1-1.95 1.5H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h3.9a2 2 0 0 1 1.69.9l.81 1.2a2 2 0 0 0 1.67.9H18a2 2 0 0 1 2 2v2" />
      </svg>
    </button>
  {/if}
</div>
