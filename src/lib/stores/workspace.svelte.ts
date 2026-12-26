import { open } from "@tauri-apps/plugin-dialog";
import { invoke } from "@tauri-apps/api/core";
import type { FileNode, FlatFile } from "../types";
import { listTree, createFile, createDir, isRemote, watchDir, splitRemote, unwatchServer } from "../tauri/fs";
import { settings } from "./settings.svelte";
import { ui } from "./ui.svelte";

/** One folder in the file explorer and its tree. */
export class OpenFolder {
  root = $state<string | null>(null);
  name = $state("");
  tree = $state<FileNode[]>([]);
  loading = $state(false);
  /** A folder too big to list whole: the tree shows part of it. */
  truncated = $state(false);
  /** Why the folder could not be listed (the computer said no), for the tree to
   *  show as text instead of an empty list. Empty when it listed fine. */
  error = $state("");

  /** Is `path` this folder, or inside it? */
  holds(path: string): boolean {
    if (this.root === null) return false;
    const base = this.root.replace(/[/\\]+$/, "");
    return path === this.root || path === base || path.startsWith(base + "/") || path.startsWith(base + "\\");
  }

  /** Every file in the tree, folders left out. */
  get files(): FlatFile[] {
    const out: FlatFile[] = [];
    const cut = (this.root ?? "").replace(/[/\\]+$/, "").length + 1;
    const walk = (nodes: FileNode[]) => {
      for (const n of nodes) {
        if (!n.is_dir) out.push({ name: n.name, path: n.path, rel: n.path.slice(cut) });
        else if (n.children) walk(n.children);
      }
    };
    walk(this.tree);
    return out;
  }

  /** Re-read the tree in place (no loading flip) so the sidebar keeps its
   *  expanded folders + selection after a create/rename/delete/move. */
  async refresh() {
    const root = this.root;
    if (!root) return;
    try {
      const { nodes, truncated } = await listTree(root);
      if (this.root !== root) return; // another folder was opened meanwhile
      this.tree = nodes;
      this.truncated = truncated;
      this.error = "";
    } catch (e) {
      console.error("Failed to refresh tree:", e);
    }
  }

  clear() {
    this.root = null;
    this.name = "";
    this.tree = [];
    this.loading = false;
    this.truncated = false;
    this.error = "";
  }
}

/** The open folders: one on this computer, and next to it one on a server
 *  (`ssh://host/path`, see tauri/fs.ts). Opening one leaves the other. */
class Workspace {
  readonly local = new OpenFolder();
  readonly server = new OpenFolder();
  /** The local folder is a git work tree (enables "Diff vs HEAD"). */
  isGitRepo = $state(false);

  /** The open folder on this computer: what git, agents, chats and new local
   *  terminals work in. A server folder is never this one. */
  get root(): string | null {
    return this.local.root;
  }
  get rootName(): string {
    return this.local.name;
  }

  /** The server the server folder is on, or null when none is open. */
  get host(): string | null {
    return splitRemote(this.server.root)?.host ?? null;
  }

  /** The folders that are open, this computer's first. */
  get folders(): OpenFolder[] {
    return [this.local, this.server].filter((f) => f.root !== null);
  }

  /** The open folder `path` is in. */
  folderOf(path: string): OpenFolder | undefined {
    return this.folders.find((f) => f.holds(path));
  }

  async openFolder() {
    const selected = await open({ directory: true, multiple: false });
    if (typeof selected === "string") await this.setRoot(selected);
  }

  /** Open a folder in place of the one that is open on the same side. */
  async setRoot(path: string) {
    if (splitRemote(path)) return this.setServerRoot(path);
    const f = this.local;
    f.loading = true;
    f.root = path;
    f.name = path.split(/[/\\]/).filter(Boolean).pop() ?? path;
    f.truncated = false;
    f.error = "";
    try {
      const t = await listTree(path);
      if (f.root !== path) return; // another folder was opened meanwhile
      f.tree = t.nodes;
      f.truncated = t.truncated;
      await settings.setLastFolder(path);
      void settings.addRecentFolder(path);
      void watchDir(path).catch(() => {}); // auto-reload open files on external edits
      const git = await invoke<boolean>("is_git_repo", { path }).catch(() => false);
      if (f.root === path) this.isGitRepo = git;
    } catch (e) {
      console.error("Failed to list directory:", e);
      if (f.root !== path) return;
      f.tree = [];
      f.error = e instanceof Error ? e.message : String(e);
    } finally {
      if (f.root === path) f.loading = false;
    }
  }

  /** Show a server folder. It isn't remembered for the next launch: that would
   *  need a login first. Throws when it can't be listed, leaving the server
   *  folder that was shown in place. */
  private async setServerRoot(path: string) {
    const f = this.server;
    f.loading = true;
    try {
      const { nodes, truncated } = await listTree(path);
      f.root = path;
      f.name = path.split("/").filter(Boolean).pop() ?? "/";
      f.tree = nodes;
      f.truncated = truncated;
      f.error = "";
      void watchDir(path).catch(() => {});
    } finally {
      f.loading = false;
    }
  }

  /** Close one of the folders. The local one is forgotten for the next launch. */
  async close(folder: OpenFolder) {
    folder.clear();
    if (folder === this.server) {
      void unwatchServer().catch(() => {});
      return;
    }
    this.isGitRepo = false;
    await settings.setLastFolder(null);
  }

  /** Re-read the trees; with `changed` paths, only on the computers they are
   *  on, so an edit here never fetches a server's tree again. */
  async refresh(changed?: string[]) {
    const all = !changed?.length;
    await Promise.all(
      this.folders
        .filter((f) => all || changed.some((p) => isRemote(p) === isRemote(f.root)))
        .map((f) => f.refresh()),
    );
  }

  /** Path relative to the open folder it is in (for "copy relative path"). */
  relativeOf(path: string): string {
    const root = this.folderOf(path)?.root?.replace(/[/\\]+$/, "");
    return root === undefined ? path : path.slice(root.length + 1);
  }

  /** Create a file or folder named `name` inside `parentDir`; returns full path. */
  async createEntry(parentDir: string, name: string, isDir: boolean): Promise<string | null> {
    const sep = parentDir.includes("\\") ? "\\" : "/";
    const full = parentDir.replace(/[/\\]+$/, "") + sep + name.trim();
    try {
      if (isDir) await createDir(full);
      else await createFile(full);
      await this.refresh([full]);
      return full;
    } catch (e) {
      console.error("Failed to create entry:", e);
      ui.flash(`Couldn't create ${name.trim()}: ${e}`);
      return null;
    }
  }
}

export const workspace = new Workspace();
