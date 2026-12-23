import { invoke } from "@tauri-apps/api/core";
import { confirm, message } from "@tauri-apps/plugin-dialog";
import { workspace } from "../stores/workspace.svelte";
import { groups } from "../stores/groups.svelte";
import { ui } from "../stores/ui.svelte";
import type { Applied, Intent, Kind, Plan, RepoListing, Row, Scan } from "./types";

/** What `agentcfg_apply` answers when the files changed after the plan. */
const CHANGED = "changed-on-disk";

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
  const who = [];
  if (plan.after.length) who.push(`Read by afterwards: ${plan.after.join(", ")}.`);
  else who.push("No agent reads it afterwards.");
  if (plan.lost.length) who.push(`No longer read by: ${plan.lost.join(", ")}.`);
  parts.push(who.join("\n"));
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

  private seq = 0;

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
    this.loading = true;
    this.error = "";
    try {
      const scan = await invoke<Scan>("agentcfg_scan", { root: this.root });
      // A newer request (scope switched meanwhile) wins.
      if (seq === this.seq) this.scan = scan;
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
        return path.split("/").pop() ?? path;
      }
    }
    return null;
  }

  /** The folders of an item, by every path that leads to them. */
  private dirsOf(row: Row): string[] {
    return row.places.flatMap((p) => [p.path, p.link_to ?? ""]).filter(Boolean);
  }

  /** Ask for a change. The backend works out the steps first; they are shown
   *  and must be agreed to, unless it is one link for one agent. Then they
   *  are carried out, but only if the files are still as the plan saw them. */
  async act(intent: Intent, question: string, row?: Row) {
    if (this.busy) return;
    const unsaved = row ? this.unsavedUnder(this.dirsOf(row)) : null;
    if (unsaved) {
      ui.flash(`Save or close ${unsaved} first: it has changes that are not saved.`);
      return;
    }
    this.busy = true;
    const root = this.root;
    try {
      const plan = await invoke<Plan>("agentcfg_plan", { root, intent });
      if (plan.blocked) {
        await message(plan.blocked, { title: "Agent setup" });
        return;
      }
      if (plan.steps.length === 0) {
        await this.load();
        return;
      }
      if (!plan.simple) {
        const ok = await confirm(planText(question, plan), {
          title: "Agent setup",
          kind: plan.destructive ? "warning" : "info",
          okLabel: plan.destructive ? "Move to Trash" : "Continue",
        });
        if (!ok) return;
      }
      this.show(root, await invoke<Applied>("agentcfg_apply", { root, intent, token: plan.token }));
    } catch (e) {
      ui.flash(
        String(e) === CHANGED
          ? "The files changed in the meantime, so nothing was done. The table is up to date again."
          : String(e),
      );
      await this.load();
    } finally {
      this.busy = false;
    }
  }

  // ---- install from a repository ---------------------------------------------

  /** Open the dialog. With an address (a skill's own source), fetch at once. */
  openRepo(source = "") {
    this.repo = {
      source,
      phase: "idle",
      root: this.root,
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
    d.root = this.root;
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
      const rows = d.root === this.root ? (this.scan?.skills ?? []) : [];
      const dirs = d.listing.skills
        .filter((s) => picks.includes(s.name) && s.installed)
        .flatMap((s) => [s.installed!.dir, ...rows.filter((r) => r.name === s.name).flatMap((r) => this.dirsOf(r))]);
      const unsaved = this.unsavedUnder(dirs);
      if (unsaved) {
        d.error = `Save or close ${unsaved} first: it has changes that are not saved.`;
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
