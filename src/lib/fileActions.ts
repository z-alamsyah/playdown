import { confirm } from "@tauri-apps/plugin-dialog";
import { device } from "./device";
import { ui, type MenuItem } from "./stores/ui.svelte";
import { workspace, type OpenFolder } from "./stores/workspace.svelte";
import { uploads } from "./stores/uploads.svelte";
import { groups } from "./stores/groups.svelte";
import { copyText } from "./tauri/clipboard";
import { deletePath, renamePath, importFile, isDir, isRemote, splitRemote } from "./tauri/fs";
import { invoke } from "@tauri-apps/api/core";
import { isHtml } from "./fileKind";
import { REVEAL_LABEL, reveal } from "./reveal";
import type { FileNode } from "./types";

export function parentDir(p: string): string {
  return p.replace(/[/\\][^/\\]*$/, "") || p;
}

function baseName(p: string): string {
  return p.split(/[/\\]/).filter(Boolean).pop() ?? p;
}

/** The folder new files/folders of `folder` should go into: the selected
 *  folder, the selected file's parent, or its top when nothing in it is
 *  selected. */
export function selectedDir(folder: OpenFolder): string | null {
  const p = ui.selectedPath;
  if (p && folder.holds(p)) return ui.selectedIsDir ? p : parentDir(p);
  return folder.root;
}

/** Drop paths that sit inside another selected folder: moving or deleting
 *  the folder already takes them along. */
export function topLevel(paths: string[]): string[] {
  const set = paths.map((p) => p.replace(/[/\\]+$/, ""));
  return set.filter((p) => !set.some((o) => o !== p && p.startsWith(o + "/")));
}

/** Move files/folders into destDir (drag-and-drop), refreshing once. From this
 *  computer to a server folder they are uploaded; the originals stay. */
export async function moveEntries(srcs: string[], destDir: string) {
  const failed: string[] = [];
  let moved = 0;
  let list = topLevel(srcs);
  const to = splitRemote(destDir);
  if (to) {
    void uploads.start(to.host, to.path, list.filter((p) => !isRemote(p)));
    list = list.filter(isRemote);
  }
  for (const src of list) {
    const dest = destDir.replace(/[/\\]+$/, "") + "/" + baseName(src);
    if (dest === src) continue; // already there
    // Can't move a folder into itself or a descendant.
    if (destDir === src || destDir.startsWith(src + "/")) continue;
    try {
      await renamePath(src, dest);
      groups.renamePath(src, dest);
      if (ui.selectedPath === src) ui.selectedPath = dest;
      ui.multi = ui.multi.map((p) => (p === src ? dest : p));
      moved++;
    } catch (e) {
      console.error("Move failed:", e);
      failed.push(`${baseName(src)}: ${e}`);
    }
  }
  if (moved || failed.length) await workspace.refresh([destDir]);
  if (failed.length) ui.flash(`Couldn't move ${failed.join("; ")}`);
  else if (moved > 1) ui.flash(`Moved ${moved} items to ${baseName(destDir)}`, "ok", 2500);
}

/** Destination folder for a sidebar drag at viewport point (x, y), or null
 *  when dropping there would do nothing. Hovering a folder row targets that
 *  folder; hovering a file row targets the folder that holds it (so a near
 *  miss still lands where the user aimed); empty tree space targets that
 *  tree's own folder. Rejects the moves `moveEntries` would refuse, so a highlight
 *  never promises a move that won't happen. */
export function resolveDropTarget(
  x: number,
  y: number,
  srcPaths: string[] | null,
): { dir: string; label: string } | null {
  const el = document.elementFromPoint(x, y) as HTMLElement | null;
  if (!el) return null;
  const row = el.closest<HTMLElement>(".row[data-path]");
  let dir: string | null = null;
  if (row?.dataset.path) {
    dir = row.classList.contains("dir")
      ? row.dataset.path
      : parentDir(row.dataset.path);
  } else {
    dir = el.closest<HTMLElement>(".explorer-root")?.dataset.root ?? null;
  }
  if (!dir) return null;
  const label = () => workspace.folders.find((f) => f.root === dir)?.name || baseName(dir!);
  // A drag from Finder/Explorer has no source inside the tree: any folder goes.
  if (!srcPaths) return { dir, label: label() };

  const srcs = srcPaths.map((p) => p.replace(/[/\\]+$/, ""));
  // A server's files stay on that server.
  const host = splitRemote(dir)?.host;
  if (srcs.some((src) => isRemote(src) && splitRemote(src)?.host !== host)) return null;
  // Same guards as moveEntries: no move into itself or a descendant, and
  // not when every item already sits in that folder.
  if (srcs.some((src) => dir === src || dir!.startsWith(src + "/"))) return null;
  if (srcs.every((src) => dir === parentDir(src))) return null;
  return { dir, label: label() };
}

/** Copy files dropped from the OS file manager (Finder/Explorer) into `dir`.
 *  The webview can't see their source paths, so read the bytes and write them
 *  via Rust. Names that collide get a " (n)" suffix. */
