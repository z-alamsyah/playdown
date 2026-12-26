import { workspace } from "./stores/workspace.svelte";
import { settings } from "./stores/settings.svelte";
import { ui } from "./stores/ui.svelte";

/** Is `path` one of the open folders itself? */
const isRootOf = (path: string) =>
  workspace.folders.some((f) => path.replace(/[/\\]+$/, "") === f.root!.replace(/[/\\]+$/, ""));

/** Is `path` inside a folder open in the file explorer? */
export function inWorkspace(path: string): boolean {
  return !!workspace.folderOf(path) && !isRootOf(path);
}

/** Show `path` in the file explorer: bring the Files view up, open the folders down to it,
 *  select it and scroll it into view. False when it is not in the open folder (so there is
 *  no row to show). The open folder itself has no row: its files are what there is to see.
 *  Does not take the keyboard focus. */
export async function showInExplorer(path: string, isDir: boolean): Promise<boolean> {
  const isRoot = !!path && isRootOf(path);
  if (!isRoot && !inWorkspace(path)) return false;
  if (!settings.sidebarVisible || !settings.sideViews.includes("files")) settings.showSideView("files");
  if (settings.sideFolded.includes("files")) settings.toggleSideFold("files");
  if (isRoot) return true;
  ui.select(path, isDir);
  ui.revealTarget = path;
  // The rows of nested folders appear one frame after their parent opens.
  let shown = false;
  for (let i = 0; i < 30 && !shown && ui.revealTarget === path; i++) {
    await new Promise((r) => requestAnimationFrame(r));
    const row = document.querySelector(`.filetree .row[data-path="${CSS.escape(path)}"]`);
    if (row) {
      row.scrollIntoView({ block: "nearest" });
      shown = true;
    }
  }
  // Another path may have been asked for meanwhile: that one is not done yet.
  if (ui.revealTarget !== path) return true;
  ui.revealTarget = null;
  return shown;
}
