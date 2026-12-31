<script lang="ts">
  import { onDestroy, untrack } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { open } from "@tauri-apps/plugin-dialog";
  import type { ClaudeUiSession, Draft } from "./session.svelte";
  import { claudeUi } from "./store.svelte";
  import { PERMISSION_MODES, modeLabel } from "./protocol";
  import { fileName, fmtTokens, prettyModel, sentTexts, withFiles } from "./tools";
  import { fuzzyScore } from "../fuzzy";
  import { workspace } from "../stores/workspace.svelte";
  import { sameModel } from "./usage";
  import ModelMenu from "./ModelMenu.svelte";
  import ModeMenu from "./ModeMenu.svelte";

  let { session }: { session: ClaudeUiSession } = $props();

  let text = $state("");
  let images = $state<Draft["images"]>([]);
  let files = $state<string[]>([]);
  const empty = $derived(!text.trim() && !images.length && !files.length);
  let ta: HTMLTextAreaElement;
  let sel = $state(0);
  /** The row was chosen with the arrow keys. */
  let moved = $state(false);
  let caret = $state(0);

  export function focus() {
    ta?.focus();
  }

  /** Text handed to the active session (voice, annotations, skills). */
  export function insert(t: string) {
    const at = ta ? ta.selectionStart : text.length;
    text = text.slice(0, at) + t + text.slice(at);
    queueMicrotask(() => {
      ta?.focus();
      ta?.setSelectionRange(at + t.length, at + t.length);
      caret = at + t.length;
      grow();
    });
  }

  const chat = $derived(session.chat);
  const busy = $derived(chat.busy || session.starting);

  // ---- earlier messages (Up / Down) ----------------------------------------
  /** Going back through what you sent; `draft` is what was in the box before. */
  let recall = $state.raw<{ list: string[]; at: number; draft: string } | null>(null);
  /** The box shows an earlier message as it was sent. Editing it makes it a new draft. */
  const recalling = $derived(!!recall && text === recall.list[recall.at]);

  /** Texts you did not send and that left the box: cleared with Ctrl+C, or a draft
   *  whose place an edited message took. Up finds them where they came, before
   *  the `at`th message sent. */
  let kept: { text: string; at: number }[] = [];
  function keep(t: string) {
    const sent = sentTexts(chat.turns);
    if (!t.trim() || sent.includes(t.trim())) return;
    kept = [...kept.filter((k) => k.text !== t), { text: t, at: sent.length }];
  }
  function earlier(): string[] {
    const sent = sentTexts(chat.turns);
    const before = (i: number) => kept.filter((k) => k.at === i).map((k) => k.text);
    return [...sent.flatMap((t, i) => [...before(i), t]), ...before(sent.length)];
  }

  /** Is the cursor on the first (or last) line on screen, wrapped lines included?
   *  Only there do the arrows leave the text. */
  function onEdgeLine(first: boolean): boolean {
    const at = ta.selectionStart;
    if (at === (first ? 0 : text.length)) return true;
    const probe = ta.cloneNode() as HTMLTextAreaElement;
    probe.placeholder = "";
    const scrolls = ta.scrollHeight > ta.clientHeight;
    probe.style.cssText = `position:absolute;visibility:hidden;height:0;width:${ta.offsetWidth}px;overflow-y:${scrolls ? "scroll" : "hidden"}`;
    ta.after(probe);
    const height = (v: string) => ((probe.value = v), probe.scrollHeight);
    // One line is as high as a letter: WebKit makes an empty box a bit higher.
    const line = height("x");
    // Measure up to the end of the word, which wraps as a whole, unless it is
    // longer than a line itself (a URL, Japanese).
    const rest = /^\S*/.exec(text.slice(at))![0];
    const word = /\S*$/.exec(text.slice(0, at))![0] + rest;
    const upTo = text.slice(0, at) + (height(word || "x") === line ? rest : "");
    const edge = height(upTo || "x") === (first ? line : height(text));
    probe.remove();
    return edge;
  }

  /** Up: the message before; Down: the one after, then the draft. False when the
   *  key should move the cursor as usual. */
  function step(up: boolean): boolean {
    if (ta.selectionStart !== ta.selectionEnd || (!up && !recalling) || !onEdgeLine(up)) return false;
    let from = recall;
    if (!from || !recalling) {
      if (from) keep(from.draft); // the edited message is the draft now
      const list = earlier();
      from = { list, at: list.length, draft: text };
    }
    const at = from.at + (up ? -1 : 1);
    if (at < 0) return false;
    recall = at < from.list.length ? { ...from, at } : null;
    text = recall ? recall.list[at] : from.draft;
    toEnd();
    return true;
  }
  function toEnd() {
    const at = text.length;
    queueMicrotask(() => {
      ta.setSelectionRange(at, at);
      caret = at;
      grow();
      ta.scrollTop = ta.scrollHeight;
    });
  }

  // ---- "/" commands and "@" files ------------------------------------------
  type Item = { label: string; hint?: string; insert: string };
  const menu = $derived.by((): { kind: "slash" | "file"; from: number; items: Item[]; mid?: boolean } | null => {
    if (recalling) return null; // an earlier "/command": the arrows go on through the messages
    const before = text.slice(0, caret);
    // A "/" starts a command anywhere: at the start, or after a space or a new line.
    // Not inside a word or a path ("and/or", "src/lib", "https://").
    const slash = /(^|\s)\/(\S*)$/.exec(before);
    if (slash) {
      const q = slash[2].toLowerCase();
      // The CLI lists no /exit here: it belongs to its terminal screen.
      const all = chat.commands.length ? [...chat.commands, { name: "exit", description: "Exit Claude Code" }] : [];
      const items = all
        .map((c) => ({ c, s: q ? fuzzyScore(q, c.name.toLowerCase()) : 0 }))
        .filter((x) => x.s >= 0)
        .sort((a, b) => a.s - b.s)
        .slice(0, 50)
        .map(({ c }) => ({ label: `/${c.name}`, hint: c.argumentHint || c.description, insert: `/${c.name} ` }));
      const from = before.length - slash[2].length - 1;
      return { kind: "slash", from, items, mid: !!before.slice(0, from).trim() };
    }
    const at = /(^|\s)@([^\s@]*)$/.exec(before);
    if (at) {
      const q = at[2].toLowerCase();
      const items = workspace.local.files
        .map((f) => ({ f, s: q ? fuzzyScore(q, f.rel.toLowerCase()) : 0 }))
        .filter((x) => x.s >= 0)
        .sort((a, b) => a.s - b.s)
        .slice(0, 50)
        .map(({ f }) => ({ label: f.rel, insert: `@${f.rel} ` }));
      return { kind: "file", from: before.length - at[2].length - 1, items };
    }
    return null;
  });
  /** Enter picks the highlighted row. Not at once for a "/" further on in the message:
   *  that is as often a path ("save it in /tmp"), so there Enter sends until a row is
   *  chosen with the arrows. Tab and a click always pick. */
  const picks = $derived(!!menu && (!menu.mid || moved));

  $effect(() => {
    if (menu && sel >= menu.items.length) sel = 0;
  });

  // The process lists its slash commands when it starts: start it on "/".
  $effect(() => {
    if (menu?.kind === "slash" && !session.running) session.warm();
  });

  function choose(it: Item) {
    if (!menu) return;
    // The whole word goes, also when the cursor is inside it. A space that already
    // follows is used, not doubled.
    const rest = text.slice(caret).replace(/^\S*/, "");
    text = text.slice(0, menu.from) + (rest.startsWith(" ") ? it.insert.trimEnd() : it.insert) + rest;
    const at = menu.from + it.insert.length;
    moved = false;
    queueMicrotask(() => {
      ta.focus();
      ta.setSelectionRange(at, at);
      caret = at;
      grow();
    });
  }

  // ---- sending -------------------------------------------------------------
  function send() {
    if (/^\s*\/(exit|quit)\s*$/.test(text)) return claudeUi.exit(session.id);
    // One message waits at a time: what comes after it stays in the box.
    if (empty || session.queued) return;
    if (recall) keep(recall.draft);
    kept = kept.filter((k) => k.text.trim() !== text.trim());
    if (busy) session.queued = { text, images, files };
    else void session.send(withFiles(text, files), images.map(({ mediaType, data }) => ({ mediaType, data })));
    clear();
  }
  function clear() {
    text = "";
    images = [];
    files = [];
    caret = 0;
    recall = null;
    queueMicrotask(grow);
  }

  /** Put the waiting message back in the box, before what is there now. */
  function unqueue() {
    const q = session.queued;
    if (!q) return;
    session.queued = null;
    text = [q.text, text].filter((t) => t.trim()).join("\n\n");
    images = [...q.images, ...images];
    files = [...new Set([...q.files, ...files])];
    recall = null;
    toEnd();
  }
  // The turn was stopped or failed: the message is not sent on its own.
  $effect(() => {
    if (session.queued?.held) untrack(unqueue);
  });

  // ---- attachments ---------------------------------------------------------
  /** What Claude takes as a picture, and how large one may be. */
  const PICTURE = /\.(png|jpe?g|gif|webp)$/i;
  const MAX_PICTURE = 5 * 1024 * 1024;

  /** Pictures go with the message; any other file is named by its path. */
  export async function attach(paths: string[]) {
    for (const path of paths) {
      const url = PICTURE.test(path) ? await invoke<string>("read_image_data_url", { path }).catch(() => "") : "";
      const data = url.slice(url.indexOf(",") + 1);
      if (url && data.length * 0.75 <= MAX_PICTURE) {
        images = [...images, { mediaType: url.slice(5, url.indexOf(";")), data, name: fileName(path) }];
      } else if (!files.includes(path)) files = [...files, path];
    }
    ta?.focus();
  }
  async function pick() {
    const picked = await open({ multiple: true, title: "Attach files" });
    if (picked) await attach([picked].flat());
  }

  /** Ctrl+C on an empty box asks for a second one, which exits. */
  let exitArmed = $state(false);
  let exitTimer: ReturnType<typeof setTimeout> | undefined;
  function armExit(on: boolean) {
    clearTimeout(exitTimer);
    exitArmed = on;
    if (on) exitTimer = setTimeout(() => (exitArmed = false), 2000);
  }

  /** Ctrl+C, as in Claude Code's terminal: stop the turn, else clear the box (Up
   *  brings the text back), else exit when pressed again. A turn that does not
   *  stop, or has not started yet, does not keep you from exiting. */
  export function ctrlC() {
    if (chat.busy && session.running && !chat.stopRequested) {
      void session.interrupt();
    } else if (!empty) {
      if (recall) keep(recall.draft);
      keep(text);
      clear();
    } else if (exitArmed) {
      armExit(false);
      claudeUi.exit(session.id);
    } else {
      armExit(true);
    }
  }
  onDestroy(() => clearTimeout(exitTimer));
  const exitHint = $derived(`Press Ctrl+C again to exit Claude Code${chat.running.length ? " and stop what runs in the background" : ""}`);

  let modeOpen = $state(false);
  /** Shift+Tab: next mode. From Bypass (not in the cycle) it goes back to Manual. */
  function cycleMode() {
    const cur = PERMISSION_MODES.indexOf(chat.permissionMode as (typeof PERMISSION_MODES)[number]);
    void session.setMode(PERMISSION_MODES[(cur + 1) % PERMISSION_MODES.length]);
  }

  function onKey(e: KeyboardEvent) {
    if (menu?.items.length) {
      if (e.key === "ArrowDown" || e.key === "ArrowUp") {
        e.preventDefault();
        const n = menu.items.length;
        const down = e.key === "ArrowDown";
        if (picks) sel = (sel + (down ? 1 : n - 1)) % n;
        else sel = down ? 0 : n - 1; // nothing was highlighted yet
        moved = true;
        return;
      }
      if ((e.key === "Tab" || (e.key === "Enter" && picks)) && !e.isComposing) {
        e.preventDefault();
        choose(menu.items[picks ? sel : 0]);
        return;
      }
    }
    const plain = !e.shiftKey && !e.altKey && !e.metaKey && !e.ctrlKey && !e.isComposing;
    if (plain && (e.key === "ArrowUp" || e.key === "ArrowDown") && step(e.key === "ArrowUp")) {
      e.preventDefault();
    } else if (e.key === "Tab" && e.shiftKey) {
      e.preventDefault();
      cycleMode();
    } else if (e.key === "Enter" && !e.shiftKey && !e.isComposing) {
      e.preventDefault();
      send();
    } else if (e.key === "Escape" && busy) {
      e.preventDefault();
      void session.interrupt();
    }
  }

  function grow() {
    if (!ta) return;
    ta.style.height = "auto";
    ta.style.height = `${Math.min(ta.scrollHeight, 240)}px`;
  }

  function onPaste(e: ClipboardEvent) {
    for (const item of e.clipboardData?.items ?? []) {
      if (!item.type.startsWith("image/")) continue;
      const file = item.getAsFile();
      if (!file) continue;
      e.preventDefault();
      const r = new FileReader();
      r.onload = () => {
        const url = String(r.result);
        images = [...images, { mediaType: item.type, data: url.slice(url.indexOf(",") + 1), name: file.name || "image" }];
      };
      r.readAsDataURL(file);
    }
  }

  const ctxPct = $derived(
    chat.contextTokens && chat.contextWindow && sameModel(chat.contextFor, chat.model)
      ? Math.min(100, Math.round((chat.contextTokens / chat.contextWindow) * 100))
      : null,
  );

  // ---- model -----------------------------------------------------------------
  let modelOpen = $state(false);
  const modelName = $derived.by(() => {
    const want = session.wantModel;
    const info = want ? chat.models.find((m) => m.value === want) : null;
    const base = info ? info.description.split(" · ")[0] : want ? prettyModel(want) : prettyModel(chat.model);
    const bits = [chat.effort, chat.ultracode ? "ultracode" : null].filter(Boolean);
    return bits.length ? `${base} · ${bits.join(" · ")}` : base;
  });
  function toggleModel() {
    modeOpen = false;
    modelOpen = !modelOpen;
    if (modelOpen) session.warm(); // free: fetches the model list, sends nothing
  }
