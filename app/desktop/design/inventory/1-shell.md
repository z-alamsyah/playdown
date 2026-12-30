# Playdown desktop 0.41.1: app shell, explorer, terminal, servers


Derived from the source, not from running the app. "UNSURE" marks anything the code does not settle.
Source names are short: `X.svelte` = `src/lib/components/`, `*.svelte.ts` stores = `src/lib/stores/`, `App.svelte` = `src/`, `lib.rs`/`git.rs`/`servers.rs`/`keep_awake.rs`/`main.rs` = `src-tauri/src/`, `claude-ui/store` = `src/lib/claude-ui/store.svelte.ts`, others = `src/lib/`.
`Mod` = ⌘ on macOS, Ctrl elsewhere. Owned by other inventories and only listed here as entry points: Settings body, Meters body, Agent setup table, chat UI, editor/preview/annotation panes, Skills picker details.

## 1. Window, title bar, native menu, launch

| ID | Feature | Where / how reached | States and details | Source |
|---|---|---|---|---|
| S-001 | Main window | App launch | Title "Playdown", 1100x720, minimum 600x400. macOS: overlay title bar, native title hidden. Window size/position plugin (window-state) is registered. | tauri.conf.json:13-24; lib.rs:816 |
| S-002 | In-app title bar | Top strip, 32 px, drags the window | Logo, "Playdown", then "— \<active tab name>" when a tab is active (long names ellipsized). No buttons. 94 px left padding for the traffic lights is unconditional, also off macOS (looks there UNSURE). | App.svelte:473-480; app.css:153-187 |
| S-003 | Title bar colour per window | Set in Settings (other inventory) | `orange` (default), `plain`, `skyblue`, `darkred`, `green`. Stored per window label; every other preference is shared. Colour also drives the "highlight" colour, except `plain`, which uses the accent. | settings.svelte.ts:29-42,282-296 |
| S-004 | New window | Native menu File ▸ "New Window", `CmdOrCtrl+Shift+N` | Independent window with its own project, tabs, terminals and server; labels win-1, win-2… Not in the command palette and not rebindable. | lib.rs:576-606,655-664 |
| S-005 | Native menu: Playdown (macOS) | Menu bar | About, Services, Hide, Hide Others, Show All, Quit. Standard system items. | lib.rs:668-678 |
| S-006 | Native menu: File | Menu bar; the only menu off macOS | New Window, separator, Close Window. Nothing else: no Open Folder, Save or Settings. | lib.rs:659-663,695-698 |
| S-007 | Native menu: Edit (macOS) | Menu bar | Undo, Redo, separator, Cut, Copy, Paste, Select All. No Find. | lib.rs:679-687 |
| S-008 | Native menu: Window (macOS) | Menu bar | Minimize, separator, Close Window. The menu library gives Close Window ⌘W by default on macOS, the same key as "Close tab"; which one wins is UNSURE from code. | lib.rs:688-693; keymap.svelte.ts:105 |
| S-009 | Closing a window | Window close button / Close Window | No confirmation and no unsaved-changes check exists in the code. Local terminals and chats end; server sessions started here end, adopted ones keep running; its keep-awake vote is dropped. | lib.rs:852-873 |
| S-010 | Quitting | Quit | Also without confirmation. Stops the remote companion, chats, voice, helpers and server links. | lib.rs:998-1021 |
| S-011 | Launch state | Every launch | Starts on the start page: last folder and tabs are not reopened. Terminal panel visibility is remembered but applied only once the first folder opens. | App.svelte:60-62,82-84; settings.svelte.ts:77-79,230 |
| S-012 | Open from shell | `playdown <dir>` | Opens that folder. Only an argument that is a directory counts. If already running (single instance): folder is sent to the app and the main window is focused. The event is broadcast, and every window listens. | lib.rs:52-58,805-812; App.svelte:86-95 |
| S-013 | CLI flags | Shell | `--version`/`-v`, `--help`/`-h`, `--update` (re-runs the install script; on Windows only prints the releases link). Help says "open a folder (or file)", but a file argument is ignored. | main.rs:4-52; lib.rs:53-58 |
| S-014 | Window opened by a paired device | Bridge asks for a project | A new window opens already on the requested folder. | lib.rs:47-50,447-449,582-606 |
| S-015 | App zoom | ⌘= / ⌘- / ⌘0, trackpad pinch or Ctrl+wheel anywhere, palette, Settings | 50% to 300%. Keys step 10%, pinch/wheel 5%. Scales everything including terminal text. Shown in the status bar. | tauri/zoom.ts:4-37; App.svelte:194-200 |
| S-016 | Theme | Status bar, Settings | dark, dim, light, plus auto by clock: dark 18:00-06:00, dim 06:01-10:00, light 10:01-15:00, dim 15:01-17:59. Rechecked every minute and on window focus. | settings.svelte.ts:44-52,258-275,548-574 |

## 2. Main layout and start page

