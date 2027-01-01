<script lang="ts">
  import { onDestroy } from "svelte";
  import Markdown from "./Markdown.svelte";
  import { blocks } from "./settled";

  // A reply while it is being written. Text arrives many times a second: it is
  // drawn at most 12 times, and only its last block is rendered again.
  let { text }: { text: string } = $props();

  const EVERY_MS = 80;
  // svelte-ignore state_referenced_locally
  let shown = $state(text);
  let last = performance.now();
  let timer: ReturnType<typeof setTimeout> | undefined;

  function draw() {
    timer = undefined;
    last = performance.now();
    shown = text;
  }
  $effect(() => {
    void text;
    timer ??= setTimeout(draw, Math.max(0, EVERY_MS - (performance.now() - last)));
  });
  onDestroy(() => clearTimeout(timer));

  const parts = $derived(blocks(shown));
</script>

{#each parts as p, i (i)}<Markdown text={p} cont={i > 0} />{/each}
