// What the `agentcfg_*` commands take and return (src-tauri/src/agentcfg).

export type Kind = "skills" | "rules" | "subagents";
export type CellState = "on" | "off" | "differs" | "unknown";

export interface AgentInfo {
  id: string;
  name: string;
  /** Its config folder exists, or its command was found. */
  present: boolean;
  dir: string;
  /** Why this agent's rules cannot be changed from here, if so. */
  rules_locked: string | null;
}

export interface Cell {
  state: CellState;
  /** "claude": OpenCode gets the rule from Claude Code's file. */
  via: string | null;
  locked: string | null;
}

export interface Place {
  path: string;
  /** The real folder, when `path` is a link. */
  link_to: string | null;
  broken: boolean;
  /** 0 = the row's main version; other numbers have different content. */
  variant: number;
  /** Rule: the heading's line in the file (1-based). */
  line: number | null;
  note: string | null;
  /** Rule: names the text this place holds, for a change that picks one. */
  mark: string | null;
}

export interface Source {
  /** "repo": installed from here, `label` is the address it came from. */
  kind: "repo" | "skills-cli" | "plugin" | "synced";
  label: string;
}

export interface Row {
  id: string;
  name: string;
  description: string;
  /** One per agent, in the order of `Scan.agents`. */
  cells: Cell[];
  places: Place[];
  source: Source | null;
  /** Why the row is only shown. */
  read_only: string | null;
  /** Rule: the section text. Subagent: the start of its prompt. */
  body: string | null;
}

export interface Note {
  kind: Kind;
  agent: string | null;
  text: string;
  /** The tab can put this right: "link_agents_md". */
  fix: string | null;
}

export interface Extra {
  kind: Kind;
  agent: string | null;
  text: string;
  path: string;
}

export interface Scan {
  /** False on Windows. */
  supported: boolean;
  /** The stand-in home folder of a debug build. */
  sandbox: string | null;
  home: string;
  root: string | null;
  agents: AgentInfo[];
  skills: Row[];
  rules: Row[];
  subagents: Row[];
  notes: Note[];
  extras: Extra[];
}

/** A change, by item and agent. Which files that means is worked out by the
 *  backend: no path is ever sent. */
export type Intent =
  | { do: "skill_set"; name: string; agent: string; on: boolean }
  | { do: "skill_keep"; name: string; keep: number }
  | { do: "skill_delete"; name: string }
  | { do: "skill_adopt"; row: string }
  /** `text`: the mark of the text the agent gets (`Place.mark`). */
  | { do: "rule_set"; title: string; agent: string; on: boolean; text?: string }
  | { do: "rule_keep"; title: string; text: string }
  | { do: "rule_put"; title: string; body: string; agents: string[] }
  | { do: "rule_delete"; title: string }
  | { do: "rule_link_agents_md" };

/** The steps a change would take, before anything is touched. */
export interface Plan {
  steps: string[];
  /** Names of the agents that read the item afterwards. */
  after: string[];
  /** Names of the agents that stop reading it. */
  lost: string[];
  warnings: string[];
  /** Why it cannot be done. Then there are no steps. */
  blocked: string | null;
  /** Something goes to the Trash. */
  destructive: boolean;
  /** One link or one added section, for one agent: done without asking. */
  simple: boolean;
  /** The word on the button that agrees. */
  ok: string;
  /** Files that get a new text. */
  writes: string[];
  token: string;
}

export interface Applied {
  scan: Scan;
  message: string;
  /** Files that got a new text: tabs that show them read them again. */
  touched: string[];
}

export interface RepoFile {
  path: string;
  size: number;
  /** Something an agent may run. */
  script: boolean;
  /** A link in the repository: not copied. */
  link: boolean;
}

export interface RepoChanges {
  /** The installed folder. */
  dir: string;
  changed: string[];
  added: string[];
  removed: string[];
}

export interface RepoSkill {
  name: string;
  description: string;
  /** Its folder in the fetched copy. */
  dir: string;
  files: RepoFile[];
  /** Files left out of `files`: a long list is cut. */
  more: number;
  /** Why it cannot be installed from here. */
  blocked: string | null;
  /** A skill of this name is installed: what this one would change. */
  installed: RepoChanges | null;
}

export interface RepoListing {
  session: string;
  url: string;
  commit: string;
  skills: RepoSkill[];
}