| ID | Feature | Where / how reached | States and details | Source |
|---|---|---|---|---|
| S-017 | Overall layout | Always | Title bar; then sidebar, main area (editor + terminal, status bar below) and, on the side opposite the sidebar, the Annotations panel while Annotate is on. Sidebar side left/right is a Setting and mirrors everything. | App.svelte:422-494 |
| S-018 | Start page | Shown when no folder is open and no tab exists | Logo, "Playdown", "Lightweight markdown editor & viewer", primary button "Open Folder". | App.svelte:64-66,433-440 |
| S-019 | Start page shortcut hints | Start page | `⌘O` open folder, `⌘P` find file, `⌘⇧F` search, `⌘⇧P` commands, `⌘,` settings. Hard-coded text: ignores rebinding and platform. | App.svelte:441-447 |
| S-020 | Start page Recent | Start page, under "Recent" | Up to 5 folders: name + full path, one click opens. Hidden when empty. No remove or clear. 8 are stored. | App.svelte:448-458; settings.svelte.ts:524-527 |
| S-021 | Start page behind the terminal | Terminal open, no tabs | Terminal fills the whole main area, so the start page (or empty editor) disappears; opening a file brings the editor back. | App.svelte:67-72,431 |
| S-022 | Empty editor group | Folder open, no tab, terminal closed | "No file open" and "⌘P search files". | EditorGroup.svelte:154-159 |
| S-023 | Editor split panes | Split right, or drag a tab to an edge | Nested rows/columns. Divider drag resizes two neighbours; each keeps at least 12% of the pair. No double-click reset (the terminal's dividers have one). | Layout.svelte:15-42,51-64 |
| S-024 | Drag ghost | Any in-app drag | Label follows the cursor; for files it adds "-> \<destination folder>" over a valid target. | App.svelte:412-416 |
| S-025 | Toast | Bottom centre | One at a time (a new one replaces it), kinds `error` and `ok`, default 4 s, single line ellipsized, no close button, no action button. Full list in section 13. | App.svelte:418-420; ui.svelte.ts:42-53; app.css:2442-2468 |

## 3. Sidebar shell

| ID | Feature | Where / how reached | States and details | Source |
|---|---|---|---|---|
| S-026 | Icon rail | Always visible, 38 px, even when collapsed | Buttons with an on state and accent bar. | Sidebar.svelte:18-19,100-122 |
| S-027 | Rail: Files | Rail icon | Tooltip "Files (⌘B collapses the sidebar)". Default view. | Sidebar.svelte:36 |
| S-028 | Rail: Servers | Rail icon | Tooltip "Servers: connect over SSH or Tailscale". | Sidebar.svelte:37 |
| S-029 | Rail: Meters | Rail icon, palette "Show / hide Meters in the sidebar", status chip | Tooltip "Meters: CPU, memory, agent tokens and plan limits". | Sidebar.svelte:38 |
| S-030 | Rail: Outline | Rail icon, ⌘⇧O | Tooltip "Outline of the open document". | Sidebar.svelte:39 |
| S-031 | Rail: Agent setup | Below a separator; also palette | Opens a tab in the editor area instead of a sidebar view; lit while that tab is in front. Tooltip "Agent setup: the skills, rules and subagents each agent reads (beta)". | Sidebar.svelte:47-49,112-121; groups.svelte.ts:318-331 |
| S-032 | Rail toggle rules | Click | Toggles a view in or out of the stack (not exclusive). Hiding the last view collapses the sidebar. Clicking any view while collapsed opens the sidebar with it. | settings.svelte.ts:392-408 |
| S-033 | Stacked sections | Sidebar body | Fixed order Files, Servers, Meters, Outline; not reorderable, no drag between sections to resize them. Servers/Meters take up to 45% of the height next to a list. | settings.svelte.ts:55-57; app.css:3707-3729 |
| S-034 | Fold a section | Click its header | Chevron, stays as a header. Remembered. | Sidebar.svelte:128-134; settings.svelte.ts:410-413 |
| S-035 | Files header title | Section header | Shows the folder's name (tooltip: full path) when only a local folder is open; "Files" when nothing or a server is in play. Uppercased by CSS. | Sidebar.svelte:42-45,131-133 |
| S-036 | Collapse sidebar | ⌘B, palette | Collapses to the rail; remembered. | settings.svelte.ts:585-592 |
| S-037 | Resize sidebar | Drag inner edge | 160 px to half the window; default 250; saved on release. | Sidebar.svelte:73-89,97-99 |
| S-038 | Outline list | Outline section | Headings indented by level with an "H1".."H6" tag; click scrolls the document. Empty: "No headings" or "Open a document to see its headings". | Outline.svelte:15-30 |

## 4. Explorer: folders

| ID | Feature | Where / how reached | States and details | Source |
|---|---|---|---|---|
| S-039 | Open folder | ⌘O, start page, folder icon in Files header (tooltip "Open folder (⌘O)"), palette "Open folder" | System folder picker, one folder. Replaces the open local folder without asking; open tabs stay. | workspace.svelte.ts:99-130; FolderActions.svelte:46-58 |
| S-040 | Header actions | Section header, or each root's header when two roots show | New file, New folder, Refresh, Close folder, Open folder. The row is hidden until the section is hovered or focused. First four only when a folder is open. | FolderActions.svelte:14-59; app.css:3817-3827 |
| S-041 | New file (header) | "New file" icon | Goes into the selected folder, the selected file's folder, or the root. Prompt "New File", placeholder "name.md", button "Create"; a created file opens in edit mode. | FolderActions.svelte:16; fileActions.ts:22-29,204-221 |
| S-042 | New folder (header) | "New folder" icon | Same target rule. Prompt "New Folder", placeholder "folder-name", "Create". | FolderActions.svelte:23; fileActions.ts:205-210 |
| S-043 | Refresh | "Refresh" icon | Re-reads the tree in place, keeps expansion and selection. No spinner; a failure is only logged. | FolderActions.svelte:29; workspace.svelte.ts:41-55 |
| S-044 | Close folder | "Close folder" icon, palette "Close folder" | Closes the folder. When it is the last open folder all tabs go too (back to the start page); otherwise only its own tabs. Confirms only with unsaved changes (section 12). | fileActions.ts:128-145 |
| S-045 | Local + server roots | Connected to a server, or a server folder open | Two stacked trees, each with a header, a badge ("Local" or the short server name), folder name or "no folder open", fold chevron, own actions, own scrolling. | Sidebar.svelte:143-144; ExplorerRoot.svelte:36-50 |
| S-046 | Open folder on the server | Folder icon in the server root (tooltip "Open a folder on the server"), empty-state link, palette | Text prompt, not a browser: title "Open a folder on \<server>", placeholder "e.g. ~/projects/shop", "Open". Prefilled with the current folder. | servers.svelte.ts:107-122; FolderActions.svelte:50-51 |
| S-047 | Loading state | Tree | "Loading…" | ExplorerRoot.svelte:52-53 |
| S-048 | Empty: no local folder | Tree | "Open a folder, or drag one onto the window." | ExplorerRoot.svelte:58-60 |
| S-049 | Empty: no server folder | Tree | Link "Open a folder" + "on \<server>." | ExplorerRoot.svelte:56-57 |
| S-050 | Error: cannot list | Tree | "Can't show this folder: \<error>" (local side; a server failure is a toast and keeps the previous folder). | ExplorerRoot.svelte:62-63; workspace.svelte.ts:132-148 |
| S-051 | Empty folder | Tree | "No markdown files found.", although the tree lists every file type. | ExplorerRoot.svelte:64-65; lib.rs:94-97 |
| S-052 | Very large folder | Under the tree | "This folder is very large: only part of it is shown." Local cap 60,000 entries (cut by depth), server 20,000. | ExplorerRoot.svelte:68-70; lib.rs:82-85; server/src/files.rs:38 |
| S-053 | What the tree lists | Tree | All files incl. dotfiles, folders first, case-insensitive order. Silently leaves out node_modules, .git, target, dist, build, .svelte-kit, .next, .cache. | lib.rs:70-80,148-152 |
| S-054 | Auto refresh | File changes on disk | Tree refreshes 150 ms after a burst; open unmodified files reload in place; files with unsaved edits are left alone. | App.svelte:156-173; groups.svelte.ts:146-173 |
| S-055 | Reveal in explorer | Clicking a path in a chat | Shows Files, unfolds it, opens the folders on the way, selects and scrolls to the row. No command or menu entry for the active tab. | explorerReveal.ts:14-40; ExplorerRoot.svelte:21-24 |

## 5. Explorer: rows, selection, keyboard, menus

| ID | Feature | Where / how reached | States and details | Source |
|---|---|---|---|---|
| S-056 | Folder row | Click | Selects and expands/collapses. Caret, per-type icon, name. Expansion lives in the row's component, so collapsing a parent forgets which subfolders were open. | FileTree.svelte:16-20,89-114 |
| S-057 | File row | Click | Selects and opens as a tab. "active" style = the tab in front. No git status, size or date. On failure toast "Couldn't open \<name>: \<error>". | FileTree.svelte:116-137 |
| S-058 | HTML double-click | Double-click a local .html/.htm | Opens it in the system browser (the first click also opens a tab). | FileTree.svelte:131; fileActions.ts:315-320 |
| S-059 | Multi-select: add | ⌘-click (Ctrl-click off macOS) | Adds/removes one row; no open. | FileTree.svelte:46-55; ui.svelte.ts:71-83 |
| S-060 | Multi-select: range | Shift-click | Visible rows from the anchor, within one tree. | FileTree.svelte:56-67 |
| S-061 | Clear multi-select | Esc in the tree | Back to the anchor row. | Sidebar.svelte:65-68 |
| S-062 | Rename by key | Enter with one row selected | Opens the Rename prompt (does not open the file). Off while several are selected. | Sidebar.svelte:53-58 |
| S-063 | Delete by key | ⌘⌫ / Ctrl+Backspace / Delete | Whole selection, one confirmation. | Sidebar.svelte:59-64 |
| S-064 | Copy path by key | ⌘C / Ctrl+C with a row selected and no text selected | Copies all selected paths, one per line; server files give the path on the server. Toast "Path copied" / "\<n> paths copied". Not while the terminal was used last. | App.svelte:338-352 |
| S-065 | Arrow keys | n/a | No arrow-key navigation or type-ahead in the tree. | Sidebar.svelte:53-69 |
| S-066 | Row menu: Open in Browser | Right-click a local .html file | First item. | fileActions.ts:342-344 |
| S-067 | Row menu: Reveal | Right-click, local only | "Reveal in Finder" (macOS), "Reveal in File Explorer" (Windows), "Open Containing Folder" (Linux). | fileActions.ts:335-338; reveal.ts:7-18 |
| S-068 | Row menu: Copy Path | Right-click | Toast "Path copied". | fileActions.ts:328 |
| S-069 | Row menu: Copy Relative Path | Right-click | Toast "Relative path copied". | fileActions.ts:329 |
| S-070 | Row menu: Rename… | Right-click | Prompt "Rename", prefilled, button "Rename". Open tabs follow. An existing name is refused. | fileActions.ts:330,147-173 |
| S-071 | Row menu: New File… | Right-click | In that folder, or the file's folder. | fileActions.ts:331 |
| S-072 | Row menu: New Folder… | Right-click | As above. | fileActions.ts:332 |
| S-073 | Row menu: Compare with Selected | Right-click a file, after "Select for Compare" on another | Opens a side-by-side tab "a ↔ b". Shown only then. | fileActions.ts:345-356 |
| S-074 | Row menu: Select for Compare | Right-click a file | Remembers the file. No toast, mark or way to cancel. | fileActions.ts:357 |
| S-075 | Row menu: Diff vs HEAD | Right-click a local file in a git folder | Opens tab "\<name> (HEAD)". Also offered for unchanged and untracked files. | fileActions.ts:358-360; groups.svelte.ts:313-316 |
| S-076 | Row menu: Delete | Right-click, red, last | Confirmation, then Trash. | fileActions.ts:333,223-255 |
| S-077 | Row menu order | Right-click a file | [Open in Browser] · [Reveal] · Copy Path · Copy Relative Path — Rename… · New File… · New Folder… — [Compare with Selected] · Select for Compare · [Diff vs HEAD] — Delete. | fileActions.ts:322-364 |
| S-078 | Selection menu | Right-click inside a multi-selection | "Copy \<n> Paths", separator, "Delete \<n> Items" (red). Items inside a selected folder are not counted. | fileActions.ts:31-36,262-275; FileTree.svelte:37-41 |
| S-079 | Tree background menu | n/a | Right-click on empty tree space or the root header has no custom menu. | FileTree.svelte:34-44; ExplorerRoot.svelte:35-52 |
| S-080 | Context menu widget | All custom menus | Kept inside the window; closes on click or right-click outside. No Esc handling, arrow keys, icons, shortcuts or disabled items. | ContextMenu.svelte:1-44; ui.svelte.ts:1-6 |

## 6. Drag and drop: files

| ID | Feature | Where / how reached | States and details | Source |
|---|---|---|---|---|
| S-081 | Start a drag | Press and move 5 px on a row, tab, terminal tab or pane header | Pointer based; there is no Esc to cancel. The click after a drag is swallowed. | actions/dnd.ts:4-87 |
| S-082 | Move files in the tree | Drag rows onto a folder, a file (= its folder) or empty tree space (= root) | Target folder gets an outline, files already in it a tint, the root an outline. Dragging a selected row drags the selection ("\<n> items"). | fileActions.ts:70-106; FileTree.svelte:71-78,93,120; ExplorerRoot.svelte:51 |
| S-083 | Refused moves | Same | No highlight: into itself or a descendant, already there, from a server to anywhere else. Existing names fail with "Couldn't move …". | fileActions.ts:97-105,49-67 |
| S-084 | Local rows onto a server folder | Drag between the two trees | Uploads; originals stay (a copy, not a move). | fileActions.ts:38-48 |
| S-085 | Drop files from the OS onto the tree | Finder / file manager | Copied into the highlighted folder; a taken name gets " (1)", " (2)"… Failures are only logged. | App.svelte:97-154; lib.rs:354-376,613-629 |
| S-086 | Drop files from the OS elsewhere | Anywhere outside the tree | Each file opens as a tab. | App.svelte:146-148 |
| S-087 | Drop a folder from the OS | Anywhere, also onto the local tree | Opens as the workspace (first folder only), replacing the open one. Over a local folder row it is still opened, not copied, though the row lights up. | App.svelte:110-142 |
| S-088 | Drop from the OS onto a server folder | Server tree | Uploads everything, folders included. | App.svelte:128-133 |
| S-089 | Upload progress | Bottom of the Files section | One block per upload: "Uploading \<label>", bar, "\<sent> of \<total>", × (tooltip "Cancel"), tooltip "To \<dir> on \<host>". Gone when finished. | UploadBar.svelte:1-20; uploads.svelte.ts:37-52 |
## 7. Editor tab strip and group header

| ID | Feature | Where / how reached | States and details | Source |
|---|---|---|---|---|
| S-090 | Tab | Top of each group | Name, parent-folder hint when two tabs share a name, "●" (tooltip "Unsaved changes"), × (tooltip "Close (⌘W)"). Tooltip: path. Strip scrolls sideways. Two looks: active in its group, and active in the focused group. | TabBar.svelte:19-59 |
| S-091 | Tab menu | Right-click a tab | "Close", "Close Others", separator, "Close All". No copy path, reveal, split or pin. | TabBar.svelte:9-17 |
| S-092 | Close a tab with unsaved edits | ×, ⌘W, menu | No question. The unsaved text stays in memory and is back when the file is opened again; it is lost on quit. | groups.svelte.ts:566-580,665-674 |
| S-093 | Close Others / Close All | Menu, ⌘⌥W, ⌘⇧W | Tabs with unsaved edits stay open. | groups.svelte.ts:628-653 |
| S-094 | Drag a tab to split | Drag into a pane's outer 22% | Overlay shows left/right/top/bottom half; drop makes a new group. A group's only tab cannot split itself. | EditorGroup.svelte:26-53; groups.svelte.ts:711-741 |
| S-095 | Drag a tab to another group | Drop in a pane's centre | Moves it there; an emptied group closes. In its own pane the tab goes to the end. | groups.svelte.ts:677-709 |
| S-096 | Reorder tabs | README claims drag to reorder | The tab strip has no drop handler and nothing passes a position, so only "to the end" works. | README.md:89; TabBar.svelte:29-60; groups.svelte.ts:678,719 |
| S-097 | Virtual tabs | Compare, diff, conflict, Agent setup | "a ↔ b", "\<name> (HEAD)", "\<name> (your changes)", "Agent setup". | groups.svelte.ts:301-348 |
| S-098 | Annotate switch | Group header, ⌘⇧A, palette | Label "Annotate". Only for files with a preview; forces preview; opens the Annotations panel. | EditorGroup.svelte:83-95; App.svelte:210-217 |
| S-099 | Edit / preview button | Group header, ⌘E, palette | Eye or pencil icon; only for markdown and (macOS, local) HTML. | EditorGroup.svelte:96-114; fileKind.ts:32-38 |
| S-100 | Split right button | Group header, ⌘\ outside the terminal, palette | Disabled without a tab. The new pane shows the active file, the old one switches to another tab. | EditorGroup.svelte:115-120; groups.svelte.ts:743-764 |

## 8. Quick open, global search, command palette

| ID | Feature | Where / how reached | States and details | Source |
|---|---|---|---|---|
| S-101 | Overlay behaviour | All pickers | Modal list near the top, max 640 px. Type to filter, ↑/↓ (no wrap), Enter, Esc or click outside. Global shortcuts are off while open. | CommandPalette.svelte:202-247; App.svelte:325 |
| S-102 | Quick open | ⌘P, palette | Placeholder "Search files by name…". Fuzzy on the relative path, best 100. Row: name, server badge, path. Local and server files together. Empty: "No files match", also when no folder is open. No recent-files ordering. | QuickOpen.svelte:28-41,79-107 |
| S-103 | Global search | ⌘⇧F, palette | Placeholder "Search in files…". Plain, case-insensitive, 200 ms after typing, all open folders. | GlobalSearch.svelte:24-57,125-132 |
| S-104 | Global search results | Same | Grouped by file: name, server badge, path, count; then line number and excerpt with the hit marked. Enter/click opens the file at the line. | GlobalSearch.svelte:62-96,134-158 |
| S-105 | Global search states | Same | "Searching…", "No results" (also when no folder is open), "Couldn't search \<name>.", "Showing first 500 matches — refine the query." Local files over 1.5 MB are skipped without a word. | GlobalSearch.svelte:27-33,159-170; lib.rs:463-506 |
| S-106 | Global search limits | Same | No case, whole word, regex, include/exclude or replace. Results vanish when it closes. | GlobalSearch.svelte:125-132 |
| S-107 | Command palette | ⌘⇧P | Placeholder "Run a command…". Label left, shortcut or hint right. Fuzzy on the label only. Empty: "No matching command". No groups or recently used. | CommandPalette.svelte:181-247 |
| S-108 | Palette: standard actions | Palette | All 41 actions of section 9, in that order. "Pull requests (GitHub)" only with a local git folder. macOS-only actions (keep awake, voice) are listed everywhere. | CommandPalette.svelte:32-40; keymap.svelte.ts:51-93 |
| S-109 | Palette: New agent terminal (\<agent command>) | Palette | Opens the panel and runs the configured command (default `claude`). On the server when connected. | CommandPalette.svelte:41-49 |
| S-110 | Palette: Split terminal / Split terminal: add a pane | Palette, hint "⌘\ in terminal" | Second label when already split. | CommandPalette.svelte:50-58 |
| S-111 | Palette: arrange panes | Palette, only when split | Names the next layout: "Stack terminal panes (top / bottom)", "Terminal panes on one line", "Terminal panes in a grid", "Terminal panes side by side". | CommandPalette.svelte:59-67; termSplit.ts:209-221 |
| S-112 | Palette: Connect to server… | Palette, hint "SSH" | "Connect to another server…" when connected. Opens the Servers view and focuses Host. | CommandPalette.svelte:68-73; App.svelte:178-182 |
| S-113 | Palette: Disconnect from \<name> (closes its terminals here) | Palette, connected | See section 11. | CommandPalette.svelte:74-81 |
| S-114 | Palette: Show \<name>'s folder in the explorer | Palette, connected and not shown | Hint: the start folder. | CommandPalette.svelte:82-90 |
| S-115 | Palette: Open a folder on \<name>… | Palette, connected | Folder prompt. | CommandPalette.svelte:91-96 |
| S-116 | Palette: New local terminal (on this computer) | Palette, connected | The only way to get a local shell while connected. | CommandPalette.svelte:97-105 |
| S-117 | Palette: New worktree + agent… | Palette, local git folder, hint "git" | See section 10. | CommandPalette.svelte:107-122 |
| S-118 | Palette: Switch to worktree: \<branch> | Palette, one per other worktree | Opens it as the folder. Hint: path. Short commit id when detached. | CommandPalette.svelte:123-131 |
| S-119 | Palette: Remove worktree: \<branch> | Palette, not for the main one | See section 10. | CommandPalette.svelte:132-139 |
| S-120 | Palette: Close folder | Palette, local folder open | Hint: path. | CommandPalette.svelte:142-144 |
| S-121 | Palette: Close \<server>'s folder in the explorer | Palette, server folder open | Stays connected. | CommandPalette.svelte:145-152 |
| S-122 | Palette: Open recent: \<name> | Palette | Up to 8 folders, without the open one. Hint: path. | CommandPalette.svelte:153-162 |
| S-123 | Not in the palette | n/a | New window, theme, dock side, rename terminal, check for update, sidebar side, showing Files or Servers by name. | keymap.svelte.ts:51-93; CommandPalette.svelte:32-164 |

## 9. Keyboard shortcuts: full default keymap

| ID | Feature | Where / how reached | States and details | Source |
|---|---|---|---|---|
| S-124 | Open folder | `` ⌘O `` (`` Mod+O ``); palette | `openFolder`. | keymap.svelte.ts:52,96 |
| S-125 | Quick open (find file) | `` ⌘P `` (`` Mod+P ``); palette | `quickOpen`. | keymap.svelte.ts:53,97 |
| S-126 | Search in files | `` ⌘⇧F `` (`` Mod+Shift+F ``); palette | `globalSearch`. | keymap.svelte.ts:54,98 |
| S-127 | Command palette | `` ⌘⇧P `` (`` Mod+Shift+P ``); palette | `commandPalette`. | keymap.svelte.ts:55,99 |
| S-128 | Save file | `` ⌘S `` (`` Mod+S ``); palette | `save`. | keymap.svelte.ts:56,100 |
| S-129 | Go to line | `` ⌘G `` (`` Mod+G ``); palette | `gotoLine`. Edit mode only | keymap.svelte.ts:57,101 |
| S-130 | Toggle edit / preview | `` ⌘E `` (`` Mod+E ``); palette | `toggleView`. Markdown, and HTML on macOS | keymap.svelte.ts:58,102 |
| S-131 | Collapse / expand the sidebar | `` ⌘B `` (`` Mod+B ``); palette | `toggleSidebar`. | keymap.svelte.ts:59,103 |
| S-132 | Show / hide Outline in the sidebar | `` ⌘⇧O `` (`` Mod+Shift+O ``); palette | `toggleOutline`. | keymap.svelte.ts:60,104 |
| S-133 | Close tab | `` ⌘W `` (`` Mod+W ``); palette | `closeTab`. | keymap.svelte.ts:61,105 |
| S-134 | Close other tabs | `` ⌘⌥W `` (`` Mod+Alt+W ``); palette | `closeOtherTabs`. | keymap.svelte.ts:62,106 |
| S-135 | Close all tabs | `` ⌘⇧W `` (`` Mod+Shift+W ``); palette | `closeAllTabs`. | keymap.svelte.ts:63,107 |
| S-136 | Split right | `` ⌘\ `` (`` Mod+\ ``); palette | `splitRight`. In the terminal: add a pane | keymap.svelte.ts:64,108 |
| S-137 | Next tab | `` ⌃Tab `` (`` Ctrl+Tab ``); palette | `nextTab`. Cannot match off macOS (see problem 6) | keymap.svelte.ts:65,109 |
| S-138 | Previous tab | `` ⌃⇧Tab `` (`` Ctrl+Shift+Tab ``); palette | `prevTab`. Cannot match off macOS (see problem 6) | keymap.svelte.ts:66,110 |
| S-139 | Focus next group | `` ⌘⌥→ `` (`` Mod+Alt+ArrowRight ``); palette | `focusNextGroup`. In a split terminal: next pane | keymap.svelte.ts:67,111 |
| S-140 | Focus previous group | `` ⌘⌥← `` (`` Mod+Alt+ArrowLeft ``); palette | `focusPrevGroup`. In a split terminal: previous pane | keymap.svelte.ts:68,112 |
| S-141 | Zoom in | `` ⌘= `` (`` Mod+= ``); palette | `zoomIn`. | keymap.svelte.ts:69,113 |
| S-142 | Zoom out | `` ⌘- `` (`` Mod+- ``); palette | `zoomOut`. | keymap.svelte.ts:70,114 |
| S-143 | Reset zoom | `` ⌘0 `` (`` Mod+0 ``); palette | `zoomReset`. | keymap.svelte.ts:71,115 |
| S-144 | Format JSON | `` ⌥⇧F `` (`` Alt+Shift+F ``); palette | `formatDoc`. JSON files only; otherwise does nothing | keymap.svelte.ts:72,116 |
| S-145 | Minify JSON | `` ⌘⇧M `` (`` Mod+Shift+M ``); palette | `minifyDoc`. JSON files only; otherwise does nothing | keymap.svelte.ts:73,117 |
| S-146 | Toggle terminal | `` ⌃` `` (`` Ctrl+` ``); palette | `toggleTerminal`. Cannot match off macOS (see problem 6) | keymap.svelte.ts:74,118 |
| S-147 | New terminal session | `` ⌘T `` (`` Mod+T ``); palette | `newTerminal`. | keymap.svelte.ts:75,119 |
| S-148 | Next terminal session | `` ⌘⌥↓ `` (`` Mod+Alt+ArrowDown ``); palette | `nextTerminal`. Only while the panel is open | keymap.svelte.ts:76,120 |
| S-149 | Previous terminal session | `` ⌘⌥↑ `` (`` Mod+Alt+ArrowUp ``); palette | `prevTerminal`. Only while the panel is open | keymap.svelte.ts:77,121 |
| S-150 | Close terminal session | `` ⌘X `` (`` Mod+X ``); palette | `closeTerminal`. By key only with the terminal focused (not in a chat's text box); from the palette always | keymap.svelte.ts:78,122 |
| S-151 | Focus terminal / editor | `` ⌘J `` (`` Mod+J ``); palette | `focusTerminal`. | keymap.svelte.ts:79,123 |
| S-152 | Switch terminal pane (split) | `` ⌘⌥J `` (`` Mod+Alt+J ``); palette | `switchTerminalPane`. Missing from the README table | keymap.svelte.ts:80,124 |
| S-153 | Unsplit terminal (back to one pane) | `` ⌘⇧\ `` (`` Mod+Shift+\ ``); palette | `unsplitTerminal`. By key only in the terminal | keymap.svelte.ts:81,125 |
| S-154 | Toggle annotate mode | `` ⌘⇧A `` (`` Mod+Shift+A ``); palette | `toggleAnnotate`. | keymap.svelte.ts:82,126 |
| S-155 | Browse skills, agents & commands | No default key; palette | `browseSkills`. | keymap.svelte.ts:83,129 |
| S-156 | Pull requests (GitHub) | No default key; palette | `browsePrs`. Palette entry only in a local git folder; the key works anywhere | keymap.svelte.ts:84,130 |
| S-157 | Agent setup: skills, rules and subagents (beta) | No default key; palette | `agentSetup`. | keymap.svelte.ts:85,131 |
| S-158 | Show / hide Meters in the sidebar | No default key; palette | `toggleMeters`. | keymap.svelte.ts:86,132 |
| S-159 | Voice input (hold to talk, or tap to start / stop) | No default key; palette | `toggleVoice`. macOS; listed everywhere | keymap.svelte.ts:87,133 |
| S-160 | Keep awake on / off (macOS) | No default key; palette | `toggleKeepAwake`. macOS; listed everywhere | keymap.svelte.ts:88,134 |
| S-161 | New Claude session (chat UI) | No default key; palette | `newClaudeUi`. | keymap.svelte.ts:89,135 |
| S-162 | Resume Claude session… | No default key; palette | `resumeClaude`. | keymap.svelte.ts:90,136 |
| S-163 | Show the Claude session as chat UI / as terminal | No default key; palette | `toggleClaudeView`. Active session only | keymap.svelte.ts:91,137 |
| S-164 | Open settings | `` ⌘, `` (`` Mod+, ``); palette | `openSettings`. | keymap.svelte.ts:92,138 |

### Fixed keys (not in the keymap, not rebindable)

| ID | Feature | Where / how reached | States and details | Source |
|---|---|---|---|---|
| S-165 | ⌘1-⌘9 / Ctrl+1-9 | Anywhere | Select tab n of the active group. | App.svelte:362-367 |
| S-166 | ⌘F / Ctrl+F | Anywhere | Find in the active editor or markdown preview. | App.svelte:354-360; groups.svelte.ts:364-381 |
| S-167 | Ctrl+C in a Claude chat | Terminal area, chat active | Stop, clear or exit as in a terminal. Off macOS selected text is copied instead. | App.svelte:327-336 |
| S-168 | ⌘C on tree rows, Enter, ⌘⌫/Delete, Esc | Files tree | See section 5. | App.svelte:338-352; Sidebar.svelte:53-69 |
| S-169 | ⌘⇧N | Native menu | New window. | lib.rs:655-658 |
| S-170 | Right Option (hold or tap), Esc | Voice input, macOS | Other inventory; status pill in section 14. | StatusBar.svelte:110-119 |
| S-171 | Prompt keys | Prompt dialog | Enter submits, Esc cancels; in the multi-line form ⌘↵ / Ctrl+Enter submits. | PromptModal.svelte:29-48 |
| S-172 | ⌘↵ in pickers | Pull requests, Skills | Open on GitHub; type `/name` in the terminal. | PrPicker.svelte:117-123; SkillsPicker.svelte:90-94 |
| S-173 | Rebinding | Settings ▸ Shortcuts | Click the key, "Press keys…", Esc cancels; "not set" when empty; "reset all". No conflict warning; the first matching action wins. Resetting or clearing a single one has no control. | Settings.svelte:583-597,1325-1345; keymap.svelte.ts:206-226 |

## 10. Worktrees and pull requests

| ID | Feature | Where / how reached | States and details | Source |
|---|---|---|---|---|
| S-174 | New worktree + agent… | Palette | Prompt "New worktree", placeholder "branch name, e.g. fix/login", "Create". Creates or reuses `<repo>.worktrees/<branch>`; a missing branch starts from HEAD. Then a local agent terminal opens in it, named after the branch. The open folder does not change. | CommandPalette.svelte:108-122; worktrees.svelte.ts:42-59; git.rs:146-205 |
| S-175 | Worktree creation errors | Toast | "Invalid branch name", "\<dir> already exists and is not a worktree", "\<dir> is already a worktree for \<branch>", "This repository has no main worktree", or git's text. No progress shown while git runs. | git.rs:146-205; worktrees.svelte.ts:47-52 |
| S-176 | Remove worktree | Palette | Refused with a toast when it is the open folder or a terminal started in it. Otherwise confirms. Never forced: git refuses uncommitted changes. Branch is kept. | worktrees.svelte.ts:61-85 |
| S-177 | Pull requests picker | Palette "Pull requests (GitHub)", no default key | Placeholder "Search open pull requests…". Up to 30 open PRs. | PrPicker.svelte:128-174; git.rs:364-380 |
| S-178 | PR row | Same | "#n title", "draft" tag, author · branch, checks "\<n> ok" / "\<n> failed" (red) / "\<n> pending", review "approved" / "changes requested" / "review required". Tooltip: URL. | PrPicker.svelte:57-61,138-158 |
| S-179 | Check out a PR | Enter or click | Worktree `pr-<n>`, agent terminal named "PR #\<n>", review prompt on the clipboard, toast. Meanwhile the list is locked and the footer says "Checking out #\<n>…" (Esc still closes the list). | PrPicker.svelte:63-94,107-110 |
| S-180 | Open a PR on GitHub | ⌘↵ / Ctrl+Enter only | No mouse way. Footer: "↵ check out in a new worktree · ⌘↵ open on GitHub". | PrPicker.svelte:96-99,168-174 |
| S-181 | PR states | Same | "Asking GitHub…", "No open pull requests", "Nothing matches", "GitHub CLI not found. Install it from https://cli.github.com, then run: gh auth login", "GitHub CLI is not signed in. Run: gh auth login", "GitHub CLI did not answer in time. Check your connection.", or gh's text. | PrPicker.svelte:26-31,160-166; git.rs:349-362 |
| S-182 | Browse skills, agents & commands | Palette, no default key | Enter opens the file; ⌘↵ types `/name ` into the active terminal (not for agents). Details in another inventory. | SkillsPicker.svelte:57-138 |

## 11. Servers

| ID | Feature | Where / how reached | States and details | Source |
|---|---|---|---|---|
| S-183 | Servers panel | Rail, palette, status chip | Form, recent hosts and Tailscale machines in one section. | ServerPanel.svelte:66-192 |
| S-184 | Current connection | Top of the panel, connected | Dot, "Connected to \<name>" or "Reconnecting to \<name>", OS and architecture, buttons "New terminal" and "Disconnect". | ServerPanel.svelte:69-79 |
| S-185 | Host field | Panel | Placeholder "user@host, or a name from ~/.ssh/config". Prefilled with the current or last host. Enter connects. | ServerPanel.svelte:7,94-105 |
| S-186 | Folder field | Panel | Placeholder "~"; starting folder for new terminals and the explorer. | ServerPanel.svelte:106-116 |
| S-187 | Show this folder in the explorer | Checkbox | On by default, remembered. | ServerPanel.svelte:117-125; servers.svelte.ts:80-93 |
| S-188 | Connect / Cancel | Panel | "Connect" (disabled without host), "Connecting…" while busy with "Cancel" (Esc in a field also cancels, though the fields are disabled then: Esc effect UNSURE). | ServerPanel.svelte:50-58,126-131 |
| S-189 | Connect steps | Panel, busy | "Connecting...", "Approve this login in your browser, then come back.", "Downloading the server helper (under 1 MB, once per version)...", "Installing the server helper in ~/.playdown on the server..." | ServerPanel.svelte:17-22,133-137 |
| S-190 | Login approval | Panel | Tailscale's own site: link + "Open login page" ("Approve login" on a reconnect). Any other login address: text only, to copy. | ServerPanel.svelte:80-91,138-146 |
| S-191 | Connect failure | Red text in the panel | E.g. "The server refused the login. Set up an SSH key for it, or turn on Tailscale SSH there…", "Unknown host: …", "Can't reach … Is it online, with SSH on?", "The server's host key changed…", "… runs \<OS>. Remote servers are Linux only for now.", "No server helper for \<arch> processors yet.", "Timed out waiting for the login." | ServerPanel.svelte:147-149; servers.rs:711-771,1349-1381 |
| S-192 | Recent servers | Panel "Recent" | Up to 8. Click fills Host, double-click connects. No remove. Hidden while busy. | ServerPanel.svelte:152-162; servers.svelte.ts:124-127 |
| S-193 | Tailscale list | Panel "Tailscale" | Online and Linux first. Dot, name, "\<os> · Tailscale SSH · offline". Offline or non-Linux greyed but clickable (tooltip "Remote servers are Linux only for now"). Click fills, double-click connects. | ServerPanel.svelte:163-180; servers.rs:1633-1651 |
| S-194 | Tailscale list states | Same | "Looking...", "No other machines on your tailnet.", "Tailscale isn't installed on this computer.", "Tailscale isn't connected on this computer." Asked once per panel, on first hover or focus: until then it reads "Looking...". No refresh. | ServerPanel.svelte:33-44,181-183; servers.rs:1635-1644 |
| S-195 | Panel note | Bottom of the panel | "Terminals you open while connected run on the server, and keep running if the connection drops. Files you drop on a server folder in the explorer are uploaded there. Linux servers, with SSH key or Tailscale SSH login." | ServerPanel.svelte:186-190 |
| S-196 | After connecting | Automatic | Terminal panel opens; sessions already running there come back as tabs, else one terminal starts; the folder shows in the explorer. New terminals now open on the server. | servers.svelte.ts:153-173 |
| S-197 | Connect to the same host again | Connect | Only changes the starting folder. | servers.svelte.ts:139-145 |
| S-198 | Switch servers | Connect to another host | One current server per window; tabs on the old one keep working, and it is let go when nothing uses it. | servers.svelte.ts:239-253 |
| S-199 | Disconnect | Panel button, palette | Closes its terminals, tabs and folder here. Confirms only with unsaved files, not for running terminals. Adopted sessions keep running there. | servers.svelte.ts:205-236 |
| S-200 | Dropped connection | Automatic | Amber dot, reconnects by itself, terminal prints "[connection lost - reconnecting...]", later the screen is replayed. If a login is needed: "[to reconnect, approve the login: \<url>]". | TerminalView.svelte:234-255; servers.svelte.ts:266-284 |
| S-201 | Save conflict on a server file | ⌘S | Dialog "Save": "Replace", "Use the server's", "Compare first". Compare opens "\<name> (your changes)". Server files only: a local save never checks. | groups.svelte.ts:100-139; tauri/fs.ts:106-135 |
| S-202 | Not possible with server files | n/a | Git diff, gutter baseline, worktrees, PRs, HTML preview, Reveal, Open in Browser, download to this computer, chat UI. | fileActions.ts:335-360; fileKind.ts:35-38; claude-ui/store:45-52 |

## 12. Dialogs that ask something

| ID | Feature | Where / how reached | States and details | Source |
|---|---|---|---|---|
| S-203 | Prompt dialog | In-app modal | Title, optional detail, input (selected) or text area, "Cancel" and a named button ("OK" by default). Empty input does nothing. Uses: Rename, New File, New Folder, Rename terminal, New worktree, Open a folder on \<server>. App shortcuts stay active behind it. | PromptModal.svelte:51-84; App.svelte:325 |
| S-204 | Rename terminal | Double-click a terminal tab, or its menu | Title "Rename terminal", placeholder "e.g. verifier", "Rename". An empty name is not accepted, so the automatic title cannot be restored. | TerminalPanel.svelte:26-37; PromptModal.svelte:24-27; terminal.svelte.ts:350-354 |
| S-205 | Delete | System dialog, title "Delete" | `Move "<name>" to Trash?`, or "Move \<n> items (a, b, c, d, ...) to Trash?"; server: "Move … to the trash on the server (~/.playdown/trash)?"; mixed: "… The \<n> on the server go to its own (~/.playdown/trash)." | fileActions.ts:223-240 |
| S-206 | Close folder | System dialog, title "Close Folder" | "Close the folder? Unsaved changes will be lost." Only with unsaved changes. | fileActions.ts:134-139 |
| S-207 | Disconnect | System dialog, title "Disconnect" | "A file on \<server> has unsaved changes. Disconnect and lose them?" (or "\<n> files … have"). Button "Disconnect". | servers.svelte.ts:215-221 |
| S-208 | Remove worktree | System dialog, title "Remove worktree" | `Remove the worktree for "<branch>"?`, path, "The branch is kept." | worktrees.svelte.ts:72-76 |
| S-209 | Restart after an update | System dialog, from Settings | "Restart into v\<x>?": "Every Playdown window closes and Playdown opens again." plus "\<n> terminals in this window, with any agent running there, will be closed." and "Unsaved changes will be lost." when true. Counts this window only. Button "Restart". | appUpdate.svelte.ts:53-65 |
| S-210 | Update states | Settings ▸ General ▸ Updates | checking, installing, installed (offers restart), found with way `install` / `command` / `page`, error "Could not check for an update: …" / "Update failed: …". Survives closing Settings. | appUpdate.svelte.ts:12-51 |
| S-211 | No confirmation | n/a | Kill terminal, close tab, close window, quit, replace the open folder. | terminal.svelte.ts:580-594; groups.svelte.ts:566-580; lib.rs:852-873 |

## 13. Toasts and system notifications

| ID | Feature | Where / how reached | States and details | Source |
|---|---|---|---|---|
| S-212 | Explorer toasts | Toast | "Path copied", "\<n> paths copied", "Relative path copied", "Moved \<n> items to \<folder>", "Moved \<n> items to Trash" (one item: no toast), "Couldn't open / move / rename / delete / create …", "Couldn't show it in the file manager: …" | fileActions.ts:66-67,169,253-259; workspace.svelte.ts:185; reveal.ts:17 |
| S-213 | Upload toasts | Toast | "Uploaded \<label>", "Upload of \<label> failed: …", "Upload failed: …", "Couldn't cancel: …". Cancelled: silent. | uploads.svelte.ts:23-52 |
| S-214 | Save toast | Toast | "Couldn't save \<name>: …". A successful save shows nothing but the lost dot. | groups.svelte.ts:119-122 |
| S-215 | JSON toasts | Format / Minify JSON | "JSON formatted ✓" (also after minify), "Already formatted", "Invalid JSON (line \<n>): …" | groups.svelte.ts:262-299 |
| S-216 | Worktree and PR toasts | Toast | "Worktree ready: \<path>", "Removed worktree \<name>", "This worktree is the open folder. Switch to another one first.", "Close the terminals running in this worktree first.", "PR #\<n> is ready in a new terminal. Review prompt copied - paste it into the agent." (6 s) | worktrees.svelte.ts:58-82; PrPicker.svelte:86 |
| S-217 | Server toast | Toast | "Couldn't open \<folder> on \<server>: …" | servers.svelte.ts:102-104 |
| S-218 | Terminal split toast | ⌘⌥J when not split | "The terminal isn't split - press ⌘\ in the terminal to split it." | App.svelte:237-240 |
| S-219 | Chat/terminal switch toasts | Toast | "Switching to chat UI…", "Send a message first: this session has nothing to continue yet.", "Claude or one of its agents is working. Wait until it ends (or stop it), then try again.", "Claude UI sessions run on this computer. Use a terminal for server folders.", "Claude Code closed. To go on with this chat, run claude --resume here." | claude-ui/store:22,45-52,105-172 |
| S-220 | Keep awake toast | Toast | "Keep awake failed: …" | keepAwake.svelte.ts:45-51 |
| S-221 | Notification: Agent needs input | System | Body: terminal name. When the agent rings the bell (or a chat asks) and you are not looking at it. | terminal.svelte.ts:446-461,276-277 |
| S-222 | Notification: Agent finished | System | For a hidden terminal only while Playdown is unfocused; for a chat also when merely hidden. | terminal.svelte.ts:552-560,274-279 |
| S-223 | Notification: Command failed (exit \<n>) / Command finished | System | Shell commands over 10 s while you look elsewhere. Ctrl+C (130) never notifies. | terminal.svelte.ts:507-515 |
| S-224 | Notification rules | Setting, on by default | One switch for all. Permission asked at the first one. Clicking has no handler in the code (does not jump to the terminal). | settings.svelte.ts:91-92; tauri/notify.ts:7-20 |

## 14. Status bar

| ID | Feature | Where / how reached | States and details | Source |
|---|---|---|---|---|
| S-225 | File path | Left | Relative path of the active tab, tooltip full path; diff tabs show their name; hidden for Agent setup. "●" (tooltip "Unsaved"). | StatusBar.svelte:82-104 |
| S-226 | Counts | Right | "\<n>w · \<n>c · \<n>L", for every tab, also images and diffs (0w). | StatusBar.svelte:87-95,107-109 |
| S-227 | Voice pill | While recording or transcribing | Dot, seconds, level bar; "Transcribing…". Tooltip explains the keys. Not clickable. | StatusBar.svelte:110-119 |
| S-228 | Zoom | Always | "100%". Text only, no click. | StatusBar.svelte:120 |
| S-229 | Meters chip | Setting, off by default | "CPU \<n>% · RAM \<x>/\<y> GB", "Busy" (CPU 70%+) or "Critical" (90%+), or by memory pressure. Click shows Meters. | StatusBar.svelte:15-19,121-131; meters.svelte.ts:205-223 |
| S-230 | Agent chip | When any terminal is working, blocked or done | Spinner + count, red ● + count, green ● + count. Tooltip "Agent status — click to open". Click opens the panel and jumps to the first blocked, else first done; repeated clicks do not walk through them. | StatusBar.svelte:21-38,132-148 |
| S-231 | Server chip | While a server is current | Dot (green connected, amber reconnecting) + name. Tooltip "\<host>: \<phase> (click for options)". Click opens the Servers view. | StatusBar.svelte:149-157; app.css:2760-2780 |
| S-232 | Terminal button | Always | "❯_", tooltip "Toggle terminal (Ctrl+`)". No on state. | StatusBar.svelte:158 |
| S-233 | Keep awake cup | macOS only | Label when on: "Awake · agents" / "Agents" (waiting), "Awake", "Awake 1h 20m". Coffee colour when off, filled while it holds the Mac awake. | StatusBar.svelte:43-56,160-176; app.css:3593-3613 |
| S-234 | Keep awake menu | Click the cup | "While agents are working", "For 1 hour", "For 2 hours", "For 4 hours", "Until I turn it off" — "Keep the screen on too" — "Off". "✓ " marks the choice. Same for all windows; agents mode lets go 5 minutes after the last one stops. | StatusBar.svelte:58-78; keep_awake.rs:57 |
| S-235 | Keep awake action | Palette, no default key | Off ⇄ "Until I turn it off" only. | keepAwake.svelte.ts:62-64 |
| S-236 | Theme button | Always | 🌙 dark, 🌗 dim, ☀️ light. Click cycles and leaves auto mode for good. Tooltip "Cycle theme" or "Theme: \<x> (auto)". | StatusBar.svelte:177-183; settings.svelte.ts:548-574 |
| S-237 | Settings button | Always | "⚙", tooltip "Settings (⌘,)". | StatusBar.svelte:184 |
| S-238 | Not in the status bar | n/a | Git branch, line/column, language, encoding. | StatusBar.svelte:98-186 |

## 15. Terminal panel

| ID | Feature | Where / how reached | States and details | Source |
|---|---|---|---|---|
| S-239 | Show / hide | Ctrl+`, "❯_", × in the panel (tooltip "Close (Ctrl+`)"), palette | Hiding keeps all sessions. The first opening starts one shell; reopening with none left shows the empty state. | App.svelte:54-59,465-467; TerminalPanel.svelte:121-128,320 |
| S-240 | Dock bottom | Default | Header "TERMINAL" + buttons and a vertical session list on the panel's right. Default 240 px; 120 px to 85% of the window. | TerminalPanel.svelte:410-420,182-201; settings.svelte.ts:80-82 |
| S-241 | Dock right | Button (tooltip "Dock right" / "Dock bottom") | Header with a horizontal tab strip on top. Default 480 px; 240 px to 80%. Remembered. | TerminalPanel.svelte:302-319,337-345 |
| S-242 | Resize panel | Drag its edge | Both docks; size remembered per dock. | TerminalPanel.svelte:182-201,330-334 |
| S-243 | ＋ menu | Button "New terminal or Claude session" | "New terminal  ⌘T" · "New Claude session (chat UI)" — "New Claude session (terminal)" · "Resume Claude session…". "(terminal)" runs the configured agent command, whatever it is. | TerminalPanel.svelte:41-51,297-301 |
| S-244 | New terminal | ⌘T, ＋ menu, Servers panel | Starts in the open folder, or on the connected server. In a split it takes the focused pane's place. | terminal.svelte.ts:208-235,417-426 |
| S-245 | Session tab | List or strip | Status mark, server name chip, blue "UI" chip for a chat, "\<n>: \<name>", red "x\<code>" (last command failed; tooltip "The last command exited with code \<n>"), × (tooltip "Kill"). Cream = focused, cream border = also on screen in the split. | TerminalPanel.svelte:204-242; app.css:3832-3930 |
| S-246 | Session tab tooltip | Hover | "\<n>: \<name> on \<server> — \<status> (double-click to rename, drag into the panel to split)" | TerminalPanel.svelte:219 |
| S-247 | Session name | Automatic | Your name, else the title the program sets, else the shell's name. | terminal.svelte.ts:345-348 |
| S-248 | Status: idle | Hollow ring | Nothing going on. | app.css:1776-1786 |
| S-249 | Status: working | Spinner | Guessed from output rate (over 2 KB in a second starts it, about 4 quiet seconds end it), or held while the agent says it waits for subagents. | terminal.svelte.ts:428-444,463-470,524-569 |
| S-250 | Status: blocked | Pulsing red dot | The program rang the bell. Stays until you type there; looking does not clear it. | terminal.svelte.ts:446-479 |
| S-251 | Status: done | Green dot | Finished while not on screen. Stays until you type. | terminal.svelte.ts:552-560,417-426 |
| S-252 | Exit code badge | zsh, new terminals, setting on by default | Cleared when the next command starts. | terminal.svelte.ts:481-516; settings.svelte.ts:93-94 |
| S-253 | Terminal menu | Right-click a local tab or pane header | "Rename…", ["Hide from split"] — ["Show as chat UI" or "Show as chat UI (when Claude is idle)", when it runs Claude Code] — "Kill" (red). | TerminalPanel.svelte:78-104 |
| S-254 | Chat row menu | Right-click a chat tab | "Rename…", ["Hide from split"] — "Show as terminal" or "Show as terminal (when Claude is idle)", ["Copy session id"] — "Kill" (red). | TerminalPanel.svelte:105-119 |
| S-255 | Server terminal menu | Right-click a server tab | None of Playdown's. Rename by double-click, kill with ×. | TerminalPanel.svelte:83-85 |
| S-256 | Kill | ×, menu, ⌘X with the terminal focused, palette | Never asks, even with a running agent. ⌘X on the last one also closes the panel; × leaves the empty state. | terminal.svelte.ts:580-594; App.svelte:262-267,371-373 |
| S-257 | Empty state | No sessions | "No terminal sessions". No button. | TerminalPanel.svelte:405-407 |
| S-258 | Chat UI ⇄ terminal | Speech-bubble button, menu, palette | Shown for a chat or a local terminal running Claude Code. Tooltips "Show this Claude session as a terminal" / "…as chat UI". Between turns only. | TerminalPanel.svelte:53-76,284-296; claude-ui/store:105-177 |
| S-259 | Next / previous session | ⌘⌥↓ / ⌘⌥↑ | Wraps. Only while the panel is open. | terminal.svelte.ts:571-578; App.svelte:260-261 |
| S-260 | Editor ⇄ terminal focus | ⌘J | Opens the panel when hidden. | App.svelte:248-255 |
| S-261 | Reorder sessions | n/a | Not possible: dragging only places panes. | TerminalPanel.svelte:166-180 |

