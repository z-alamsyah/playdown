import { open } from "@tauri-apps/plugin-dialog";
import { invoke } from "@tauri-apps/api/core";
import type { FileNode, FlatFile } from "../types";
import { listTree, createFile, createDir, watchDir, splitRemote, unwatchServer } from "../tauri/fs";
import { settings } from "./settings.svelte";
import { ui } from "./ui.svelte";

/** Holds the currently opened folder and its markdown file tree. The folder
 *  may be on a server (`ssh://host/path`, see tauri/fs.ts). */
class Workspace {
  root = $state<string | null>(null);
  rootName = $state("");
  tree = $state<FileNode[]>([]);
  loading = $state(false);
  /** Workspace root is a git work tree (enables "Diff vs HEAD"). */
  isGitRepo = $state(false);
  /** A server folder too big to list whole: the tree shows part of it. */
  truncated = $state(false);

  /** The server the folder is on, or null for this computer. */
  get host(): string | null {
    return splitRemote(this.root)?.host ?? null;
  }

  /** Flattened list of files (for the quick-open palette). */
  get files(): FlatFile[] {
    const out: FlatFile[] = [];
    const rootLen = (this.root?.length ?? 0) + 1;
    const walk = (nodes: FileNode[]) => {
      for (const n of nodes) {
        if (n.is_dir) {
          if (n.children) walk(n.children);
        } else {
          out.push({ name: n.name, path: n.path, rel: n.path.slice(rootLen) });
        }
      }
    };
    walk(this.tree);
    return out;
  }

  async openFolder() {
    const selected = await open({ directory: true, multiple: false });
    if (typeof selected === "string") {
      await this.setRoot(selected);
      await settings.setLastFolder(selected);
    }
  }

  async setRoot(path: string) {
    if (splitRemote(path)) return this.setRemoteRoot(path);
    this.loading = true;
    this.root = path;
    this.rootName = path.split(/[/\\]/).filter(Boolean).pop() ?? path;
    this.truncated = false;
    try {
      this.tree = (await listTree(path)).nodes;
      await settings.setLastFolder(path);
      void settings.addRecentFolder(path);
      void watchDir(path).catch(() => {}); // auto-reload open files on external edits
      this.isGitRepo = await invoke<boolean>("is_git_repo", { path }).catch(() => false);
    } catch (e) {
      console.error("Failed to list directory:", e);
      this.tree = [];
    } finally {
      this.loading = false;
    }
  }

  /** Show a server folder. It isn't remembered for the next launch (that
   *  would need a login first); the last local folder is. Throws when it
   *  can't be listed, leaving the current folder in place. */
  private async setRemoteRoot(path: string) {
    this.loading = true;
    try {
      const { nodes, truncated } = await listTree(path);
      this.root = path;
      this.rootName = path.split("/").filter(Boolean).pop() ?? "/";
      this.tree = nodes;
      this.truncated = truncated;
      this.isGitRepo = false;
      void watchDir(path).catch(() => {});
    } finally {
      this.loading = false;
    }
  }

  /** Close the current folder — clears the tree and forgets it for next launch. */
  async clear() {
    const wasRemote = !!this.host;
    this.root = null;
    this.rootName = "";
    this.tree = [];
    this.isGitRepo = false;
    this.truncated = false;
    if (wasRemote) void unwatchServer().catch(() => {});
    else await settings.setLastFolder(null);
  }

  /** Re-read the tree in place (no loading flip) so the sidebar keeps its
   *  expanded folders + selection after a create/rename/delete/move. */
  async refresh() {
    if (!this.root) return;
    try {
      const { nodes, truncated } = await listTree(this.root);
      this.tree = nodes;
      this.truncated = truncated;
    } catch (e) {
      console.error("Failed to refresh tree:", e);
    }
  }

  /** Path relative to the workspace root (for "copy relative path"). */
  relativeOf(path: string): string {
    if (!this.root) return path;
    const root = this.root.replace(/[/\\]+$/, "");
    return path.startsWith(root) ? path.slice(root.length + 1) : path;
  }

  /** Create a file or folder named `name` inside `parentDir`; returns full path. */
  async createEntry(parentDir: string, name: string, isDir: boolean): Promise<string | null> {
    const sep = parentDir.includes("\\") ? "\\" : "/";
    const full = parentDir.replace(/[/\\]+$/, "") + sep + name.trim();
    try {
      if (isDir) await createDir(full);
      else await createFile(full);
      await this.refresh();
      return full;
    } catch (e) {
      console.error("Failed to create entry:", e);
      ui.flash(`Couldn't create ${name.trim()}: ${e}`);
      return null;
    }
  }
}

export const workspace = new Workspace();
