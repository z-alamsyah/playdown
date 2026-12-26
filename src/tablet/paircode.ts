// The text a pairing QR holds, and what pairing errors mean to a person.
// Link: playdown://pair?c=K7Q2-9XMF&a=100.88.14.7%3A7423&a=192.168.1.20%3A7423&n=Aditya%27s%20Mac

export interface PairLink {
  code: string;
  addrs: string[];
  name: string;
}

/** Null if `text` is not a pairing link. Tailscale first, as the QR lists them. */
export function parsePairLink(text: string): PairLink | null {
  let u: URL;
  try {
    u = new URL(text.trim());
  } catch {
    return null;
  }
  if (u.protocol !== "playdown:" || u.hostname !== "pair") return null;
  const code = u.searchParams.get("c")?.trim().toUpperCase() ?? "";
  if (!/^[A-Z0-9]{4}-?[A-Z0-9]{4}$/.test(code)) return null;
  const addrs = u.searchParams.getAll("a").map((a) => a.trim()).filter(Boolean).slice(0, 6);
  if (!addrs.length) return null;
  return { code, addrs, name: (u.searchParams.get("n") ?? "").slice(0, 48) };
}

/** Typed by hand: "100.88.14.7:7423, 192.168.1.20:7423" (a missing port means 7423). */
export function parseAddrs(text: string): string[] {
  return text
    .split(/[\s,;]+/)
    .map((a) => a.trim())
    .filter(Boolean)
    .map((a) => (/:\d+$/.test(a) ? a : `${a}:7423`))
    .slice(0, 6);
}

/** Words for the short error codes Rust and the companion return. */
export function pairErrorText(err: string): string {
  const [code, rest] = [err.split(":")[0], err.includes(":") ? err.slice(err.indexOf(":") + 1) : ""];
  switch (code) {
    case "bad_address":
      return "That address isn't allowed. Playdown only connects over your own network, Tailscale, or this device.";
    case "unreachable":
      return `Couldn't reach the computer${rest ? ` (tried ${rest.split(",").join(", ")})` : ""}. Check that Playdown is running with Remote access on, and that both devices are on the same Wi‑Fi or on Tailscale.`;
    case "update_playdown":
      return "This app is newer than Playdown on the computer. Update Playdown there, then try again.";
    case "invalid_or_expired":
      return "That code is wrong, or pairing is not open. On the computer open Settings ▸ Remote ▸ Pair a device… and scan again.";
    case "busy":
      return "Another device is being paired right now. Try again in a moment.";
    case "full":
      return "This computer has 12 paired devices already. Remove one in Settings ▸ Remote, then try again.";
    case "declined":
      return "The request was declined on the computer.";
    case "timeout":
      return "Nobody approved it in time. Start again from the computer.";
    case "cancelled":
      return "Pairing was cancelled on the computer.";
    case "cancelled_or_lost":
      return "Lost contact with the computer while waiting for approval.";
    default:
      return `Pairing failed (${err}).`;
  }
}
