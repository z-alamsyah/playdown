<script lang="ts">
  // "Pair a device": the companion's pairing window, shown the two ways a
  // device gets in. A browser needs the 6 digits and the HTTPS address. An app
  // is let in only after Approve is pressed here, with the same six digits on
  // both screens. The window stays open for more devices until this dialog
  // closes.
  import { onMount, onDestroy } from "svelte";
  import { pairing, groupDigits, type Access } from "../stores/pairing.svelte";

  let { onClose }: { onClose: () => void } = $props();

  let way = $state<"browser" | "app">("browser");
  /** The person chose a way: it is not switched for them any more. */
  let chose = false;
  let access = $state<Access>("full");
  let now = $state(Date.now());
  /** The companion has not answered for a while. */
  let silent = $state(false);
  let copied = $state(false);
  let tick: ReturnType<typeof setInterval> | undefined;
  let wait: ReturnType<typeof setTimeout> | undefined;
  // Devices that came in while this dialog was open. The companion runs on
  // this computer, so its clock is ours.
  const since = Math.floor(Date.now() / 1000) - 1;
  const added = $derived(pairing.devices.filter((d) => d.created >= since));

  function open() {
    silent = false;
    clearTimeout(wait);
    wait = setTimeout(() => (silent = true), 5000);
    void pairing.open();
  }

  onMount(() => {
    open();
    tick = setInterval(() => (now = Date.now()), 500);
  });

  // Closing the dialog closes pairing: a code must not outlive what is on screen.
  onDestroy(() => {
    clearInterval(tick);
    clearTimeout(wait);
    void pairing.close();
  });

  const win = $derived(pairing.window);
  // Start on the way that works: a browser when the HTTPS address is up.
  $effect(() => {
    if (win && !chose) way = win.browser || !win.app ? "browser" : "app";
  });
  // Each request starts from "full" again, whatever the last one got.
  $effect(() => {
    if (pairing.request) access = "full";
  });

  const left = $derived(win ? Math.max(0, Math.ceil(win.expires - now / 1000)) : 0);
  const mmss = $derived(`${Math.floor(left / 60)}:${String(left % 60).padStart(2, "0")}`);
  const overWifi = $derived(!!win?.app?.addrs.some((a) => a.kind !== "tailscale"));

  const CLOSED: Record<string, string> = {
    closed: "Pairing was closed.",
    expired: "The codes expired.",
    locked: "A wrong code was tried five times, so pairing was closed.",
    gone: "playdown-remote stopped. Turn Remote access off and on, then try again.",
  };

  function lastLine(l: { end: string; name: string }): string {
    const who = l.name ? `“${l.name}”` : "The device";
    switch (l.end) {
      case "denied":
        return `${who} was turned away.`;
      case "timeout":
        return `Nobody answered ${who} in time, so it was turned away.`;
      case "left":
        return `${who} stopped waiting.`;
      case "full":
        return "12 devices are paired already. Remove one, then pair again.";
      default:
        return "";
    }
  }

  async function copy(text: string) {
    try {
      const { writeText } = await import("@tauri-apps/plugin-clipboard-manager");
      await writeText(text);
      copied = true;
      setTimeout(() => (copied = false), 1600);
    } catch {
      /* clipboard unavailable */
    }
  }

  function key(e: KeyboardEvent) {
    if (e.key === "Escape") onClose();
  }
</script>

<svelte:window onkeydown={key} />

