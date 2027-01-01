<script lang="ts">
  import { onDestroy, onMount, setContext, tick, untrack } from "svelte";
  import { terminal } from "../stores/terminal.svelte";
  import { drag } from "../stores/drag.svelte";
  import type { MenuItem } from "../stores/ui.svelte";
  import { copyText } from "../tauri/clipboard";
  import { claudeUi } from "./store.svelte";
  import { revealItemInDir } from "@tauri-apps/plugin-opener";
  import { chatLinks } from "./links";
  import type { Row } from "./model.svelte";
  import { dayBreak, fmtClock, fmtDuration, fmtFull, localReply, splitAttached } from "./tools";
  import Rows from "./Rows.svelte";
  import PermissionCard from "./PermissionCard.svelte";
  import Composer from "./Composer.svelte";
  import AgentsPill from "./AgentsPill.svelte";
  import CopyButton from "./CopyButton.svelte";
  import { TOP, WINDOW, atTop, drawn, earlier, latest, type Start } from "./window";
  import "./claude-ui.css";

  // A chat-UI Claude session in the terminal stage: same slot, same
  // visible/focused/layout contract as <TerminalView>, so it can be either
  // pane of a split.
  let {
    id,
    visible,
    focused,
    layout = "",
  }: { id: string; visible: boolean; focused: boolean; layout?: string } = $props();

  // svelte-ignore state_referenced_locally
  const session = claudeUi.get(id);
  // The chat text asks this to tell which paths exist in the session's folder.
  setContext("cu-cwd", () => session?.cwd ?? "");

  let scroller = $state<HTMLDivElement>();
  let content = $state<HTMLDivElement>();
  let composer = $state<ReturnType<typeof Composer>>();

  // A forked message goes back in the composer, to edit and send again.
  $effect(() => {
    if (!composer || !session?.draft) return;
    composer.insert(session.draft);
    session.draft = "";
  });

  /** Right-click on one of your messages: what to offer for it. */
  function messageItems(el: HTMLElement): MenuItem[] {
    const key = el.closest<HTMLElement>(".cu-user")?.dataset.turn;
    const turn = key ? session?.chat.turns.find((t) => t.key === key) : undefined;
    if (!session || !turn?.user) return [];
    const { text } = turn.user;
    return [
      { label: "Fork session from here", action: () => void claudeUi.forkFrom(session, turn.key) },
      { label: "Copy message", action: () => void copyText(text) },
    ];
  }
  /** Following new output (kept at the bottom as it arrives). */
  let stick = $state(true);
  let lastTop = 0;
  /** A picture opened full size (data URL), or null. */
  let lightbox = $state<string | null>(null);

  // Stick to the bottom while new output arrives, until you scroll up. Only
  // scrolling up lets go: output that lands between two scroll events also
  // leaves the view short of the bottom for a moment, and reading that as
  // "scrolled away" stopped the chat following a fast reply.
  function onScroll() {
    if (!scroller || !visible) return; // hidden: the messages are off the page
    const top = scroller.scrollTop;
    const gap = scroller.scrollHeight - top - scroller.clientHeight;
    if (top < lastTop - 1 && gap > 2) stick = false;
    else if (gap < 40) stick = true;
    lastTop = top;
    if (!stick && top < NEAR_TOP) void showEarlier();
    schedulePin();
  }

  // Only the end of a long chat is on the page (window.ts), and nothing of a
  // chat that is not shown: messages are what takes the memory.
  const NEAR_TOP = 800;
  let start = $state.raw<Start>(TOP);
  /** Rows to keep when cutting back; grows when they do not fill the pane. */
  let size = WINDOW;
  const turns = $derived(session?.chat.turns ?? []);
  // Before the page is updated, so a long history is never drawn in full.
  $effect.pre(() => {
    const n = drawn(turns, start);
    if (n < 0 || (stick && n > size * 2)) start = latest(turns, size);
  });
  let growing = false;
  /** Draw the rows before the first one, without moving what you are reading. */
  async function showEarlier(from: Start = earlier(turns, start)) {
    if (!scroller || growing || atTop(start)) return;
    growing = true;
    const was = scroller.scrollHeight - scroller.scrollTop;
    start = from;
    await tick();
    if (scroller && !stick) scroller.scrollTop = lastTop = scroller.scrollHeight - was;
    growing = false;
  }
  /** Have a turn (and one of its rows) on the page, to scroll to it. */
  async function reveal(turn: number, row = 0) {
    if (turn < 0) return;
    stick = false;
    if (turn < start.turn || (turn === start.turn && row < start.row)) await showEarlier({ turn, row: 0 });
  }
  /** Have the card of a tool call on the page (AgentsPill jumps to it). */
  function revealTool(id: string) {
    const has = (rows: Row[]): boolean => rows.some((r) => r.kind === "tool" && (r.id === id || has(r.children)));
    return reveal(turns.findIndex((t) => has(t.rows)));
  }

  function toLatest() {
    if (!scroller) return;
    stick = true;
    scroller.scrollTo({ top: scroller.scrollHeight, behavior: "smooth" });
  }
  // Sending a message brings the chat back to the bottom to follow the reply.
  $effect(() => {
    const t = session?.chat.turns.at(-1);
    if (t?.user && !t.done) stick = true;
  });

  // Your message stays pinned at the top once it scrolls out of view, until
  // the next one of yours comes up and pushes it out.
  let pinned = $state<{ key: string; text: string; shift: number } | null>(null);
  let pinH = $state(0);
  let pinRaf = 0;
  function schedulePin() {
    if (!pinRaf) pinRaf = requestAnimationFrame(() => ((pinRaf = 0), updatePin()));
  }
  function updatePin() {
    if (!scroller || !content || !session) return;
    const top = scroller.getBoundingClientRect().top;
    let cur: HTMLElement | null = null;
    let next: HTMLElement | null = null;
    for (const el of content.querySelectorAll<HTMLElement>(".cu-user[data-turn]")) {
      if (el.getBoundingClientRect().bottom <= top + 2) cur = el;
      else {
        next = el;
        break;
      }
    }
    // A turn drawn from its middle has its message above everything here.
    const turn = cur ? turns.find((t) => t.key === cur.dataset.turn) : start.row ? turns[start.turn] : undefined;
    const key = turn?.key;
    if (!key || !turn?.user || turn.user.command) {
      pinned = null;
      return;
    }
    const body = splitAttached(turn.user.text).body.trim();
    const text = body || (turn.user.pics?.length || turn.user.images ? "🖼 Picture" : "Attached files");
    const gap = next ? next.getBoundingClientRect().top - top : Infinity;
    pinned = { key, text, shift: Math.min(0, gap - pinH - 8) };
  }
  // The pin's height is known only after it renders (one or two lines): place it again then.
  $effect(() => {
    void pinH;
    schedulePin();
  });
  async function jumpToPinned() {
    if (pinned) await reveal(turns.findIndex((t) => t.key === pinned?.key));
    const el = pinned && content?.querySelector<HTMLElement>(`.cu-user[data-turn="${CSS.escape(pinned.key)}"]`);
    el?.scrollIntoView({ behavior: "smooth", block: "start" });
  }

  let ro: ResizeObserver | undefined;
  onMount(() => {
    // A picture opened full size hides the message box: Ctrl+C only closes it.
    if (session) {
      session.ctrlC = () => (lightbox ? (lightbox = null) : composer?.ctrlC());
      session.attach = (paths) => void composer?.attach(paths);
    }
    ro = new ResizeObserver(() => {
      if (!scroller || !visible) return;
      if (stick) scroller.scrollTop = scroller.scrollHeight;
      // Too few rows to scroll (small ones, or a tall pane): add some.
      if (!atTop(start) && scroller.scrollHeight < scroller.clientHeight + NEAR_TOP) {
        size += WINDOW;
        void showEarlier();
      }
      schedulePin();
    });
    if (content) ro.observe(content);
    // The pane itself shrinking (a split, the panel resized) must not hide
    // the newest message either.
    if (scroller) ro.observe(scroller);
  });

  // Take the keyboard when asked (tab click, ⌘J, new session), like a terminal.
  $effect(() => {
    void terminal.focusSeq;
    if (focused && visible && !session?.pending.length) void tick().then(() => composer?.focus());
  });
  $effect(() => {
    // Back on screen: where it was, or at the end when following.
    if (visible && scroller) untrack(() => (scroller!.scrollTop = stick ? scroller!.scrollHeight : lastTop));
  });

  // Text sent to "the terminal" (voice, annotations, skills) lands in the
  // composer when this session has the keyboard.
  $effect(() => {
    const req = terminal.pasteReq;
    if (!req || !focused || !visible || !composer) return;
    composer.insert(req.text);
    terminal.consumePaste();
  });

  onDestroy(() => {
    ro?.disconnect();
    if (pinRaf) cancelAnimationFrame(pinRaf);
    if (session) session.ctrlC = session.attach = null;
    void claudeUi.dispose(id);
  });
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="term-view cu-view"
  data-chat={id}
  class:dropping={drag.chatDrop === id}
  class:hidden={!visible}
  class:split-pane={layout !== ""}
  class:focused={layout !== "" && focused}
  style={layout}
  onpointerdown={() => terminal.setActive(id)}
  onfocusin={() => terminal.setActive(id)}
  use:chatLinks={{ cwd: () => session?.cwd ?? "", messageItems }}
