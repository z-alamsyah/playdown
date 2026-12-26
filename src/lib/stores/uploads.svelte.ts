/** Drag-and-drop uploads into a server folder (src-tauri/src/server_fs.rs):
 *  progress for the explorer, cancel, and a refresh when one lands. */
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { ui } from "./ui.svelte";
import { workspace } from "./workspace.svelte";

export interface Upload {
  id: number;
  host: string;
  dir: string;
  label: string;
  sent: number;
  total: number;
  state: "running" | "done" | "failed" | "cancelled";
  error?: string;
  top: string[];
}

class Uploads {
  list = $state<Upload[]>([]);

  /** Upload local `paths` (files or folders) into `dir` on `host`. */
  async start(host: string, dir: string, paths: string[]) {
    if (!paths.length) return;
    try {
      await invoke<number>("server_upload", { host, dir, paths });
    } catch (e) {
      ui.flash(`Upload failed: ${e}`);
    }
  }

  cancel(id: number) {
    invoke("server_upload_cancel", { id }).catch((e) => ui.flash(`Couldn't cancel: ${e}`));
  }

  update(u: Upload) {
    const i = this.list.findIndex((x) => x.id === u.id);
    if (u.state === "running") {
      if (i >= 0) this.list[i] = u;
      else this.list.push(u);
      return;
    }
    if (i >= 0) this.list.splice(i, 1);
    if (u.state === "done") {
      ui.flash(`Uploaded ${u.label}`, "ok", 2500);
      void workspace.server.refresh();
    } else if (u.state === "failed") {
      ui.flash(`Upload of ${u.label} failed: ${u.error ?? "unknown error"}`);
      void workspace.server.refresh();
    }
  }
}

export const uploads = new Uploads();

// Sent to the window that started the upload only.
void getCurrentWebviewWindow().listen<Upload>("upload-progress", (e) => uploads.update(e.payload));

/** "3.4 MB" */
export function size(n: number): string {
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(0)} KB`;
  if (n < 1024 * 1024 * 1024) return `${(n / 1024 / 1024).toFixed(1)} MB`;
  return `${(n / 1024 / 1024 / 1024).toFixed(2)} GB`;
}
