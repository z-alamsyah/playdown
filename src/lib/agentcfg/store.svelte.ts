import { invoke } from "@tauri-apps/api/core";
import { confirm, message } from "@tauri-apps/plugin-dialog";
import { workspace } from "../stores/workspace.svelte";
import { groups } from "../stores/groups.svelte";
import { ui } from "../stores/ui.svelte";
import type { Applied, Intent, Kind, Place, Plan, RepoListing, Row, Scan } from "./types";

/** What `agentcfg_apply` answers when the files changed after the plan. */
const CHANGED = "changed-on-disk";

const STALE = "The files changed in the meantime, so nothing was done. The table is up to date again.";

const unsavedText = (path: string) =>
  `Save or close ${path.split("/").pop() ?? path} first: it has changes that are not saved.`;

/** How a change ended. Not done and no reason: the user said no. */
interface Outcome {
  done: boolean;
  /** The backend's reason why this cannot be done at all. */
  blocked?: string;
  error?: string;
}

/** The "Add a rule" and "Edit" dialog. Kept here like the repository dialog,
 *  so what was typed survives a look at another tab. */
export interface RuleDialog {
  /** The rule that is edited; null = a new one. */
  row: Row | null;
  /** The folder the dialog was opened for; null = the user's own files.
   *  Save goes there, whatever the tab shows by then. */
  root: string | null;
  title: string;
  body: string;
  /** Agent id -> gets the text. Chosen for a new rule; for an edit it is
   *  everyone who had the rule when the dialog opened. */
  agents: Record<string, boolean>;
  error: string;
  saving: boolean;
}

/** The "Install from a repository" dialog. It is kept here and not in the
 *  component: reading a file of the fetched copy switches to another tab, and
 *  the list has to be there on the way back. */
export interface RepoDialog {
  source: string;
  phase: "idle" | "fetching" | "listed" | "installing";
  /** The scope the list was fetched for. */
  root: string | null;
  listing: RepoListing | null;
  error: string;
  /** Skill name -> chosen. */
  picks: Record<string, boolean>;
  replace: boolean;
}

function planText(question: string, plan: Plan): string {
  const parts = [question, plan.steps.map((s) => `• ${s}`).join("\n")];
  // A change that is about no single item (the @AGENTS.md line) has no
  // readers to name.
  const who = [];
  if (plan.after.length) who.push(`Read by afterwards: ${plan.after.join(", ")}.`);
  else if (plan.lost.length) who.push("No agent reads it afterwards.");
  if (plan.lost.length) who.push(`No longer read by: ${plan.lost.join(", ")}.`);
  if (who.length) parts.push(who.join("\n"));
  if (plan.warnings.length) parts.push(plan.warnings.join("\n"));
  return parts.join("\n\n");
}

/** State of the Agent setup tab. It lives outside the pane so the chosen
 *  scope, kind and open rows survive switching to another tab and back. */
class AgentCfg {
  scan = $state<Scan | null>(null);
  scope = $state<"global" | "project">("global");
  kind = $state<Kind>("skills");
  /** Also show agents that were not found on this computer. */
  showAll = $state(false);
  /** Show the skills that Claude Code manages itself. */
  showManaged = $state(false);
  loading = $state(false);
  error = $state("");
  /** Rows with their details open, as "<kind>:<row id>". */
  open = $state<Record<string, boolean>>({});
  /** A change is being worked out or carried out. One at a time. */
  busy = $state(false);
  repo = $state<RepoDialog | null>(null);
  rule = $state<RuleDialog | null>(null);

  private seq = 0;
  /** The folder the table on screen was read for; null = the user's own
   *  files. A click is about that table, also while another scope loads. */
  private shown: string | null = null;

  /** The open folder, when its files are on this computer. */
  get projectRoot(): string | null {
    return workspace.root && !workspace.host ? workspace.root : null;
  }

  /** The folder the table is about; null = the user's own files. */
  private get root(): string | null {
    return this.scope === "project" ? this.projectRoot : null;
  }

  /** Read the files again. There is no cache and no watcher: this runs when
   *  the tab opens, when the scope changes, after a change and on Refresh. */
  async load() {
    if (this.scope === "project" && !this.projectRoot) this.scope = "global";
    const seq = ++this.seq;
    const root = this.root;
    this.loading = true;
    this.error = "";
    try {
      const scan = await invoke<Scan>("agentcfg_scan", { root });
      // A newer request (scope switched meanwhile) wins.
      if (seq === this.seq) {
        this.scan = scan;
        this.shown = root;
      }
    } catch (e) {
      if (seq === this.seq) this.error = String(e);
    } finally {
      if (seq === this.seq) this.loading = false;
    }
  }