</script>

<div class="cu-composer" class:busy class:bypass={chat.permissionMode === "bypassPermissions"}>
  {#if modeOpen}<ModeMenu {session} onclose={() => { modeOpen = false; ta?.focus(); }} />{/if}
  {#if modelOpen}<ModelMenu {session} onclose={() => { modelOpen = false; ta?.focus(); }} />{/if}
  {#if menu && menu.items.length}
    <ul class="cu-menu" class:loose={!picks} role="listbox">
      {#each menu.items as it, n (it.label)}
        <!-- svelte-ignore a11y_click_events_have_key_events -->
        <li class:sel={picks && n === sel} role="option" aria-selected={picks && n === sel} onmousedown={(e) => { e.preventDefault(); choose(it); }} onmouseenter={() => (sel = n)}>
          <span class="cu-menu-label">{it.label}</span>
          {#if it.hint}<span class="cu-menu-hint">{it.hint}</span>{/if}
        </li>
      {/each}
    </ul>
  {:else if menu?.kind === "slash" && !chat.commands.length}
    <ul class="cu-menu"><li class="cu-faint">{session.starting ? "Loading commands…" : "No commands"}</li></ul>
  {/if}

  {#if session.queued}
    {@const names = [...session.queued.images.map((im) => im.name), ...session.queued.files.map(fileName)]}
    <div class="cu-queued">
      <span class="cu-queued-label">Sends when Claude is done</span>
      <span class="cu-queued-text" title={session.queued.text}>{session.queued.text.trim()}</span>
      {#if names.length}<span class="cu-queued-label" title={names.join("\n")}>{names.length} attachment{names.length > 1 ? "s" : ""}</span>{/if}
      <button class="cu-queued-x" onclick={unqueue} title="Put it back in the box">Cancel</button>
    </div>
  {/if}

  {#if images.length || files.length}
    <div class="cu-imgs">
      {#each images as im, n (n)}
        <span class="cu-chip">🖼 {im.name}<button class="cu-chip-x" onclick={() => (images = images.filter((_, k) => k !== n))} aria-label="Remove image">×</button></span>
      {/each}
      {#each files as path (path)}
        <span class="cu-chip" title={path}>📄 {fileName(path)}<button class="cu-chip-x" onclick={() => (files = files.filter((p) => p !== path))} aria-label="Remove file">×</button></span>
      {/each}
    </div>
  {/if}

  <textarea
    bind:this={ta}
    bind:value={text}
    rows="1"
    placeholder={exitArmed ? exitHint : busy ? "Claude is working… (Enter to send after this, Esc to stop)" : "Ask Claude… ( / commands, @ files, ↑ earlier messages, Shift+Enter new line)"}
    spellcheck="false"
    onkeydown={onKey}
    oninput={() => { caret = ta.selectionStart; moved = false; armExit(false); grow(); }}
    onclick={() => { caret = ta.selectionStart; moved = false; }}
    onkeyup={(e) => { if (e.key.startsWith("Arrow") && !menu) caret = ta.selectionStart; }}
    onpaste={onPaste}
  ></textarea>

  <div class="cu-bar">
    <button class="cu-pill" title="Attach files (or drop them on the chat)" aria-label="Attach files" onclick={pick}>
      <svg viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"><path d="M8 3v10M3 8h10" /></svg>
    </button>
    <button
      class="cu-pill"
      class:open={modeOpen}
      class:danger={chat.permissionMode === "bypassPermissions"}
      title="Permission mode (Shift+Tab to switch)"
      aria-haspopup="dialog"
      aria-expanded={modeOpen}
      onclick={() => { modelOpen = false; modeOpen = !modeOpen; }}
    >{modeLabel(chat.permissionMode)}</button>
    <button class="cu-pill" class:open={modelOpen} title="Model and effort" aria-haspopup="dialog" aria-expanded={modelOpen} onclick={toggleModel}>{modelName}</button>
    <span class="cu-spacer"></span>
    {#if chat.contextTokens}<span class="cu-meta" class:high={ctxPct !== null && ctxPct >= 80} title={ctxPct === null ? "Tokens in context" : `Context: ${fmtTokens(chat.contextTokens)} of ${fmtTokens(chat.contextWindow)} tokens`}>{fmtTokens(chat.contextTokens)} tokens{ctxPct === null ? "" : ` · ${ctxPct}%`}</span>{/if}
    {#if chat.costUsd}<span class="cu-meta" title="Cost of this run">${chat.costUsd.toFixed(2)}</span>{/if}
    {#if busy}
      <button class="cu-send stop" title="Stop (Esc)" onclick={() => session.interrupt()} aria-label="Stop">■</button>
    {/if}
    {#if !busy || (!empty && !session.queued)}
      <button class="cu-send" title={busy ? "Send when Claude is done (Enter)" : "Send (Enter)"} disabled={empty || !!session.queued} onclick={send} aria-label="Send">↑</button>
    {/if}
  </div>
</div>
