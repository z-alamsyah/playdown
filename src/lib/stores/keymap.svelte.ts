import { settings } from "./settings.svelte";

export type Action =
  | "openFolder"
  | "quickOpen"
  | "globalSearch"
  | "commandPalette"
  | "save"
  | "gotoLine"
  | "toggleView"
  | "toggleSidebar"
  | "toggleOutline"
  | "closeTab"
  | "closeOtherTabs"
  | "closeAllTabs"
  | "splitRight"
  | "nextTab"
  | "prevTab"
  | "focusNextGroup"
  | "focusPrevGroup"
  | "zoomIn"
  | "zoomOut"
  | "zoomReset"
  | "formatDoc"
  | "minifyDoc"
  | "toggleTerminal"
  | "newTerminal"
  | "nextTerminal"
  | "prevTerminal"
  | "closeTerminal"
  | "focusTerminal"
  | "switchTerminalPane"
  | "unsplitTerminal"
  | "toggleAnnotate"
  | "browseSkills"
  | "browsePrs"
  | "agentSetup"
  | "toggleMeters"
  | "toggleVoice"
  | "toggleKeepAwake"
  | "newClaudeUi"
  | "resumeClaude"
  | "toggleClaudeView"
  | "openSettings";

export interface ActionDef {
  id: Action;
  label: string;
}

export const ACTIONS: ActionDef[] = [
  { id: "openFolder", label: "Open folder" },
  { id: "quickOpen", label: "Quick open (find file)" },
  { id: "globalSearch", label: "Search in files" },
  { id: "commandPalette", label: "Command palette" },
  { id: "save", label: "Save file" },
  { id: "gotoLine", label: "Go to line" },
  { id: "toggleView", label: "Toggle edit / preview" },
  { id: "toggleSidebar", label: "Collapse / expand the sidebar" },
  { id: "toggleOutline", label: "Show / hide Outline in the sidebar" },
  { id: "closeTab", label: "Close tab" },
  { id: "closeOtherTabs", label: "Close other tabs" },
  { id: "closeAllTabs", label: "Close all tabs" },
  { id: "splitRight", label: "Split right" },
  { id: "nextTab", label: "Next tab" },
  { id: "prevTab", label: "Previous tab" },
  { id: "focusNextGroup", label: "Focus next group" },
  { id: "focusPrevGroup", label: "Focus previous group" },
  { id: "zoomIn", label: "Zoom in" },
  { id: "zoomOut", label: "Zoom out" },
  { id: "zoomReset", label: "Reset zoom" },
  { id: "formatDoc", label: "Format JSON" },
  { id: "minifyDoc", label: "Minify JSON" },
  { id: "toggleTerminal", label: "Toggle terminal" },
  { id: "newTerminal", label: "New terminal session" },
  { id: "nextTerminal", label: "Next terminal session" },
  { id: "prevTerminal", label: "Previous terminal session" },
  { id: "closeTerminal", label: "Close terminal session" },
  { id: "focusTerminal", label: "Focus terminal / editor" },
  { id: "switchTerminalPane", label: "Switch terminal pane (split)" },
  { id: "unsplitTerminal", label: "Unsplit terminal (back to one pane)" },
  { id: "toggleAnnotate", label: "Toggle annotate mode" },
  { id: "browseSkills", label: "Browse skills, agents & commands" },
  { id: "browsePrs", label: "Pull requests (GitHub)" },
  { id: "agentSetup", label: "Agent setup: skills, rules and subagents (beta)" },
  { id: "toggleMeters", label: "Show / hide Meters in the sidebar" },
  { id: "toggleVoice", label: "Voice input (hold to talk, or tap to start / stop)" },
  { id: "toggleKeepAwake", label: "Keep awake on / off (macOS)" },
  { id: "newClaudeUi", label: "New Claude session (chat UI)" },
  { id: "resumeClaude", label: "Resume Claude session…" },
  { id: "toggleClaudeView", label: "Show the Claude session as chat UI / as terminal" },
  { id: "openSettings", label: "Open settings" },
];

