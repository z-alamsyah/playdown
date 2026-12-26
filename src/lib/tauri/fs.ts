import { invoke } from "@tauri-apps/api/core";
import type { FileNode } from "../types";

// ---- remote paths ------------------------------------------------------------
// A file on a server is `ssh://<host>/abs/path` (see src-tauri/src/server_fs.rs).
// Every function below takes either kind of path and goes to the right place,
// so the explorer, editor and search don't care where a file lives.

export const REMOTE = "ssh://";

export function isRemote(p: string | null | undefined): boolean {
  return !!p && p.startsWith(REMOTE);
}

/** `ssh://me@box/home/me/x` -> { host: "me@box", path: "/home/me/x" } */
export function splitRemote(p: string | null | undefined): { host: string; path: string } | null {
  if (!p || !p.startsWith(REMOTE)) return null;
  const rest = p.slice(REMOTE.length);
  const i = rest.indexOf("/");
  if (i < 0) return rest ? { host: rest, path: "/" } : null;
  return i > 0 ? { host: rest.slice(0, i), path: rest.slice(i) } : null;
}

export const remoteUri = (host: string, path: string) => `${REMOTE}${host}${path}`;

const join = (dir: string, name: string) => (dir.endsWith("/") ? dir + name : `${dir}/${name}`);

const fsReq = <T>(host: string, req: Record<string, unknown>) =>
  invoke<T>("server_fs", { host, req });

/** Version of each remote file as last read or saved. A save sends it back,
 *  so a change made on the server meanwhile is never overwritten unseen. */
const stamps = new Map<string, string>();

/** A save refused because the file changed on the server since it was read. */
export class SaveConflict extends Error {}

interface RemoteNode {
  n: string;
  c?: RemoteNode[];
}

function toNodes(host: string, dir: string, list: RemoteNode[]): FileNode[] {
  return list.map((r) => {
    const path = join(dir, r.n);
    return r.c
      ? { name: r.n, path: remoteUri(host, path), is_dir: true, children: toNodes(host, path, r.c) }
      : { name: r.n, path: remoteUri(host, path), is_dir: false };
  });
}

// ---- the file API ------------------------------------------------------------

/** Folder tree under `path`. `truncated`: a huge remote folder, cut short. */
export async function listTree(path: string): Promise<{ nodes: FileNode[]; truncated: boolean }> {
  const r = splitRemote(path);
  if (!r) return invoke<{ nodes: FileNode[]; truncated: boolean }>("list_dir_tree", { path });
  const t = await fsReq<{ tree: RemoteNode[]; truncated: boolean }>(r.host, { op: "tree", path: r.path });
  return { nodes: toNodes(r.host, r.path, t.tree), truncated: t.truncated };
}

/** True if the path is a directory. */
export async function isDir(path: string): Promise<boolean> {
  const r = splitRemote(path);
  if (!r) return invoke<boolean>("is_dir", { path });
  return fsReq<{ dir: boolean }>(r.host, { op: "stat", path: r.path }).then(
    (s) => s.dir,
    () => false,
  );
}

/** Read a UTF-8 text file. */
export async function readFile(path: string): Promise<string> {
  // A plain read never takes the file's version: only the editor adopts one
  // (adoptStamp), so a diff or a preview can't make an unseen change "seen".
  if (!splitRemote(path)) return invoke<string>("read_file", { path });
  return (await readFileStamped(path)).text;
}

/** Read a text file plus its version on the server (null for a local file).
 *  Pass the stamp to adoptStamp only once the text is what the editor holds:
 *  a save then refuses to overwrite anything newer. */
export async function readFileStamped(path: string): Promise<{ text: string; stamp: string | null }> {
  const r = splitRemote(path);
  if (!r) {
    // `stamped`: the tablet app answers with the file's version on the
    // computer; the desktop ignores the flag and returns the text.
    const v = await invoke<string | { text: string; stamp: string }>("read_file", { path, stamped: true });
    return typeof v === "string" ? { text: v, stamp: null } : v;
  }
  return invoke<{ text: string; stamp: string }>("server_read_text", r);
}

export function adoptStamp(path: string, stamp: string | null) {
  if (stamp) stamps.set(path, stamp);
}

/** Forget the versions of `path` and anything under it (closed or gone). */
export function forgetStamps(path: string) {
  for (const k of [...stamps.keys()]) if (k === path || k.startsWith(path + "/")) stamps.delete(k);
}

/** The editor refuses bigger files, so a save that size can't be right. */
const SAVE_MAX = 10 * 1024 * 1024;