## 16. Terminal split panes

| ID | Feature | Where / how reached | States and details | Source |
|---|---|---|---|---|
| S-262 | Split / add a pane | Button (tooltip "Split terminal (⌘\ in terminal)" / "Add a pane (⌘\ in terminal)"), ⌘\, palette | Shows the next tab not on screen, or a new shell. Goes in the roomiest pane; no upper limit. | TerminalPanel.svelte:245-261; terminal.svelte.ts:145-162; termSplit.ts:122-132 |
| S-263 | Pane header | Each pane when split, 22 px | Status mark, "\<n>: \<name>", × "Hide from split (the terminal goes on as a tab)". Click focuses, drag moves (tooltip "Drag to move this terminal"), right-click = tab menu. | TerminalPanel.svelte:363-387 |
| S-264 | Focused pane | Split | 2 px accent frame; others a faint one. | app.css:1968-1977 |
| S-265 | Drop on a pane's edge | Drag a tab or header; outer 28% | Goes beside that pane; the half lights up. | termSplit.ts:172-199; TerminalPanel.svelte:399-404 |
| S-266 | Drop on the panel's rim | Outer 14 px, when split | Takes that whole side. | termSplit.ts:174-181; TerminalPanel.svelte:166-175 |
| S-267 | Drop in a pane's middle | Drag | Takes its place; two visible panes swap. | terminal.svelte.ts:164-182 |
| S-268 | Resize panes | Drag a divider; double-click evens it | Each pane keeps about a tenth. Not remembered. | TerminalPanel.svelte:153-164,388-397; termSplit.ts:147-162 |
| S-269 | Arrange | Circular-arrow button when split, palette | Cycles grid / one line / stacked (two panes: side by side / stacked), sizes evened. Tooltip "Arrange: \<next layout>". The choice is remembered for new splits. | TerminalPanel.svelte:262-272; terminal.svelte.ts:184-190; termSplit.ts:201-242 |
| S-270 | Unsplit | Button (tooltip "Unsplit: show only the focused pane (⌘⇧\ in terminal)"), ⌘⇧\, palette | The others go on as tabs. The layout is forgotten. | TerminalPanel.svelte:273-282; terminal.svelte.ts:192-195 |
| S-271 | Move between panes | ⌘⌥→ / ⌘⌥← (stops at the ends), ⌘⌥J (goes round) | In the editor the arrow keys move between groups. | terminal.svelte.ts:125-143; App.svelte:229-240 |
| S-272 | Click another tab while split | Session list | A visible one takes the focus; a hidden one replaces the focused pane. | terminal.svelte.ts:417-423 |

