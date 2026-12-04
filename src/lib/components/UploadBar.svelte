<script lang="ts">
  import { uploads, size } from "../stores/uploads.svelte";

  const pct = (sent: number, total: number) => (total > 0 ? Math.min(100, (sent / total) * 100) : 0);
</script>

{#if uploads.list.length}
  <div class="uploads">
    {#each uploads.list as u (u.id)}
      <div class="upload" title="To {u.dir} on {u.host}">
        <div class="upload-line">
          <span class="upload-name">Uploading {u.label}</span>
          <button class="upload-cancel" onclick={() => uploads.cancel(u.id)} aria-label="Cancel upload" title="Cancel">×</button>
        </div>
        <div class="upload-track"><div class="upload-fill" style="width: {pct(u.sent, u.total)}%"></div></div>
        <div class="upload-size">{size(u.sent)} of {size(u.total)}</div>
      </div>
    {/each}
  </div>
{/if}
