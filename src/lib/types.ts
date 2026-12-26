export interface FileNode {
  name: string;
  path: string;
  is_dir: boolean;
  children?: FileNode[];
}

/** A flattened file entry used by the quick-open palette. */
export interface FlatFile {
  name: string;
  path: string;
  rel: string;
  /** The server it is on, short name; none = this computer. */
  on?: string;
}

/** One git worktree of the open repository (see git.rs). */
export interface Worktree {
  path: string;
  /** null = detached HEAD. */
  branch: string | null;
  head: string;
  /** The repository's own folder. */
  main: boolean;
  /** The one the open folder belongs to. */
  current: boolean;
  locked: boolean;
  prunable: boolean;
}

export interface PullRequestChecks {
  pass: number;
  fail: number;
  pending: number;
}

/** An open pull request listed by gh_pr_list (see git.rs). */
export interface PullRequest {
  number: number;
  title: string;
  author: string;
  branch: string;
  draft: boolean;
  /** "APPROVED" | "CHANGES_REQUESTED" | "REVIEW_REQUIRED" | "" */
  review: string;
  url: string;
  updated: string;
  checks: PullRequestChecks;
}

/** A skill, agent or command file found by list_skills (see skills.rs). */
export interface SkillEntry {
  kind: "skill" | "agent" | "command";
  name: string;
  description: string;
  path: string;
  /** "project" | "user" | "plugin:<plugin key>" */
  scope: string;
}

/** The actual editable buffer for a file path, shared across all groups. */
export interface Doc {
  content: string;
  saved: string;
}

/** A tab is just a reference to a document by path. */
export interface Tab {
  path: string;
  name: string;
}

export type ViewMode = "edit" | "preview";
export type Theme = "dark" | "dim" | "light";
export type Side = "left" | "right";
export type Dock = "bottom" | "right";
export type TitlebarColor = "orange" | "plain" | "skyblue" | "darkred" | "green";
export type Direction = "row" | "column";
export type DropEdge = "center" | "left" | "right" | "top" | "bottom";

/** One editor group: its own tab strip, active tab and view mode. */
export interface EditorGroup {
  id: string;
  tabs: Tab[];
  activeIndex: number;
  viewMode: ViewMode;
}

/** Recursive split layout. Leaves point at a group id. */
export type LayoutNode =
  | { type: "leaf"; groupId: string; size: number }
  | { type: "split"; id: string; direction: Direction; children: LayoutNode[]; size: number };
