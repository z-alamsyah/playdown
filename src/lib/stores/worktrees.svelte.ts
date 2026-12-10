import { invoke } from "@tauri-apps/api/core";
import { confirm } from "@tauri-apps/plugin-dialog";
import type { Worktree } from "../types";
import { workspace } from "./workspace.svelte";
import { terminal } from "./terminal.svelte";
import { settings } from "./settings.svelte";
import { ui } from "./ui.svelte";

/** Is `child` the folder `parent` or inside it? Compared as plain strings. */
function isInside(child: string, parent: string): boolean {
  const trim = (p: string) => p.replace(/[/\\]+$/, "");
  const c = trim(child);
  const p = trim(parent);
  return c === p || c.startsWith(p + "/") || c.startsWith(p + "\\");
}

/** Git worktrees of the open folder: one folder per agent, so agents never
 *  overwrite each other's files. Nothing runs until a command is used. */
class Worktrees {
  list = $state<Worktree[]>([]);

  /** Local git folders only: a server folder has no git support here. */
  get available(): boolean {
    return !!workspace.root && workspace.isGitRepo && !workspace.host;
  }

  async refresh() {
    const root = workspace.root;
    if (!root || !this.available) {
      this.list = [];
      return;
    }
    try {
      const next = await invoke<Worktree[]>("git_worktree_list", { root });
      // The user may have opened another folder while git ran.
      if (workspace.root === root) this.list = next;
    } catch {
      if (workspace.root === root) this.list = [];
    }
  }

  /** Create (or reuse) the worktree for `branch`, then start the agent in it. */
  async createWithAgent(branch: string) {
    const root = workspace.root;
    if (!root || !this.available) return;
    let wt: Worktree;
    try {
      wt = await invoke<Worktree>("git_worktree_add", { root, branch });
    } catch (e) {
      ui.flash(String(e));
      return;
    }
    await this.refresh();
    if (!settings.terminalOpen) void settings.setTerminalOpen(true);
    // local: the worktree is on this computer even when the window is
    // connected to a server.
    terminal.create(settings.agentCommand, true, { cwd: wt.path, custom: wt.branch ?? branch });
    ui.flash(`Worktree ready: ${wt.path}`, "ok");
  }

  async remove(wt: Worktree) {
    const label = wt.branch ?? wt.path;
    if (workspace.root && isInside(workspace.root, wt.path)) {
      ui.flash("This worktree is the open folder. Switch to another one first.");
      return;
    }
    // Only knows where each shell STARTED; a shell that moved with `cd` is not seen.
    if (terminal.sessions.some((s) => !s.server && s.cwd && isInside(s.cwd, wt.path))) {
      ui.flash("Close the terminals running in this worktree first.");
      return;
    }
    const ok = await confirm(`Remove the worktree for "${label}"?\n\n${wt.path}\n\nThe branch is kept.`, {
      title: "Remove worktree",
      kind: "warning",
    });
    if (!ok || !workspace.root) return;
    try {
      await invoke("git_worktree_remove", { root: workspace.root, path: wt.path });
      ui.flash(`Removed worktree ${label}`, "ok");
    } catch (e) {
      // git refuses when there are uncommitted changes; its message says so.
      ui.flash(String(e));
    }
    await this.refresh();
  }
}

export const worktrees = new Worktrees();