>
  {#if lightbox}
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
    <div class="cu-lightbox" onclick={() => (lightbox = null)}>
      <img src={lightbox} alt="Attached, full size" />
    </div>
  {/if}
  {#if session}
    <div class="cu-scroll-wrap">
    {#if pinned && visible}
      <div class="cu-pin-row" style:transform="translateY({pinned.shift}px)">
        <button class="cu-pinned" bind:clientHeight={pinH} onclick={jumpToPinned} title="Go to this message"><span class="cu-pinned-text">{pinned.text}</span></button>
      </div>
    {/if}
    {#if !stick}
      <button class="cu-latest" onclick={toLatest} title="Jump to the latest message and follow new output">
        <svg viewBox="0 0 16 16" width="11" height="11" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M8 3v10M3.5 8.5 8 13l4.5-4.5" /></svg>
        Latest
      </button>
    {/if}
    <div class="cu-scroll" bind:this={scroller} onscroll={onScroll}>
      <div class="cu-content" bind:this={content}>
        {#if visible}
        {#if session.loading}
          <div class="cu-faint cu-center">Loading conversation…</div>
        {:else if session.chat.truncated && atTop(start)}
          <div class="cu-faint cu-center">Earlier messages are not shown.</div>
        {/if}
        {#if !session.chat.turns.length && !session.loading}
          <div class="cu-empty">
            <div class="cu-empty-title">New Claude session</div>
            <div class="cu-faint">in {session.cwd}</div>
            <div class="cu-faint">Type a message below. Claude Code runs on this computer with your usual settings.</div>
          </div>
        {/if}
        {#each turns.slice(start.turn) as t, k (t.key)}
          {@const i = start.turn + k}
          {@const cut = k === 0 ? start.row : 0}
          {@const lr = localReply(t)}
          {@const brk = cut ? null : dayBreak(turns[i - 1]?.at ?? turns[i - 1]?.endAt, t.at ?? t.endAt)}
          {#if brk}<div class="cu-divider cu-day"><span>{brk}</span></div>{/if}
          <div class="cu-turn">
            {#if lr?.label}
              <div class="cu-divider" title={lr.text}><span>{lr.label}</span></div>
            {:else if lr}
              <div class="cu-cmdline">{t.user?.text}</div>
              <div class="cu-notice">{lr.text}</div>
            {:else}
              {#if cut}
                <div class="cu-faint cu-center">Scroll up for the earlier steps.</div>
              {:else if t.user?.command}
                <div class="cu-cmdline">{t.user.text}</div>
              {:else if t.user}
                {@const att = splitAttached(t.user.text)}
                <div class="cu-user" data-turn={t.key}>
                  {#if t.user.pics?.length || att.files.length || t.user.images}
                    <div class="cu-atts">
                      {#each t.user.pics ?? [] as pic, n (n)}
                        <button class="cu-thumb" title="Open full size" onclick={() => (lightbox = `data:${pic.mediaType};base64,${pic.data}`)}>
                          <img src={`data:${pic.mediaType};base64,${pic.data}`} alt="Attached" />
                        </button>
                      {/each}
                      {#if (t.user.images ?? 0) > (t.user.pics?.length ?? 0)}
                        <span class="cu-chip">🖼 {(t.user.images ?? 0) - (t.user.pics?.length ?? 0)}</span>
                      {/if}
                      {#each att.files as f (f.path)}
                        <button class="cu-file" title="Show in folder: {f.path}" onclick={() => void revealItemInDir(f.path).catch(() => {})}>
                          <svg viewBox="0 0 16 16" width="13" height="13" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round"><path d="M4 1.5h5l3 3v10H4z" /><path d="M9 1.5v3h3" /></svg>
                          {f.name}
                        </button>
                      {/each}
                    </div>
                  {/if}
                  {att.body}
                </div>
                <div class="cu-time">
                  {#if t.user.text.trim()}<CopyButton text={t.user.text} title="Copy message" />{/if}
                  {#if t.at}<span title={fmtFull(t.at)}>{fmtClock(t.at)}</span>{/if}
                </div>
              {/if}
              <Rows rows={cut ? t.rows.slice(cut) : t.rows} {session} />
            {/if}
            {#if t.done && !lr}
              {@const reply = t.rows.flatMap((r) => (r.kind === "text" ? [r.text] : [])).join("\n\n").trim()}
              {@const parts = [
                t.endAt ? fmtClock(t.endAt) : "",
                t.result?.durationMs ? fmtDuration(t.result.durationMs) : "",
                t.result?.durationMs && t.result.costUsd ? `$${t.result.costUsd.toFixed(2)} total` : "",
              ].filter(Boolean)}
              {#if parts.length || reply}
                <div class="cu-turn-meta" title={t.endAt ? fmtFull(t.endAt) : undefined}>
                  <!-- Not while this reply is still being written. -->
                  {#if reply && !(session.chat.busy && i === turns.length - 1)}<CopyButton text={reply} title="Copy reply" />{/if}
                  {parts.join(" · ")}
                </div>
              {/if}
            {/if}
          </div>
        {/each}
        {#if session.chat.busy && !session.pending.length}
          <div class="cu-working"><svg class="tt-spin" viewBox="0 0 16 16" width="11" height="11" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round"><path d="M8 1.5a6.5 6.5 0 1 1-4.6 1.9" /></svg> Working…</div>
        {/if}
        {#if session.error}
          <div class="cu-notice error">{session.error}</div>
        {/if}
        {/if}
      </div>
    </div>
    </div>

    <div class="cu-dock">
      {#if session.pending.length}
        {#key session.pending[0].requestId}
          <PermissionCard {session} req={session.pending[0]} active={focused && visible} />
        {/key}
      {/if}
      <AgentsPill {session} {revealTool} />
      <!-- Stays mounted under a request card, so a half-typed message survives. -->
      <Composer bind:this={composer} {session} />
    </div>
  {:else}
    <div class="cu-faint cu-center">This session has ended.</div>
  {/if}
</div>

<svelte:window
  onkeydown={(e) => {
    if (lightbox && e.key === "Escape") {
      e.preventDefault();
      lightbox = null;
    }
  }}
/>