export async function importExternalFiles(files: FileList, dir: string) {
  for (const file of Array.from(files)) {
    try {
      const bytes = new Uint8Array(await file.arrayBuffer());
      let bin = "";
      const CHUNK = 0x8000;
      for (let i = 0; i < bytes.length; i += CHUNK) {
        bin += String.fromCharCode(...bytes.subarray(i, i + CHUNK));
      }
      await importFile(dir, file.name, btoa(bin));
    } catch (e) {
      console.error("Import failed:", file.name, e);
    }
  }
  await workspace.refresh();
}

/** Close an open folder and its tabs (confirms if unsaved). The last one takes
 *  every tab along: back to the start page. */
export async function closeFolder(folder: OpenFolder = workspace.local) {
  const root = folder.root;
  if (!root) return;
  const last = workspace.folders.length === 1;
  if (last ? groups.anyDirty : Object.keys(groups.documents).some((p) => folder.holds(p) && groups.isDirtyPath(p))) {
    const ok = await confirm("Close the folder? Unsaved changes will be lost.", {
      title: "Close Folder",
      kind: "warning",
    });
    if (!ok) return;
  }
  if (last) groups.reset();
  else groups.dropUnder(root);
  ui.clearSelection();
  await workspace.close(folder);
}

/** Prompt to rename a file/folder by path; updates open tabs + tree. */
export function promptRename(path: string) {
  const current = baseName(path);
  ui.showPrompt({
    title: "Rename",
    value: current,
    placeholder: current,
    confirmLabel: "Rename",
    onSubmit: async (newName) => {
      ui.closePrompt();
      const trimmed = newName.trim();
      const parent = parentDir(path);
      const sep = parent.includes("\\") ? "\\" : "/";
      const dest = parent.replace(/[/\\]+$/, "") + sep + trimmed;
      if (!trimmed || dest === path) return;
      try {
        await renamePath(path, dest);
        groups.renamePath(path, dest);
        if (ui.selectedPath === path) ui.selectedPath = dest;
        await workspace.refresh([dest]);
      } catch (e) {
        console.error("Rename failed:", e);
        ui.flash(`Couldn't rename ${current}: ${e}`);
      }
    },
  });
}

/** Touch screens have no drag to move: ask for the folder instead, as a path
 *  inside the project ("" or "." is the project's top folder). */
export function promptMove(paths: string[]) {
  const root = paths.length ? workspace.folderOf(paths[0])?.root : null;
  if (!root) return;
  const here = workspace.relativeOf(parentDir(paths[0]));
  ui.showPrompt({
    title: paths.length === 1 ? `Move ${baseName(paths[0])} to folder` : `Move ${paths.length} items to folder`,
    value: here === "" ? "." : here,
    placeholder: "e.g. docs/notes  (. = top folder)",
    confirmLabel: "Move",
    onSubmit: async (raw) => {
      ui.closePrompt();
      const rel = raw.trim().replace(/^\.?\/+|\/+$/g, "");
      const parts = rel === "." ? [] : rel.split("/").filter(Boolean);
      if (parts.some((p) => p === ".." || p === ".")) {
        ui.flash("Use a folder inside the project.");
        return;
      }
      const dest = [root.replace(/\/+$/, ""), ...parts].join("/");
      if (!(await isDir(dest))) {
        ui.flash(`There is no folder ${rel || "."} in this project.`);
        return;
      }
      await moveEntries(paths, dest);
    },
  });
}

/** Open the name prompt to create a file or folder inside `dir`. */
export function promptNewEntry(dir: string, isDir: boolean) {
  ui.showPrompt({
    title: isDir ? "New Folder" : "New File",
    placeholder: isDir ? "folder-name" : "name.md",
    confirmLabel: "Create",
    onSubmit: async (name) => {
      const full = await workspace.createEntry(dir, name, isDir);
      ui.closePrompt();
      if (full && !isDir) {
        await groups.openFile(full);
        // A new file is there to be written: show its source, not an
        // empty preview.
        groups.setViewMode(groups.activeGroupId, "edit");
      }
    },
  });
}

/** Confirm once, then move files/folders to Trash and close their tabs. */
export async function deleteEntries(paths: string[]) {
  const list = topLevel(paths);
  if (!list.length) return;
  const names = list.map(baseName);
  const what =
    list.length === 1
      ? `"${names[0]}"`
      : `${list.length} items (${names.slice(0, 4).join(", ")}${list.length > 4 ? ", ..." : ""})`;
  const there = list.filter(isRemote).length;
  const question =
    there === 0
      ? `Move ${what} to Trash?`
      : there === list.length
        ? `Move ${what} to the trash on the server (~/.playdown/trash)?`
        : `Move ${what} to Trash? The ${there} on the server go to its own (~/.playdown/trash).`;
  const ok = await confirm(question, { title: "Delete", kind: "warning" });
  if (!ok) return;
  const failed: string[] = [];
  for (const p of list) {
    try {
      await deletePath(p);
      groups.closeUnder(p);
    } catch (e) {
      console.error("Delete failed:", e);
      failed.push(`${baseName(p)}: ${e}`);
    }
  }
  ui.clearSelection();
  await workspace.refresh(list);
  if (failed.length) ui.flash(`Couldn't delete ${failed.join("; ")}`);
  else if (list.length > 1) ui.flash(`Moved ${list.length} items to Trash`, "ok", 2500);
}

