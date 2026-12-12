<script lang="ts">
  import { onMount, onDestroy } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { groups } from "../stores/groups.svelte";
  import { annotations, type Annotation } from "../stores/annotations.svelte";
  import { ui } from "../stores/ui.svelte";
  import { keymap, type Action } from "../stores/keymap.svelte";
  import { openInBrowser, parentDir } from "../fileActions";

  let { path, groupId }: { path: string; groupId: string } = $props();

  // The page runs its own scripts, so it gets an opaque origin: `sandbox`
  // WITHOUT allow-same-origin. Never add allow-same-origin next to
  // allow-scripts: together they let the page lift its own sandbox and reach
  // the app. Its files come from the pdhtml protocol (html_preview.rs).
  const SANDBOX = "allow-scripts allow-forms allow-modals";

  let frame = $state<HTMLIFrameElement>();
  let src = $state("");
  let error = $state("");
  const id = crypto.randomUUID();
  let url = "";
  let version = 0;
  let lastY = 0;
  let lastOpen = 0;
  let closed = false;
  let timer: ReturnType<typeof setTimeout> | undefined;

  const reveal = (a: Annotation) => post({ type: "reveal", selector: a.target?.selector ?? "", line: a.line });

  onMount(async () => {
    window.addEventListener("message", onMessage);
    window.addEventListener("blur", onWindowBlur);
    groups.registerHtmlReveal(groupId, reveal);
    try {
      url = await invoke<string>("html_preview_open", { id, path, content: groups.docContent(path) });
      if (!closed) src = `${url}?v=0`;
    } catch (e) {
      error = String(e);
    }
  });

  onDestroy(() => {
    closed = true;
    clearTimeout(timer);
    window.removeEventListener("message", onMessage);
    window.removeEventListener("blur", onWindowBlur);
    groups.unregisterHtmlReveal(groupId, reveal);
    void invoke("html_preview_close", { id }).catch(() => {});
  });

  // Live: the editor text (saved or not) after a pause in typing, and any
  // change an agent makes on disk (the editor picks those up). A reload resets
  // the page's own state; the scroll position is put back on "ready".
  let first = true;
  $effect(() => {
    const content = groups.docContent(path);
    if (first) {
      first = false;
      return;
    }
    clearTimeout(timer);
    timer = setTimeout(async () => {
      if (!url || closed) return;
      try {
        await invoke("html_preview_update", { id, content });
        version += 1;
        src = `${url}?v=${version}`;
      } catch (e) {
        error = String(e);
      }
    }, 400);
  });

  function post(msg: Record<string, unknown>) {
    frame?.contentWindow?.postMessage({ pd: 1, ...msg }, "*");
  }

  // ---- annotate ------------------------------------------------------------
  let pageReady = $state(false);
  const marks = $derived(
    annotations.listFor(path).map((a) => ({ selector: a.target?.selector ?? "", line: a.line })),
  );
  $effect(() => {
    const on = annotations.enabled;
    if (pageReady) post({ type: "mode", annotate: on });
  });
  $effect(() => {
    const items = marks;
    if (pageReady) post({ type: "marks", items });
  });

  function onPick(d: Record<string, unknown>) {
    // An open prompt is never replaced: the comment belongs to what was clicked.
    if (!annotations.enabled || ui.prompt) return;
    const line = typeof d.line === "number" && Number.isFinite(d.line) ? Math.max(0, Math.floor(d.line)) : 0;
    const text = (v: unknown, max: number) => (typeof v === "string" ? v.slice(0, max) : "");
    const quote = text(d.quote, 400);
    const selector = text(d.selector, 500);
    const tag = text(d.tag, 120) || "element";
    groups.setActiveGroup(groupId);
    ui.showPrompt({
      title: `Annotate <${tag}> (line ${line + 1})`,
      placeholder: "What should change here?",
      confirmLabel: "Add",
      multiline: true,
      detail: quote,
      onSubmit: (comment) => {
        ui.closePrompt();
        annotations.add(path, line, quote, comment, { selector, tag });
      },
    });
  }

  // Clicks inside the iframe never reach this document, so the group would
  // not become active; the window losing focus to the frame says it did.
  function onWindowBlur() {
    setTimeout(() => {
      if (frame && document.activeElement === frame) groups.setActiveGroup(groupId);
    }, 0);
  }

  /** The page's own scripts can post the same messages as the SDK. What they
   *  cannot fake is user activation: WebKit passes a real click or key press
   *  in the frame up to this window, for about 5 s (measured on macOS). With
   *  no such API, nothing that acts is accepted. */
  function userActed(): boolean {
    const nav = navigator as Navigator & { userActivation?: { isActive: boolean } };
    return nav.userActivation?.isActive === true;
  }

  // Messages come from the SDK inside the page, but the page's own scripts
  // could send the same ones: each is checked and does nothing the user
  // would not expect from a click in the page.
  function onMessage(e: MessageEvent) {
    if (!frame || e.source !== frame.contentWindow) return;
    const d = e.data;
    if (!d || typeof d !== "object" || d.pd !== 1) return;
    switch (d.type) {
      case "ready":
        // A reload brings a fresh page: tell it the mode, marks and scroll.
        pageReady = true;
        post({ type: "mode", annotate: annotations.enabled });
        post({ type: "marks", items: $state.snapshot(marks) });
        post({ type: "restore", y: lastY });
        break;
      case "pick":
        if (userActed()) onPick(d);
        break;
      case "scroll":
        if (typeof d.y === "number" && Number.isFinite(d.y)) lastY = d.y;
        break;
      case "open":
        if (typeof d.href === "string" && userActed()) openLink(d.href);
        break;
      case "key":
        if (userActed()) forwardKey(d);
        break;
    }
  }

  function openLink(href: string) {
    const now = Date.now();
    // Activation lasts ~5 s: a page riding on one real click opens at most a
    // few tabs this way.
    if (now - lastOpen < 2000) return;
    lastOpen = now;
    let u: URL;
    try {
      u = new URL(href);
    } catch {
      return;
    }
    // On Windows the preview itself is served as http://pdhtml.localhost.
    if (u.protocol === "pdhtml:" || u.hostname === "pdhtml.localhost") {
      openLocal(u);
    } else if (u.protocol === "http:" || u.protocol === "https:") {
      void openUrl(u.href);
    }
  }

  /** A link to another file of this folder opens as its own tab, so one
   *  preview always shows one file (and its annotations stay with it). */
  function openLocal(u: URL) {
    const [, sid, ...rest] = u.pathname.split("/");
    if (sid !== id || rest.length === 0) return;
    let parts: string[];
    try {
      parts = rest.join("/").split("/").map(decodeURIComponent);
    } catch {
      return;
    }
    if (parts.some((p) => p === "" || p === "." || p === "..")) return;
    void groups.openFile(`${parentDir(path)}/${parts.join("/")}`, undefined, groupId);
  }

  /** App shortcuts pressed while the page has focus (⌘P, ⌘E, ⌘W...). */
  /** Shortcuts the page may pass on: they only move around or change the
   *  view. Nothing that closes, discards, edits or spawns, since a page can
   *  send keys of its own for a few seconds after any real click. */
  const PAGE_KEYS = new Set<Action>([
    "toggleView",
    "toggleAnnotate",
    "quickOpen",
    "commandPalette",
    "globalSearch",
    "toggleSidebar",
    "toggleOutline",
    "nextTab",
    "prevTab",
    "focusNextGroup",
    "focusPrevGroup",
    "zoomIn",
    "zoomOut",
    "zoomReset",
    "toggleTerminal",
    "focusTerminal",
    "openSettings",
    "browseSkills",
    "browsePrs",
  ]);

  function forwardKey(d: Record<string, unknown>) {
    if (!d.metaKey && !d.ctrlKey) return;
    if (typeof d.key !== "string" || typeof d.code !== "string") return;
    const ev = new KeyboardEvent("keydown", {
      key: d.key,
      code: d.code,
      metaKey: !!d.metaKey,
      ctrlKey: !!d.ctrlKey,
      shiftKey: !!d.shiftKey,
      altKey: !!d.altKey,
      bubbles: true,
      cancelable: true,
    });
    const action = keymap.match(ev);
    if (!action || !PAGE_KEYS.has(action)) return;
    groups.setActiveGroup(groupId);
    window.dispatchEvent(ev);
  }
</script>

<div class="html-preview">
  {#if error}
    <div class="html-preview-error">
      <p>{error}</p>
      <button class="btn-secondary" onclick={() => openInBrowser(path)}>Open in Browser</button>
    </div>
  {:else if src}
    <iframe bind:this={frame} {src} title="HTML preview" sandbox={SANDBOX} referrerpolicy="no-referrer"></iframe>
  {/if}
</div>