## 17. Terminal view

| ID | Feature | Where / how reached | States and details | Source |
|---|---|---|---|---|
| S-273 | Terminal | Panel | JuliaMono 13 px, blinking cursor, 5,000 lines of history, colours follow the theme, text follows app zoom. No own font setting here. | TerminalView.svelte:81-93,273-282 |
| S-274 | Process ended | In the terminal | "[process exited]"; the tab stays, no restart button. | TerminalView.svelte:228-230 |
| S-275 | Start failure | In the terminal | "[\<error>]" in red. | TerminalView.svelte:318-320 |
| S-276 | Used by a remote device | Cover over the terminal | Phone icon, "In use on another device", "A remote device is driving this terminal, so it is sized to that screen.", button "Take back here". No typing until then. Goes away when the device leaves. | TerminalView.svelte:95-120,507-516 |
| S-277 | Actions from a paired device | Bridge | A device can open, close and rename tabs here, and start an agent login. | terminal.svelte.ts:603-628 |
| S-278 | Paste into the terminal | From annotations, skills | Goes to the active terminal without Enter (bracketed paste when the program supports it). | TerminalView.svelte:441-453 |
| S-279 | Not there | n/a | No search in the output, no clickable links (no such xterm add-on is installed), no custom right-click menu, no clear command. | package.json:36-39; TerminalView.svelte:273-285,497-517 |

