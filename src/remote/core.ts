// Stand-in for `@tauri-apps/api/core` in the tablet app: every `invoke` the
// desktop UI makes is answered by the computer, over the companion's `rpc` op.
// Only commands on the allowlist go out (the companion and Playdown check the
// same list again); the rest are harmless stubs or a clear "not available".

import { invoke as realInvoke } from "@real-tauri/core";
import { link } from "./link.svelte";
import { emitLocal } from "./event";
import { SaveConflict } from "../lib/tauri/fs";

/** Commands the computer runs for us (mirror of rpc.rs / web.rs). */
const REMOTE = new Set([
  "list_dir", "list_dir_tree", "is_dir", "read_image_data_url", "search_in_files", "is_git_repo",
  "git_head_content", "sys_sample", "top_processes", "agent_meters", "agent_usage", "agent_providers", "default_shell",
  "create_file", "create_dir", "rename_path", "delete_path", "kill_process", "import_file",
]);

/** Called by the desktop UI but meaningless here: answer quietly. */
const STUBS: Record<string, unknown> = {
  server_watch: undefined,
  get_launch_path: null,
  // Plan-limit readings need the computer's logins and installs: not offered from a device.
  quota_status: null,
  quota_auth: [],
  quota_read: [],
  bridge_status: null,
  // The desktop tells its own bridge about its tabs; a device has none to tell.
  bridge_sync: undefined,
};


/** The folder the computer is watching for us (asked again after a reconnect). */
let watched: string | null = null;
link.on("fs_change", (ev) => emitLocal("fs-change", ev.paths ?? []));
link.on("open", () => {
  if (watched) void link.rpc("fs_watch", { path: watched }).catch(() => {});
});

/** Test seam (src/tablet/pairtest.html only): answers a command before it goes
 *  to the computer. Returns undefined to fall through. */
export const mock: { fn?: (cmd: string, args: Record<string, any>) => unknown } = {};

export async function invoke<T = unknown>(cmd: string, args: Record<string, any> = {}): Promise<T> {
  if (mock.fn) {
    const r = mock.fn(cmd, args);
    if (r !== undefined) return r as T;
  }
  if (cmd === "read_file") {
    // The version goes back only when asked (the editor opening the file):
    // lib/tauri/fs.ts keeps it and sends it with the next save.
    const r = await link.rpc<{ text: string; stamp: string }>("fs_read_stamped", { path: args.path });
    return (args.stamped ? r : r.text) as T;
  }
  if (cmd === "write_file") {
    const r = await link.rpc<{ stamp?: string; conflict?: string }>("fs_write_stamped", {
      path: args.path,
      contents: args.contents,
      // "Replace" in the conflict dialog saves again with force: overwrite on purpose.
      expect: args.force ? null : (args.expect ?? null),
    });
    if (r.conflict) throw new SaveConflict("This file changed on the computer since you opened it.");
    return { stamp: r.stamp } as T;
  }
  if (cmd === "watch_dir") {
    // The computer watches this folder for us and tells us what changed.
    watched = args.path;
    await link.rpc("fs_watch", { path: args.path });
    return undefined as T;
  }
  // Native plugins (the QR scanner) go to the real Tauri core.
  if (cmd.startsWith("plugin:")) return realInvoke<T>(cmd, args);
  if (REMOTE.has(cmd)) return link.rpc<T>(cmd, args);
  if (cmd in STUBS) return STUBS[cmd] as T;
  console.warn("[playdown] not available on this device:", cmd);
  throw new Error(`not available on this device: ${cmd}`);
}

export { checkPermissions, requestPermissions, addPluginListener } from "@real-tauri/core";
export const isTauri = () => false;
export const convertFileSrc = (p: string) => p;