/** Copy, then say so: a menu item that closes gives no other sign it worked. */
function copyNoted(text: string, what: string) {
  void copyText(text).then(() => ui.flash(`${what} copied`, "ok", 1500));
}

/** Right-click menu for a multi-selection. */
export function selectionMenuItems(paths: string[]): MenuItem[] {
  const shown = paths.map((p) => splitRemote(p)?.path ?? p);
  return [
    { label: `Copy ${paths.length} Paths`, action: () => copyNoted(shown.join("\n"), `${paths.length} paths`) },
    ...(device.remote ? [{ label: `Move ${paths.length} Items to…`, action: () => promptMove(paths) }] : []),
    {
      label: `Delete ${paths.length} Items`,
      danger: true,
      separator: true,
      action: () => void deleteEntries(paths),
    },
  ];
}

/** The biggest file a device may upload (the link carries it as base64). */
const UPLOAD_MAX = 10 * 1024 * 1024;

/** Pick files on this device (phone or tablet) and copy them into `dir` on
 *  the computer. A name already taken gets " (1)" and so on. */
export function uploadFromDevice(dir: string) {
  const input = document.createElement("input");
  input.type = "file";
  input.multiple = true;
  input.onchange = async () => {
    const files = [...(input.files ?? [])];
    const done: string[] = [];
    for (const f of files) {
      if (f.size > UPLOAD_MAX) {
        ui.flash(`${f.name} is over 10 MB: not uploaded.`);
        continue;
      }
      try {
        const data = await new Promise<string>((ok, fail) => {
          const r = new FileReader();
          r.onload = () => ok(String(r.result).replace(/^data:[^,]*,/, ""));
          r.onerror = () => fail(r.error);
          r.readAsDataURL(f);
        });
        await importFile(dir, f.name, data);
        done.push(f.name);
      } catch (e) {
        ui.flash(`Couldn't upload ${f.name}: ${e}`);
      }
    }
    if (done.length) {
      await workspace.refresh();
      ui.flash(done.length === 1 ? `Uploaded ${done[0]}` : `Uploaded ${done.length} files`, "ok", 2500);
    }
  };
  input.click();
}

/** Open a file in the OS default browser (used for .html). */
export function openInBrowser(path: string) {
  void invoke("open_in_browser", { path }).catch((e) =>
    console.error("Open in browser failed:", e),
  );
}

/** Right-click menu items for a file-tree node. */
export function nodeMenuItems(node: FileNode): MenuItem[] {
  const dir = node.is_dir ? node.path : parentDir(node.path);
  // On a server: its path there, as a terminal on it would use it.
  const shownPath = splitRemote(node.path)?.path ?? node.path;
  const items: MenuItem[] = [
    { label: "Copy Path", action: () => copyNoted(shownPath, "Path") },
    { label: "Copy Relative Path", action: () => copyNoted(workspace.relativeOf(node.path), "Relative path") },
    { label: "Rename…", separator: true, action: () => promptRename(node.path) },
    { label: "New File…", action: () => promptNewEntry(dir, false) },
    { label: "New Folder…", action: () => promptNewEntry(dir, true) },
    { label: "Delete", danger: true, separator: true, action: () => void deleteEntries([node.path]) },
  ];
  // "Reveal" opens the computer's file manager: nothing to show on a device.
  if (!splitRemote(node.path) && !device.remote) {
    items.unshift({ label: REVEAL_LABEL, action: () => reveal(node.path) });
  }
  if (device.remote) {
    items.splice(3, 0, { label: "Move to…", action: () => promptMove([node.path]) });
    items.splice(6, 0, { label: "Upload from this device…", action: () => uploadFromDevice(dir) });
  } else if (!node.is_dir && isHtml(node.path) && !splitRemote(node.path)) {
    items.unshift({ label: "Open in Browser", action: () => openInBrowser(node.path) });
  }
  if (!node.is_dir) {
    const compare: MenuItem[] = [];
    if (ui.compareLeft && ui.compareLeft !== node.path) {
      const left = ui.compareLeft;
      compare.push({
        label: "Compare with Selected",
        action: () => {
          groups.openDiff(left, node.path);
          ui.compareLeft = null;
        },
      });
    }
    compare.push({ label: "Select for Compare", action: () => (ui.compareLeft = node.path) });
    if (workspace.isGitRepo && !splitRemote(node.path)) {
      compare.push({ label: "Diff vs HEAD", action: () => groups.openGitDiff(node.path) });
    }
    if (compare.length) compare[0].separator = true;
    items.splice(items.length - 1, 0, ...compare); // just above Delete
  }
  return items;
}
