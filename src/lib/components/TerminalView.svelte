<script module lang="ts">
  /** GPU renderers in use. A page may hold about 16 WebGL contexts, and the
   *  oldest is taken away for one more; a split with many panes draws the
   *  rest on a plain canvas. */
  let gpus = 0;
  const MAX_GPUS = 8;
</script>

<script lang="ts">
  import { onMount, onDestroy } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { listen, type UnlistenFn } from "@tauri-apps/api/event";
  import { workspace } from "../stores/workspace.svelte";
  import { settings } from "../stores/settings.svelte";
  import { terminal } from "../stores/terminal.svelte";

  // `visible`: on screen (draws, keeps a GPU renderer, fits to its box).
  // `focused`: owns the keyboard (focus requests, paste hand-offs). With a
  // split there are two visible sessions but only one focused.
  // `layout`: inline placement inside the stage when split; empty = fill.
  let {
    id,
    visible,
    focused,
    layout = "",
  }: { id: string; visible: boolean; focused: boolean; layout?: string } = $props();

  let el: HTMLDivElement;
  // xterm is lazy-loaded, so keep these loosely typed.
  let term: any;
  let fit: any;
  let renderer: any;
  let unlistenOut: UnlistenFn | undefined;
  let unlistenExit: UnlistenFn | undefined;
  let unlistenReplay: UnlistenFn | undefined;
  let unlistenServer: UnlistenFn | undefined;
  let ro: ResizeObserver | undefined;
  let onWinResize: (() => void) | undefined;
  let onWinFocus: (() => void) | undefined;
  let offRepaint: (() => void) | undefined;
  let fitTimer: ReturnType<typeof setTimeout> | undefined;
  let ready = $state(false);
  let destroyed = false;

  // Debounce fits so dragging the panel doesn't flood the PTY with SIGWINCH
  // (which makes TUIs like Claude Code redraw repeatedly and leave artifacts).
  function scheduleFit() {
    clearTimeout(fitTimer);
    fitTimer = setTimeout(() => {
      if (visible) doFit();
    }, 120);
  }

  function waitForSize(node: HTMLElement, timeoutMs = 2000): Promise<void> {
    return new Promise((resolve) => {
      if (node.clientWidth > 0 && node.clientHeight > 0) return resolve();
      const obs = new ResizeObserver(() => {
        if (node.clientWidth > 0 && node.clientHeight > 0) {
          obs.disconnect();
          resolve();
        }
      });
      obs.observe(node);
      setTimeout(() => {
        obs.disconnect();
        resolve();
      }, timeoutMs);
    });
  }

  // JuliaMono is bundled (lazy) for full glyph coverage — braille,
  // box-drawing, dingbats — so TUI spinners/borders render instead of tofu.
  const MONO = '"JuliaMono", ui-monospace, "SF Mono", Menlo, Consolas, monospace';
  const BASE_FONT = 13;


  function theme() {
    if (settings.theme === "dim")
      return { background: "#22272e", foreground: "#adbac7", cursor: "#539bf5", selectionBackground: "#264f78" };
    return settings.isDark
      ? { background: "#0d1117", foreground: "#e6edf3", cursor: "#58a6ff", selectionBackground: "#1c4f9c" }
      : { background: "#ffffff", foreground: "#1f2328", cursor: "#0969da", selectionBackground: "#b6d3f5" };
  }

  // A remote device sized the PTY to its screen: this window leaves the PTY
  // alone (no resize, no input) until "Take back here" is pressed.
  const held = $derived(!!terminal.remoteHeld[id]);

  function sendSize() {
    if (!held) void invoke("term_resize", { id, cols: term.cols, rows: term.rows });
  }

  function takeBack() {
    delete terminal.remoteHeld[id];
    if (!term) return;
    void invoke("term_resize", { id, cols: term.cols, rows: term.rows });
    term.scrollToBottom();
    term.focus();
  }

  let wasHeld = false;
  $effect(() => {
    if (!ready || !term) return;
    term.options.disableStdin = held;
    if (held) term.blur();
    // The device let go (moved to another terminal, or left): the PTY goes
    // back to this window's size.
    else if (wasHeld && visible) sendSize();
    wasHeld = held;
  });

  function doFit() {
    if (!fit || !term || el.clientWidth === 0 || el.clientHeight === 0) return;
    try {
      fit.fit();
      sendSize();
      term.scrollToBottom();
    } catch {
      /* ignore fit before layout settles */
    }
  }

  // Only the ACTIVE session holds a GPU renderer. Browsers cap concurrent
  // WebGL contexts per page (~8–16) and silently drop the least-recently-used
  // ones — with several terminal tabs, a hidden session's context got lost
  // and its canvas came back stale/blank on activation. Hidden sessions fall
  // back to xterm's DOM renderer (they're invisible anyway); the GPU renderer
  // attaches on activation. WebGL is preferred because it GPU-scales the
  // texture and stays aligned at fractional zoom; canvas is the fallback.
  let onGpu = false;
  function leaveGpu() {
    if (onGpu) gpus--;
    onGpu = false;
  }
  async function attachRenderer() {
    // Hidden, closed or served while an addon was loading: nothing to do.
    const unwanted = () => renderer || !term || !visible || destroyed;
    if (unwanted()) return;
    try {
      const { WebglAddon } = await import("@xterm/addon-webgl");
      if (unwanted()) return;
      if (gpus < MAX_GPUS) {
        const webgl = new WebglAddon();
        webgl.onContextLoss(() => {
          webgl.dispose();
          if (renderer !== webgl) return;
          renderer = undefined; // re-attached on next activation
          leaveGpu();
        });
        term.loadAddon(webgl);
        renderer = webgl;
        onGpu = true;
        gpus++;
        return;
      }
    } catch {
      /* no WebGL here */
    }
    try {
      const { CanvasAddon } = await import("@xterm/addon-canvas");
      if (unwanted()) return;
      const canvas = new CanvasAddon();
      term.loadAddon(canvas);
      renderer = canvas;
    } catch (e) {
      console.error("terminal renderer addon failed:", e);
    }
  }

  // Rebuild glyphs and redraw everything (see terminal.repaintAll).
  function repaint() {
    if (!visible || !renderer || !term) return;
    renderer.clearTextureAtlas?.();
    term.refresh(0, Math.max(0, term.rows - 1));
  }

  function detachRenderer() {
    try {
      renderer?.dispose();
    } catch {
      /* already disposed (e.g. context loss) */
    }
    renderer = undefined;
    leaveGpu();
  }

  // Decode base64 → bytes; xterm decodes UTF-8 statefully (handles
  // multi-byte glyphs split across PTY read chunks).
  function b64bytes(b64: string): Uint8Array {
    const bin = atob(b64);
    const bytes = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
    return bytes;
  }

  async function listenToSession() {
    // Agents announce fan-out in plain text ("✳ Waiting for 1 dynamic
    // workflow to finish", "Running 3 agents…") and then go quiet — sniff the
    // decoded stream for it so the status stays "working" through the wait.
    // A rolling tail catches phrases split across PTY chunks.
    const waitDecoder = new TextDecoder("utf-8", { fatal: false });
    let textTail = "";
    const WAIT_RE = /(waiting for|running) [^\n]{0,60}?(workflows?|agents?|tasks?|subagents?)/i;
    const ANSI_RE = /\x1b\[[0-9;?]*[a-zA-Z]|\x1b\][^\x07\x1b]*(\x07|\x1b\\)?/g;

    unlistenOut = await listen<string>(`term://${id}`, (e) => {
      const bytes = b64bytes(e.payload);
      term.write(bytes);
      terminal.noteOutput(id, bytes.length);

      const plain = waitDecoder.decode(bytes, { stream: true }).replace(ANSI_RE, "");
      textTail = (textTail + plain).slice(-240);
      if (WAIT_RE.test(textTail)) {
        terminal.noteWaiting(id);
        textTail = ""; // consume the match so it doesn't re-trigger forever
      }
    });
    unlistenExit = await listen(`term-exit://${id}`, () =>
      term.write("\r\n\x1b[90m[process exited]\x1b[0m\r\n"),
    );

    const server = terminal.sessions.find((s) => s.id === id)?.server;
    if (!server) return;
    // Back from a dropped link: the server's copy of the screen replaces
    // ours (it saw everything we missed).
    unlistenReplay = await listen<string>(`term-replay://${id}`, (e) => {
      term.reset();
      term.write(b64bytes(e.payload));
    });
    let lost = false;
    let loginShown: string | undefined;
    unlistenServer = await listen<{ host: string; state: string; detail?: string }>("server-state", (e) => {
      if (e.payload.host !== server) return;
      if (e.payload.state === "reconnecting" && !lost) {
        lost = true;
        term.write("\r\n\x1b[90m[connection lost - reconnecting...]\x1b[0m\r\n");
      } else if (e.payload.state === "login" && lost && e.payload.detail && e.payload.detail !== loginShown) {
        // The reconnect waits on a login (Tailscale SSH check).
        loginShown = e.payload.detail;
        term.write(`\x1b[90m[to reconnect, approve the login: ${e.payload.detail}]\x1b[0m\r\n`);
      } else if (e.payload.state === "connected") {
        lost = false;
        loginShown = undefined;
      }
    });
  }

  onMount(async () => {
    const [{ Terminal }, { FitAddon }] = await Promise.all([
      import("@xterm/xterm"),
      import("@xterm/addon-fit"),
    ]);
    await import("@xterm/xterm/css/xterm.css");
    await import("../assets/fonts/juliamono.css");
    // Cell metrics depend on the bundled font being loaded before measuring.
    try {
      await document.fonts.load(`${BASE_FONT}px "JuliaMono"`);
      await document.fonts.ready;
    } catch {
      /* fonts API unavailable */
    }

    term = new Terminal({
      fontFamily: MONO,
      // The webview zoom scales this like the rest of the app, so the
      // terminal text grows and shrinks with the zoom setting.
      fontSize: BASE_FONT,
      lineHeight: 1.0,
      cursorBlink: true,
      theme: theme(),
      scrollback: 5000,
    });
    fit = new FitAddon();
    term.loadAddon(fit);
    term.open(el);
    if (visible) await attachRenderer();

    // Open the PTY only once the container has a real size, so the shell
    // starts at the correct width (no narrow initial layout).
    await waitForSize(el);
    await new Promise((r) => requestAnimationFrame(() => r(null)));
    doFit();

    // Listen before opening, so no early output is missed (a server
    // session's first bytes can beat the reply to term_open).
    await listenToSession();

    // A server session starts on the server, or (adopted) attaches to one
    // running there, whose recent output then arrives as a replay.
    const session = terminal.sessions.find((s) => s.id === id);
    const server = session?.server ?? null;
    try {
      const startCwd = server
        ? (session?.cwd ?? "~")
        : (session?.cwd ?? workspace.root);
      await invoke("term_open", {
        id,
        cwd: startCwd,
        cols: term.cols,
        rows: term.rows,
        server,
        attach: !!session?.adopt,
        integrate: settings.shellIntegration,
      });
      // Remember where a local shell started: "Remove worktree" refuses while
      // one runs inside it.
      if (session && !server && startCwd && !session.cwd) session.cwd = startCwd;
    } catch (e) {
      term.write(`\x1b[31m[${e}]\x1b[0m\r\n`);
    }
    // Closed while it was opening: onDestroy's term_close came too early.
    if (destroyed) {
      void invoke("term_close", { id }).catch(() => {});
      return;
    }

    // "New agent terminal": run the preset command once the PTY is open.
    // The PTY buffers input, so the shell picks it up at its first prompt.
    if (session?.initialCommand) {
      void invoke("term_write", { id, data: session.initialCommand + "\r" });
      session.initialCommand = undefined;
    }

    // onData carries more than keystrokes: mouse-tracking, focus reports, and
    // the terminal's AUTO-REPLIES to TUI queries (cursor-position \x1b[..R,
    // device attributes, …). Claude Code polls those constantly, so anything
    // but a real keystroke must not count as "the user responded" — otherwise
    // lastInput stays fresh forever and the echo-guard swallows all output
    // (status pinned to idle). Whitelist real keys instead of blacklisting.
    const isUserKeystroke = (d: string): boolean => {
      if (!d.startsWith("\x1b")) return true; // printable chars, Enter, Ctrl-…
      if (d.startsWith("\x1b[200~")) return true; // bracketed paste
      if (/^\x1b(\[|O)[A-DHF]$/.test(d)) return true; // arrows / Home / End
      if (/^\x1b[\[\]OP]/.test(d)) return false; // CSI/OSC/SS3/DCS = reports
      return true; // Esc key itself / Alt-chords
    };
    // Reclaim throttle: a remote client (playdown-remote) may have resized
    // the PTY to phone width; typing here is the strongest "the desktop took
    // over" signal — re-assert our size at most every 2s (same-size resizes
    // are no-op ioctls, so this is free once reclaimed).
    let lastAssert = 0;
    term.onData((d: string) => {
      if (isUserKeystroke(d)) {
        terminal.noteInput(id);
        const now = Date.now();
        if (now - lastAssert > 2000) {
          lastAssert = now;
          sendSize();
        }
      }
      void invoke("term_write", { id, data: d });
    });
    // Programs (Claude Code included) set the terminal title — show it in the tab.
    term.onTitleChange((t: string) => terminal.setTitle(id, t));
    // Real bell only: xterm's parser separates an actual BEL from the 0x07
    // that terminates OSC sequences (title updates end with one — scanning
    // raw bytes falsely marked every title change as "blocked").
    term.onBell(() => terminal.noteBell(id));
    // Shell integration: `C` = a command starts, `D;<code>` = it ended. Taken
    // from xterm's own parser, not from the raw bytes (see the bell above).
    term.parser.registerOscHandler(133, (data: string) => {
      if (data === "C") terminal.noteCommandStart(id);
      else if (data.startsWith("D")) {
        const code = parseInt(data.split(";")[1] ?? "0", 10);
        terminal.noteCommandEnd(id, Number.isFinite(code) ? code : 0);
      }
      return true;
    });

    // Reclaim the PTY size on focus: a remote client (playdown-remote) may
    // have resized the PTY to phone width ("last client wins"); clicking back
    // into the terminal re-asserts the desktop's dimensions. No scrollToBottom
    // here — focusing to select/read history must not jump the viewport.
    // Same-size resizes are no-op ioctls, so this is free in the common case.
    const reclaim = () => {
      if (term && visible) sendSize();
    };
    term.textarea?.addEventListener("focus", reclaim);
    // Also on app focus — returning to the laptop without re-focusing the
    // textarea (it never blurred) must still take the PTY back.
    window.addEventListener("focus", reclaim);
    onWinFocus = reclaim;

    ro = new ResizeObserver(() => scheduleFit());
    ro.observe(el);
    onWinResize = () => scheduleFit();
    window.addEventListener("resize", onWinResize);
    offRepaint = terminal.onRepaint(repaint);
    ready = true;
    if (visible) doFit();
    if (focused) term.focus();
  });

  // On activation: (re)attach the GPU renderer and force a full repaint —
  // fit() alone is a no-op when dimensions didn't change, which left a stale
  // canvas after visibility:hidden. On deactivation: release the renderer.
  $effect(() => {
    if (!ready) return;
    if (visible) {
      requestAnimationFrame(() => {
        void (async () => {
          await attachRenderer();
          doFit();
          // Not just this view: the atlas is shared, and the other split
          // pane would keep drawing from the glyphs this clear throws away.
          terminal.repaintAll();
        })();
      });
    } else {
      detachRenderer();
    }
  });

  // Take the keyboard when this session becomes the focused one, and when the
  // app asks for it (⌘J focus-switch).
  $effect(() => {
    terminal.focusSeq;
    // Synchronous on purpose: effects run after the DOM update, so the pane
    // is already visible. Deferring to a frame let a focus queued for one
    // pane land after the keyboard had moved to the other.
    if (focused && ready) term?.focus();
  });

  // A split pane resizing (divider drag, split on/off) changes this box
  // without a window resize; refit for the new size.
  $effect(() => {
    void layout;
    if (ready && visible) scheduleFit();
  });

  // Paste text on request (annotation prompt hand-off). xterm's paste()
  // uses bracketed paste when the app enabled it, so multi-line prompts
  // don't auto-execute at a shell prompt. Consuming the request globally
  // ensures ONLY the currently active session pastes it — inactive tabs
  // must never replay it when they later become active.
  $effect(() => {
    const req = terminal.pasteReq;
    if (req && focused && ready && term) {
      terminal.consumePaste();
      term.paste(req.text);
      term.focus();
    }
  });

  // On app zoom the text follows (see fontSize above): the glyph atlas is
  // rebuilt for the new scale and the column count refitted, which the
  // running program sees as an ordinary window resize.
  $effect(() => {
    void settings.zoom;
    if (ready && term) {
      requestAnimationFrame(() => {
        renderer?.clearTextureAtlas?.();
        if (visible) doFit();
      });
    }
  });

  // Live theme updates. theme() must be called unconditionally: when this
  // effect first ran `term` didn't exist yet, so a conditional read would
  // never register the reactive dependency and the effect would stay dead.
  $effect(() => {
    const th = theme();
    if (ready && term) {
      term.options.theme = th;
      // Canvas/WebGL renderers cache glyphs — rebuild so colors apply fully.
      requestAnimationFrame(() => renderer?.clearTextureAtlas?.());
    }
  });

  onDestroy(() => {
    destroyed = true;
    offRepaint?.();
    unlistenOut?.();
    unlistenExit?.();
    unlistenReplay?.();
    unlistenServer?.();
    ro?.disconnect();
    clearTimeout(fitTimer);
    if (onWinResize) window.removeEventListener("resize", onWinResize);
    if (onWinFocus) window.removeEventListener("focus", onWinFocus);
    void invoke("term_close", { id }).catch(() => {});
    detachRenderer();
    term?.dispose();
  });
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="term-view"
  class:hidden={!visible}
  class:split-pane={layout !== ""}
  class:focused={layout !== "" && focused}
  style={layout}
  bind:this={el}
  onpointerdown={() => terminal.setActive(id)}
>
  {#if held}
    <div class="remote-cover">
      <svg width="28" height="28" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
        <rect x="6" y="2" width="12" height="20" rx="2.5" /><path d="M11 18h2" />
      </svg>
      <div class="remote-cover-title">In use on another device</div>
      <div class="remote-cover-sub">A remote device is driving this terminal, so it is sized to that screen.</div>
      <button class="btn-primary" onclick={takeBack}>Take back here</button>
    </div>
  {/if}
</div>