/** Write a UTF-8 text file. A remote one that changed on the server since it
 *  was read throws SaveConflict, unless `force`. */
export async function writeFile(path: string, contents: string, force = false): Promise<void> {
  const r = splitRemote(path);
  if (!r) {
    // `force` / `expect` only matter to the tablet app, whose files live on a
    // computer that checks versions; the desktop ignores them.
    const v = await invoke<void | { stamp?: string }>("write_file", {
      path,
      contents,
      force,
      expect: force ? null : (stamps.get(path) ?? null),
    });
    if (v && v.stamp) stamps.set(path, v.stamp);
    return;
  }
  if (contents.length > SAVE_MAX / 3 && new TextEncoder().encode(contents).length > SAVE_MAX) {
    throw new Error("files over 10 MB can't be saved to a server from here");
  }
  const saved = await invoke<{ stamp?: string; conflict?: string }>("server_write_text", {
    ...r,
    text: contents,
    expect: force ? null : (stamps.get(path) ?? null),
  });
  if (saved.conflict) throw new SaveConflict(saved.conflict);
  if (saved.stamp) stamps.set(path, saved.stamp);
}

/** Create a new empty file (errors if it already exists). */
export async function createFile(path: string): Promise<void> {
  const r = splitRemote(path);
  if (!r) return invoke<void>("create_file", { path });
  await fsReq(r.host, { op: "create", path: r.path });
}

/** Create a new directory (errors if it already exists). */
export async function createDir(path: string): Promise<void> {
  const r = splitRemote(path);
  if (!r) return invoke<void>("create_dir", { path });
  await fsReq(r.host, { op: "mkdir", path: r.path });
}

/** Move a file/folder to the trash: the OS trash, or ~/.playdown/trash on a
 *  server. */
export async function deletePath(path: string): Promise<void> {
  const r = splitRemote(path);
  if (!r) await invoke<void>("delete_path", { path });
  else await fsReq(r.host, { op: "trash", path: r.path });
  forgetStamps(path);
}

/** Rename (or move) a file/folder. */
export async function renamePath(from: string, to: string): Promise<void> {
  const a = splitRemote(from);
  if (!a) {
    await invoke<void>("rename_path", { from, to });
  } else {
    const b = splitRemote(to);
    if (!b || b.host !== a.host) throw new Error("Can't move files between computers here.");
    await fsReq(a.host, { op: "rename", from: a.path, to: b.path });
  }
  for (const [k, v] of [...stamps]) {
    if (k === from || k.startsWith(from + "/")) {
      stamps.delete(k);
      stamps.set(to + k.slice(from.length), v);
    }
  }
}

/** Read an image as a base64 data URL. */
export function readImageDataUrl(path: string): Promise<string> {
  const r = splitRemote(path);
  return r ? invoke<string>("server_read_data_url", r) : invoke<string>("read_image_data_url", { path });
}

/** Write external (dropped) file bytes (base64) into `dir`; auto-uniquifies
 *  the name on collision. Returns the written path. */
export const importFile = (dir: string, name: string, dataBase64: string) =>
  invoke<string>("import_file", { dir, name, dataBase64 });

/** Watch a folder of the explorer; `fs-change` events report edits. It takes
 *  the place of the one watched before on the same side (local or server). */
export async function watchDir(path: string): Promise<void> {
  const r = splitRemote(path);
  if (r) await invoke("server_watch", r);
  else await invoke<void>("watch_dir", { path });
}

/** Stop watching this window's server folder (the explorer closed it). */
export const unwatchServer = () => invoke("server_watch", { host: null, path: null });

export interface SearchMatch {
  path: string;
  /** 0-based line index. */
  line: number;
  text: string;
}

/** This window's searches on a server: a new one stops the one before. */
const SEARCH_TAG = Math.random().toString(36).slice(2);

/** Case-insensitive content search across the workspace (capped). */
export async function searchInFiles(root: string, query: string): Promise<SearchMatch[]> {
  const r = splitRemote(root);
  if (!r) return invoke<SearchMatch[]>("search_in_files", { root, query });
  const res = await fsReq<{ matches: SearchMatch[] }>(r.host, {
    op: "search",
    path: r.path,
    query,
    tag: SEARCH_TAG,
  });
  return res.matches.map((m) => ({ ...m, path: remoteUri(r.host, m.path) }));
}

/** Absolute path of `path` (`~` allowed) on a server, and whether it's a folder. */
export const serverRealpath = (host: string, path: string) =>
  fsReq<{ path: string; dir: boolean }>(host, { op: "realpath", path });