  setScope(scope: "global" | "project") {
    if (scope === this.scope) return;
    this.scope = scope;
    void this.load();
  }

  toggleRow(key: string) {
    this.open = { ...this.open, [key]: !this.open[key] };
  }

  /** The table as a change left it, if it is still the table on screen. */
  private show(root: string | null, done: Applied) {
    if (root === this.root) {
      this.seq++;
      this.scan = done.scan;
      this.shown = root;
      this.loading = false;
    } else {
      void this.load();
    }
    ui.flash(done.message, "ok", 2500);
  }

  /** A file under one of these folders that is open with changes not saved
   *  yet: a move, a delete or a replace would leave that tab pointing at
   *  nothing, or at another file than the one it was opened from. */
  private unsavedUnder(dirs: string[]): string | null {
    for (const path of Object.keys(groups.documents)) {
      if (groups.isDirtyPath(path) && dirs.some((d) => path.startsWith(d + "/"))) {
        return path;
      }
    }
    return null;
  }

  /** The folders of an item, by every path that leads to them. */
  private dirsOf(row: Row): string[] {
    return row.places.flatMap((p) => [p.path, p.link_to ?? ""]).filter(Boolean);
  }

  /** One change, from asking to done. The backend works out the steps
   *  first; they are shown and must be agreed to, unless it is one link or
   *  one added section for one agent. Then they are carried out, but only if
   *  the files are still as the plan saw them. */
  private async change(
    intent: Intent,
    question: string,
    row?: Row,
    root: string | null = this.shown,
  ): Promise<Outcome> {
    const unsaved = row ? this.unsavedUnder(this.dirsOf(row)) : null;
    if (unsaved) return { done: false, error: unsavedText(unsaved) };
    try {
      const plan = await invoke<Plan>("agentcfg_plan", { root, intent });
      if (plan.blocked) return { done: false, blocked: plan.blocked };
      if (plan.steps.length === 0) {
        await this.load();
        return { done: true };
      }
      // A file that gets a new text is open with changes of its own: writing
      // it now would leave that tab with a text that is on no disk.
      const open = plan.writes.find((p) => groups.isDirtyPath(p));
      if (open) return { done: false, error: unsavedText(open) };
      if (!plan.simple) {
        const ok = await confirm(planText(question, plan), {
          title: "Agent setup",
          kind: plan.destructive || plan.ok === "Delete" ? "warning" : "info",
          okLabel: plan.ok,
        });
        if (!ok) return { done: false };
      }
      const done = await invoke<Applied>("agentcfg_apply", { root, intent, token: plan.token });
      // Tabs that show a changed file read it again. One with unsaved
      // changes is left alone.
      for (const path of done.touched) void groups.reloadFromDisk(path);
      this.show(root, done);
      return { done: true };
    } catch (e) {
      await this.load();
      return { done: false, error: String(e) === CHANGED ? STALE : String(e) };
    }
  }

  /** Ask for a change from the table. One at a time. */
  async act(intent: Intent, question: string, row?: Row) {
    if (this.busy) return;
    this.busy = true;
    try {
      const out = await this.change(intent, question, row);
      if (out.blocked) await message(out.blocked, { title: "Agent setup" });
      else if (out.error) ui.flash(out.error);
    } finally {
      this.busy = false;
    }
  }

  // ---- rules -----------------------------------------------------------------

  /** Open the editor: empty for a new rule, or with the text of `row`. One
   *  at a time: what is typed in an open one is not thrown away. */
  openRule(row?: Row) {
    if (this.rule) return;
    const holders = row ? this.ruleHolders(row).map((a) => a.id) : null;
    const agents: Record<string, boolean> = {};
    for (const a of this.scan?.agents ?? []) {
      agents[a.id] = holders ? holders.includes(a.id) : a.present && !a.rules_locked;
    }
    this.rule = {
      row: row ?? null,
      root: this.shown,
      title: row?.name ?? "",
      body: row?.body ?? "",
      agents,
      error: "",
      saving: false,
    };
  }

  closeRule() {
    if (!this.rule?.saving) this.rule = null;
  }

  /** The agents a rule's new text is saved for: everyone who has the rule
   *  and whose file can be changed. Who gets a rule is set in the table. */
  ruleHolders(row: Row) {
    return (this.scan?.agents ?? []).filter((a, at) => {
      const state = row.cells[at]?.state;
      return (state === "on" || state === "differs") && !a.rules_locked;
    });
  }

