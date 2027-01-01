<script lang="ts">
  import { getContext, onMount } from "svelte";
  import { render, ensureHighlighter } from "../markdown/render";
  import { markPaths } from "./links";

  // Playdown's own renderer (raw HTML off) and .markdown-body styles.
  // `cont`: goes on from the block above it (StreamText).
  let { text, cont = false }: { text: string; cont?: boolean } = $props();

  let highlighted = $state(false);
  onMount(() => {
    void ensureHighlighter().then(() => (highlighted = true));
  });

  const html = $derived.by(() => {
    void highlighted; // re-render once code highlighting has loaded
    // linkify turns file names like CLAUDE.md into links (.md is a domain):
    // keep only links written with a scheme.
    return render(text).html.replace(/<a href="https?:\/\/([^"]+)">\1<\/a>/g, "$1");
  });

  // Paths that exist on this computer look like links (⌘-click shows them in the file manager).
  const cwd = getContext<(() => string) | undefined>("cu-cwd");
  let box: HTMLElement | undefined = $state();
  $effect(() => {
    void html;
    const el = box;
    const dir = cwd?.();
    if (!el || !dir) return;
    // A message streams in token by token: wait for it to settle.
    const timer = setTimeout(() => void markPaths(el, dir), 250);
    return () => clearTimeout(timer);
  });
</script>

<!-- Link clicks are handled by the transcript (links.ts). -->
<div class="markdown-body cu-md" class:cu-cont={cont} bind:this={box}>{@html html}</div>
