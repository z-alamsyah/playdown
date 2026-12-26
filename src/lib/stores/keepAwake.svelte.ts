import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { ui } from "./ui.svelte";
import { IS_MAC } from "./keymap.svelte";

/** "agents": on while an agent works in any window, off a while after the last
 *  one stops. Otherwise a fixed time (minutes) or until turned off. */
export type AwakeMode = "off" | "agents" | "until-off" | number;

interface KeepAwakeState {
  mode: AwakeMode;
  held: boolean;
  display: boolean;
  /** Unix seconds. */
  until: number | null;
  rev: number;
}

/** Keep the Mac out of idle sleep during long runs (macOS). One choice for all
 *  windows: it is kept in keep_awake.rs, this is what it last said. */
class KeepAwake {
  mode = $state<AwakeMode>("off");
  /** The screen is kept on too. */
  display = $state(false);
  /** Unix ms when a timed session ends. */
  until = $state<number | null>(null);
  /** The assertion is held right now ("agents" mode holds it only while needed). */
  held = $state(false);
  private rev = -1;
  private working = false;

  get supported(): boolean {
    return IS_MAC;
  }

  show(s: KeepAwakeState) {
    if (s.rev <= this.rev) return; // an older one, arriving late
    this.rev = s.rev;
    this.mode = s.mode;
    this.display = s.display;
    this.until = s.until ? s.until * 1000 : null;
    this.held = s.held;
  }

  private async tell(command: string, args: Record<string, unknown>) {
    try {
      await invoke(command, args); // the answer comes as an event, to every window
    } catch (e) {
      ui.flash(`Keep awake failed: ${String(e)}`);
    }
  }

  set(mode: AwakeMode) {
    return this.tell("keep_awake_set", { mode });
  }

  /** The end time stays. */
  setDisplay(display: boolean) {
    return this.tell("keep_awake_set", { display });
  }

  toggle() {
    void this.set(this.mode === "off" ? "until-off" : "off");
  }

  /** Whether an agent is working in this window, for "agents" mode. */
  agents(working: boolean) {
    if (!this.supported || working === this.working) return;
    this.working = working;
    void this.tell("keep_awake_agents", { working });
  }
}

export const keepAwake = new KeepAwake();

if (keepAwake.supported) {
  void listen<KeepAwakeState>("keep-awake://changed", (e) => keepAwake.show(e.payload));
  // Another window may have it on already. A page that was loaded again has
  // no agents until it says so.
  void invoke("keep_awake_agents", { working: false }).catch(() => {});
  void invoke<KeepAwakeState>("keep_awake_get").then((s) => keepAwake.show(s)).catch(() => {});
}