  async saveRule() {
    const d = this.rule;
    if (!d || d.saving || this.busy) return;
    const agents = Object.keys(d.agents).filter((id) => d.agents[id]);
    const title = d.title.trim();
    d.saving = true;
    d.error = "";
    this.busy = true;
    try {
      const out = await this.change(
        { do: "rule_put", title, body: d.body, agents },
        d.row ? `Save the new text of "${title}"?` : `Add the rule "${title}"?`,
        undefined,
        d.root,
      );
      if (out.done) this.rule = null;
      else d.error = out.blocked ?? out.error ?? "";
    } finally {
      d.saving = false;
      this.busy = false;
    }
  }

  /** The mark of the text a row shows as its own. */
  mainMark(row: Row): string | undefined {
    return row.places.find((p) => p.variant === 0)?.mark ?? undefined;
  }

  /** Two texts of one rule next to each other: the row's main one and the
   *  one at `place`. The backend writes them to two small files. */
  async ruleCompare(row: Row, place: Place) {
    try {
      const [left, right] = await invoke<[string, string]>("agentcfg_rule_diff", {
        root: this.shown,
        title: row.name,
        a: this.mainMark(row) ?? "",
        b: place.mark ?? "",
      });
      groups.openDiff(left, right);
    } catch (e) {
      ui.flash(String(e) === CHANGED ? STALE : String(e));
      void this.load();
    }
  }

  // ---- install from a repository ---------------------------------------------

  /** Open the dialog. With an address (a skill's own source), fetch at once. */
  openRepo(source = "") {
    if (this.repo) return;
    this.repo = {
      source,
      phase: "idle",
      root: this.shown,
      listing: null,
      error: "",
      picks: {},
      replace: false,
    };
    if (source) void this.repoFetch();
  }

  /** Runs git, once, for the address in the box. Nothing is installed yet. */
  async repoFetch() {
    const d = this.repo;
    if (!d || d.phase === "fetching" || d.phase === "installing") return;
    d.phase = "fetching";
    d.error = "";
    d.listing = null;
    d.picks = {};
    d.replace = false;
    d.root = this.shown;
    try {
      const listing = await invoke<RepoListing>("agentcfg_repo_fetch", { root: d.root, source: d.source });
      // Closed in the meantime.
      if (this.repo !== d) return;
      d.listing = listing;
      // One skill in it: that is the one meant. More: the user chooses.
      const free = listing.skills.filter((s) => !s.blocked);
      if (free.length === 1) d.picks = { [free[0].name]: true };
      d.phase = "listed";
    } catch (e) {
      if (this.repo !== d) return;
      d.phase = "idle";
      // "stopped" is the answer to Cancel, not a failure.
      if (String(e) !== "stopped") d.error = String(e);
    }
  }

  /** Stop the fetch that is running: git is ended, its copy removed. */
  repoCancel() {
    void invoke("agentcfg_repo_cancel", { session: null });
  }

  repoClose() {
    const d = this.repo;
    if (!d || d.phase === "installing") return;
    this.repo = null;
    // Ends git if this dialog's fetch still runs; else removes the copy its
    // list was made from. Another window's fetch or list is left alone.
    if (d.phase === "fetching") void invoke("agentcfg_repo_cancel", { session: null });
    else if (d.listing) void invoke("agentcfg_repo_cancel", { session: d.listing.session });
  }

  async repoInstall() {
    const d = this.repo;
    if (!d?.listing || d.phase !== "listed") return;
    const picks = d.listing.skills.filter((s) => d.picks[s.name] && !s.blocked).map((s) => s.name);
    if (picks.length === 0) return;
    if (d.replace) {
      // The installed folders that would go to the Trash.
      const rows = d.root === this.shown ? (this.scan?.skills ?? []) : [];
      const dirs = d.listing.skills
        .filter((s) => picks.includes(s.name) && s.installed)
        .flatMap((s) => [s.installed!.dir, ...rows.filter((r) => r.name === s.name).flatMap((r) => this.dirsOf(r))]);
      const unsaved = this.unsavedUnder(dirs);
      if (unsaved) {
        d.error = unsavedText(unsaved);
        return;
      }
    }
    d.phase = "installing";
    d.error = "";
    try {
      const done = await invoke<Applied>("agentcfg_repo_install", {
        root: d.root,
        session: d.listing.session,
        picks,
        replace: d.replace,
      });
      this.repo = null;
      this.show(d.root, done);
    } catch (e) {
      d.phase = "listed";
      d.error = String(e);
      // Some of the chosen skills may be in place already.
      void this.load();
    }
  }
}

export const agentcfg = new AgentCfg();