<div class="modal-backdrop pair-back" role="presentation" onclick={onClose}></div>
<div class="modal pair-modal" role="dialog" aria-modal="true" aria-label="Pair a device">
  <div class="modal-header">
    <h2>{pairing.request ? "Let this device in?" : "Pair a device"}</h2>
    <button class="icon-btn" title="Close" onclick={onClose}>×</button>
  </div>
  <div class="pair-body">
    {#if pairing.error}
      <p class="pair-err">{pairing.error}</p>
      <div class="pair-actions"><button class="btn-secondary" onclick={onClose}>Close</button></div>
    {:else if pairing.request}
      {@const r = pairing.request}
      <p class="pair-lead"><b>“{r.name}”</b>{r.platform ? ` (${r.platform})` : ""} asks to be let in.</p>
      <div class="pair-confirm" aria-label="Confirmation code">{groupDigits(r.confirm)}</div>
      <p class="muted small center">Approve only if the device in your hand shows this same number.</p>
      <p class="muted small center">
        <span class="pair-badge" class:ok={r.encrypted} class:warn={!r.encrypted}>
          {r.encrypted ? "Tailscale, encrypted" : "Wi-Fi, not encrypted"}
        </span>
        {#if !r.encrypted}
          <br />Its key is sent as plain text. Anyone on this network can read it and use it until you
          remove the device.
        {/if}
      </p>
      <div class="setting-row">
        <span>It may</span>
        <div class="seg">
          <button class:on={access === "full"} onclick={() => (access = "full")}>Do everything</button>
          <button class:on={access === "view"} onclick={() => (access = "view")}>Look only</button>
        </div>
      </div>
      <p class="muted small">
        {access === "full"
          ? "It can type in terminals and answer Claude, as you can here."
          : "It can watch terminals and chats, but nothing it types is taken."}
      </p>
      <div class="pair-actions">
        <button class="btn-secondary" onclick={() => pairing.decide(false, access)}>Deny</button>
        <button class="btn-primary" onclick={() => pairing.decide(true, access)}>Approve</button>
      </div>
    {:else if win}
      {#if win.app}
        <div class="seg pair-ways">
          <button class:on={way === "browser"} onclick={() => ((chose = true), (way = "browser"))}>In a browser</button>
          <button class:on={way === "app"} onclick={() => ((chose = true), (way = "app"))}>In the Playdown app</button>
        </div>
      {/if}
      {#if way === "app" && win.app}
        {#if win.app.qr}<pre class="qr">{win.app.qr}</pre>{/if}
        <div class="pair-code">{win.app.code}</div>
        <p class="muted small center">
          In the app choose <b>Scan QR code</b>, or type the code and one of these addresses. You then
          approve it here.
        </p>
        <p class="pair-addrs">
          {#each win.app.addrs as a (a.addr)}
            <span>
              <code>{a.addr}</code>
              <span class="pair-badge" class:ok={a.kind === "tailscale"} class:warn={a.kind !== "tailscale"}>
                {a.kind === "tailscale" ? "Tailscale, encrypted" : "Wi-Fi, not encrypted"}
              </span>
            </span>
          {/each}
        </p>
        {#if overWifi}
          <p class="muted small center">
            Over Wi-Fi the app's key is sent as plain text: anyone on the same network can read it.
            Pair over Tailscale where you can.
          </p>
        {/if}
      {:else if win.browser}
        {#if win.browser.qr}<pre class="qr">{win.browser.qr}</pre>{/if}
        <div class="pair-code">{groupDigits(win.browser.code)}</div>
        <p class="muted small center">
          Scan it with the phone's camera, or open the address there and type the code. Tailscale must
          be on, on the phone too.
        </p>
        <p class="muted small qr-url">
          <code>{win.browser.url.split("#")[0]}</code>
          <button class="btn-secondary" onclick={() => copy(win.browser!.url.split("#")[0])}>{copied ? "Copied" : "Copy"}</button>
        </p>
      {:else}
        <p class="muted center">
          {pairing.https?.state === "starting"
            ? "The HTTPS address is starting. The code shows here when it is up."
            : "A browser is paired on the HTTPS address. Turn on HTTPS via Tailscale in Settings ▸ Remote, then pair again."}
        </p>
      {/if}
      {#each added as d (d.id)}
        <p class="muted small center"><span class="pair-badge ok">Paired</span> {d.name}</p>
      {/each}
      {#if pairing.last && lastLine(pairing.last)}
        <p class="muted small center">{lastLine(pairing.last)}</p>
      {/if}
      <p class="muted small center">
        {left > 0 ? `Open for ${mmss}` : "Closing…"} · more than one device can be paired
      </p>
      <div class="pair-actions">
        <button class="btn-primary" onclick={onClose}>Done</button>
      </div>
    {:else if pairing.closed}
      {#each added as d (d.id)}
        <p class="muted small center"><span class="pair-badge ok">Paired</span> {d.name}</p>
      {/each}
      <p class="pair-lead">{CLOSED[pairing.closed] ?? "Pairing ended."}</p>
      <div class="pair-actions">
        {#if pairing.closed !== "gone"}
          <button class="btn-secondary" onclick={open}>Open again</button>
        {/if}
        <button class="btn-primary" onclick={onClose}>Done</button>
      </div>
    {:else if silent}
      <p class="pair-err">playdown-remote did not answer. Turn Remote access off and on, then try again.</p>
      <div class="pair-actions"><button class="btn-secondary" onclick={onClose}>Close</button></div>
    {:else}
      <p class="muted center">Opening pairing…</p>
    {/if}
  </div>
</div>

<style>
  .pair-back {
    z-index: 80;
  }
  .pair-modal {
    width: min(460px, 94vw);
    z-index: 81;
  }
  .pair-body {
    padding: 14px 20px 18px;
    display: flex;
    flex-direction: column;
    gap: 10px;
    overflow-y: auto;
  }
  .pair-body p {
    margin: 0;
  }
  .pair-body .qr {
    margin: 0 auto;
  }
  .center {
    text-align: center;
  }
  .pair-ways {
    align-self: center;
  }
  .pair-lead {
    margin: 0;
    text-align: center;
  }
  .pair-code,
  .pair-confirm {
    text-align: center;
    font-family: ui-monospace, "SF Mono", Menlo, Consolas, monospace;
    letter-spacing: 0.12em;
    font-weight: 600;
    user-select: text;
  }
  .pair-code {
    font-size: 22px;
  }
  .pair-confirm {
    font-size: 38px;
    padding: 6px 0;
  }
  .pair-badge {
    display: inline-block;
    padding: 1px 8px;
    border-radius: 9px;
    font-size: 11px;
    font-weight: 600;
  }
  .pair-badge.ok {
    background: color-mix(in srgb, #0aac23 18%, transparent);
  }
  .pair-badge.warn {
    background: color-mix(in srgb, #d29922 22%, transparent);
  }
  .pair-addrs {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    font-size: 12px;
  }
  .pair-addrs code {
    user-select: text;
    margin-right: 6px;
  }
  .pair-actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 4px;
  }
  .pair-err {
    color: #f85149;
    margin: 0;
  }
</style>