const DEFAULTS: Record<Action, string> = {
  openFolder: "Mod+O",
  quickOpen: "Mod+P",
  globalSearch: "Mod+Shift+F",
  commandPalette: "Mod+Shift+P",
  save: "Mod+S",
  gotoLine: "Mod+G",
  toggleView: "Mod+E",
  toggleSidebar: "Mod+B",
  toggleOutline: "Mod+Shift+O",
  closeTab: "Mod+W",
  closeOtherTabs: "Mod+Alt+W",
  closeAllTabs: "Mod+Shift+W",
  splitRight: "Mod+\\",
  nextTab: "Ctrl+Tab",
  prevTab: "Ctrl+Shift+Tab",
  focusNextGroup: "Mod+Alt+ArrowRight",
  focusPrevGroup: "Mod+Alt+ArrowLeft",
  zoomIn: "Mod+=",
  zoomOut: "Mod+-",
  zoomReset: "Mod+0",
  formatDoc: "Alt+Shift+F",
  minifyDoc: "Mod+Shift+M",
  toggleTerminal: "Ctrl+`",
  newTerminal: "Mod+T",
  nextTerminal: "Mod+Alt+ArrowDown",
  prevTerminal: "Mod+Alt+ArrowUp",
  closeTerminal: "Mod+X",
  focusTerminal: "Mod+J",
  switchTerminalPane: "Mod+Alt+J",
  unsplitTerminal: "Mod+Shift+\\",
  toggleAnnotate: "Mod+Shift+A",
  // No default key: the obvious ones (Mod+Shift+K and friends) belong to the
  // editor. Set one in Settings, or use the command palette.
  browseSkills: "",
  browsePrs: "",
  agentSetup: "",
  toggleMeters: "",
  toggleVoice: "",
  toggleKeepAwake: "",
  newClaudeUi: "",
  resumeClaude: "",
  toggleClaudeView: "",
  openSettings: "Mod+,",
};

export const IS_MAC =
  typeof navigator !== "undefined" &&
  navigator.platform.toLowerCase().includes("mac");

function normalizeKey(e: KeyboardEvent): string {
  // With Option held, macOS composes special characters (⌥⇧F → "Ï"), so
  // derive the key from the physical code instead of the composed char.
  if (e.altKey) {
    if (/^Key[A-Z]$/.test(e.code)) return e.code.slice(3);
    if (/^Digit[0-9]$/.test(e.code)) return e.code.slice(5);
  }
  const k = e.key;
  if (k === " ") return "Space";
  if (k === "|") return "\\"; // Shift+\ on a US keyboard
  if (k.length === 1) return k.toUpperCase();
  return k;
}

/** Serialize a keyboard event to a binding string, or "" for a lone modifier. */
export function eventToCombo(e: KeyboardEvent): string {
  if (["Meta", "Control", "Alt", "Shift"].includes(e.key)) return "";
  const primary = IS_MAC ? e.metaKey : e.ctrlKey;
  const parts: string[] = [];
  if (primary) parts.push("Mod");
  if (IS_MAC && e.ctrlKey) parts.push("Ctrl");
  if (e.altKey) parts.push("Alt");
  if (e.shiftKey) parts.push("Shift");
  parts.push(normalizeKey(e));
  return parts.join("+");
}

export function prettyCombo(combo: string): string {
  const map: Record<string, string> = {
    Mod: IS_MAC ? "⌘" : "Ctrl",
    Alt: IS_MAC ? "⌥" : "Alt",
    Shift: IS_MAC ? "⇧" : "Shift",
    Ctrl: IS_MAC ? "⌃" : "Ctrl",
    ArrowRight: "→",
    ArrowLeft: "←",
    ArrowUp: "↑",
    ArrowDown: "↓",
    Space: "Space",
  };
  const sep = IS_MAC ? "" : "+";
  return combo
    .split("+")
    .map((p) => map[p] ?? p)
    .join(sep);
}

class Keymap {
  overrides = $state<Partial<Record<Action, string>>>({});

  get bindings(): Record<Action, string> {
    return { ...DEFAULTS, ...this.overrides };
  }

  combo(action: Action): string {
    return this.bindings[action];
  }

  hydrate(overrides: Partial<Record<Action, string>> | null) {
    this.overrides = overrides ?? {};
  }

  match(e: KeyboardEvent): Action | null {
    const combo = eventToCombo(e);
    if (!combo) return null;
    const b = this.bindings;
    for (const key of Object.keys(b) as Action[]) {
      if (b[key] === combo) return key;
    }
    return null;
  }

  set(action: Action, combo: string) {
    this.overrides = { ...this.overrides, [action]: combo };
    void settings.setKeymap(this.overrides);
  }

  reset(action: Action) {
    const next = { ...this.overrides };
    delete next[action];
    this.overrides = next;
    void settings.setKeymap(this.overrides);
  }

  resetAll() {
    this.overrides = {};
    void settings.setKeymap(this.overrides);
  }
}

export const keymap = new Keymap();