## UX problems seen in the current UI

Each follows from the code; none was observed in a running app.

**Can lose work**
1. Closing a window or quitting never asks, with unsaved files or running agents (lib.rs:852-873). Kill terminal never asks either.
2. Closing an unsaved tab gives no warning. The text survives in memory with no sign of it, and is lost on quit (groups.svelte.ts:566-580,665-674). "Close All" behaves differently: it keeps unsaved tabs.
3. `playdown <dir>` with several windows open: every window listens to the same broadcast, so all of them should switch folder (lib.rs:807; App.svelte:93). Also, a new window in an app started with a folder opens that same folder (lib.rs:446-451).
4. One file watcher exists for the whole app and opening a folder replaces it (lib.rs:39-42,540-573), so opening a folder in a second window should stop auto-reload in the first.
5. Local saves do not check whether the file changed on disk; only server files get the conflict dialog (tauri/fs.ts:106-135).

**Shortcuts that do not work or mislead**
6. Off macOS, Ctrl is always read as `Mod`, so the defaults ``Ctrl+` ``, `Ctrl+Tab` and `Ctrl+Shift+Tab` can never match (keymap.svelte.ts:109-118,160-170).
7. README says all shortcuts are rebindable; ⌘1-9, ⌘F, ⌘⇧N and the tree keys are not. Rebinding gives no conflict warning and has no per-shortcut reset or clear.
8. Tooltips and hints show fixed macOS keys (start page, "New terminal  ⌘T", status bar), even after rebinding or on Linux.
9. ⌘X kills a terminal, without asking, when the terminal has focus; the same key is Cut everywhere else.
10. Enter in the tree renames instead of opening, and there are no arrow keys.
11. App shortcuts stay active behind the prompt dialog: ⌘W there closes a tab (App.svelte:325).

**Hidden features**
12. The Files header buttons appear only on hover or focus (app.css:3817-3827).
13. Worktrees and pull requests exist only in the command palette; new window only in the native menu. Neither place mentions the other.
14. Opening a PR on GitHub, and typing a skill into the terminal, work only with ⌘↵.
15. Rename terminal, reset a divider, connect to a recent server and open HTML in the browser depend on double-click. Terminal rename is the only one with a tooltip.
16. "Select for Compare" gives no feedback and marks nothing.
17. Server terminals have no context menu, while local ones do (TerminalPanel.svelte:85).
18. While connected to a server, a local terminal is available only through the palette.
19. The Tailscale list says "Looking..." before it has started looking; it cannot be refreshed.

**Several ways to do one thing, or one control doing two**
20. Terminal toggle has four entry points; Agent setup, Meters and Outline have two or three each.
21. The rail mixes four toggles with one button that opens a tab (Agent setup), told apart only by a thin line.
22. "Split right" also splits the terminal, depending on where you last clicked; the palette lists it next to "Split terminal". "Focus next group" likewise moves between terminal panes.
23. The arrange button names the layout it will switch to, not the current one.
24. "Open folder" means a system picker locally and a typed path on a server.

**Wording**
25. "No markdown files found." for any empty folder, and "Lightweight markdown editor & viewer" on the start page of an agent workbench.
26. "New Claude session (terminal)" runs the configured agent command, which may not be Claude. "New agent terminal (…)" does the same under another name.
27. "Kill", "Close terminal session" and "Hide from split" sit behind similar × buttons: on a tab it kills, on a pane it hides, on the panel it closes.
28. "Quick open" and "Search in files" say "No files match" / "No results" when the real reason is that no folder is open.
29. "JSON formatted ✓" is also shown after Minify.
30. Status words differ: blocked / "needs input" / red dot, and done / "Agent finished" / green dot. "x1" (exit code) looks like a counter or a close button.

**Drag and drop**
31. README promises reordering tabs by drag; only moving to the end works. Terminal sessions cannot be reordered either.
32. Dropping a folder from Finder onto a tree folder highlights that folder, then replaces the workspace instead of copying (App.svelte:110-142). Failed imports show nothing.
33. Dragging within the local tree moves, dragging to a server copies; the ghost looks the same.

**Other**
34. The theme button silently ends auto mode; only Settings turns it back on.
35. Excluded folders (dist, build, target…) and files over 1.5 MB are left out of the tree or search with no hint.
36. Clicking a system notification is not wired to open the terminal it is about.
37. Terminal split layout, open tabs and tree expansion are not kept between launches.
38. An agent in a visible terminal that finishes while Playdown is in the background becomes "idle", so there is no "Agent finished" notification and no green dot (terminal.svelte.ts:552-560).
