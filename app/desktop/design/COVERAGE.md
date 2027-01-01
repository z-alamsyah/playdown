# Playdown desktop v2: coverage

Every inventory ID (813) appears once. Counts: drawn 437, behaviour 114, changed 251, removed 11.

- **drawn**: visible on the named artboard, at the named spot.
- **behaviour**: nothing to draw; the rule is stated.
- **changed**: drawn, but different from the inventory; what and why is stated.
- **removed**: the spec removes it; the chapter is cited.

## Needs the user's decision

### Window and sessions
1. **Concept A** (folders as sidebar groups, plain-text tabs, `+` starts a chat at once). Rejected: folder switcher, three columns, sessions as tabs. See `design/DECISIONS.md`.
2. **No status bar, no title text, no rail.** Line and column went to the jump bar, word counts to its tooltip, voice to a floating pill, meters to the foot icon and the Meters page, theme to Settings and the View menu.
3. **Window colour** tints only the active-tab line. Default is plain (blue), not orange.
4. **A folder is added, never replaced.** Opening or dropping a folder adds a group; one window can hold several folders. Several servers can be connected at once.
5. **Layout is restored at start** (windows, tabs, splits), instead of always the start page.
6. **Closing a tab never ends a session.** End Session asks while the session works. Closing a window keeps its sessions running.
7. **History is a tab page** with full-text search over all folders (needs the engine to read transcripts).
8. **Servers are a dialog and sidebar groups**, not a panel. The "show this folder" checkbox and the note are gone.
9. **Session details** is a popover (rename, end, copy session ID stay in the session menu).
10. **Other computers (later)**: drawn as a Settings section "Computers" and as sidebar groups by computer.

### Files and editor
11. **Notes**: numbered marks, inline note field, editing, a chosen target session, notes kept as "sent" with Undo.
12. **Search** in the sidebar with lasting results, case, whole word, regex and replace. One palette for files, sessions, commands, symbols and lines.
13. **Unsaved work**: closing an unsaved tab asks; a file changed on disk shows the conflict dialog at the next save, also for local files.
14. **View mode per file** (not per pane). A task-list tick writes to the file.
15. **Diff**: change count, next and previous, one-column view, syntax colours; it follows the file. No stage, commit or revert.
16. **Tree**: inline fields for new and rename, `node_modules` and the like shown greyed, git letters on rows, a background menu.
17. **JSON tools also for `.jsonc` and `.json5`**; the unreachable JSON preview stays out.
18. **Word and character counts** only in the line:column tooltip.
19. **Terminal**: ended and failed states get Run again and Try Again; a terminal menu with Copy, Paste, Find, Clear.

### Wording
20. UI copy is English everywhere, including the strings the spec gives in Indonesian (quit dialog, engine restart, server sessions).
21. "Needs you" is the one name for a session that waits for an answer.

### Chat
22. **The chat is the tablet layout of mobile 1.2.1**, so some desktop-inventory items follow the tablet: rows start closed (only Update todos and the workflow card start open); Thinking and Compacted lines do not unfold; a request card is the last row of the chat, not a strip above the message box; the mode is an icon; the message box grows to 6 lines.
23. **No "Show more"**: output, diff and step boxes scroll inside, a cut turn says "Show N earlier steps". Spec chapter 6 asks for "Show more" on cut content; say if the scrolling box is enough.
24. **Short messages** (attachment limits, path problems, fork and switch refusals) appear on the status line, not as toasts.
25. **"Add to message"** still shows the tablet tiles (Photos, Camera, Project file, Device file). Proposed for the desktop: Project file, File from this Mac, Screenshot; no Camera.
26. **"Tap" wording** stays as on the tablet; proposed "Click".
27. **A chat "in use on another device"** is drawn view-only; the spec has this state for terminals only (D-06). Say if a chat can be held by another device.
28. **Skills, agents and commands** are a palette mode (type `/`), not a modal. `@` in the message box opens the Project file sheet.
29. **Context left** is only a tooltip on the status line; the red figure from 80% is left out because it would change the resting look.
30. **Fork** is a hover button beside copy and a right-click item; a path's menu has Reveal in Finder instead of Open in Browser; no "UI" badge on a chat tab.
31. **Font**: system font, or ship Roboto and Roboto Mono so text widths match the tablet exactly.
32. **Light theme** keeps code, diff and step boxes near-black as in the app; the diff header there has 2.7:1 contrast. The mobile `faint` grey (4.1:1) also stays inside the chat.

### Settings, remote, meters, agent setup
33. **Settings is its own window** with seven sections; a dot on the gear while an update waits; the app checks for updates once a day (or only on click).
34. **Meters in the sidebar**: the foot icon becomes two small rings (CPU, memory); numbers in the tooltip.
35. **Remote**: what a paired device does is said once in a toast; a devices mark in the sidebar foot while one is connected; Done closes the pair dialog while pairing stays open until the timer ends.
36. **Voice**: Remove for whisper.cpp and for the model; no Refresh button.
37. **Notifications**: three switches; "command finished" follows "A session finishes".
38. **Engine**: Clear usage history asks first; Start at login only with Keep running after quit; running and stopped use the session marks.
39. **Agent setup**: blocked change and unsaved-file guard are toasts, not dialogs; a rule's title can be edited; the legend is replaced by cell tooltips. **Missing: a restore screen for the 50 backups (P-148).**
40. **Meters**: Top processes always open; Quit on hover, Force quit in the confirm; account badges are four marks instead of nine words.
41. **Auto theme** follows the clock as today; say if it should follow macOS appearance.
42. **"Command line tool: Remove"** has no confirm; say if it should.

### Menus
43. Every command has a menu home. Added: Edit > Lines and Selection submenus; View > Make Pane Larger, Make Pane Smaller, Unsplit, Diff Against HEAD; File > Reveal in Files, Reveal in Finder, Copy Path; Go > Tab 1 to 9, Next Pane in Dock.
44. Close Window moved to File without a key, so ⌘W only closes a tab.
45. A session tab's menu is the tab group plus the session group. Server and worktree group menus start like a folder menu.

### Changed and new shortcuts
All other keys keep their old defaults. Tooltips and menus always show the current key.

| Key | Before | Now |
|---|---|---|
| ⌘N | not set | New chat |
| ⇧⌘H | not set | Resume a session (History) |
| ⌥⌘I | none | Session details |
| not set | none | Split down (new command) |
| ⇧⌘F | a picker | Search view in the sidebar |
| ⌘P | files only | one palette: files, sessions, commands; `>` commands, `@` symbols, `:` line |
| ⇧⌘P | its own picker | the same palette, on commands |
| ⇧⌘O | outline in the sidebar | outline list from the jump bar |
| Return in the files tree | rename | open |
| F2 in the files tree | none | rename |
| arrows, typing in the files tree | none | move, fold, unfold; jump to a name |
| ⌘X | ends a terminal without asking | ends a session only while a terminal has focus; asks first while it works |
| ⌘W on the last tab | also closes the window | closes the tab; the window stays |
| ⌘1 to ⌘9, ⌘F, ⇧⌘N, tree keys | fixed | can be rebound |
| a taken key | taken without a word | names its owner and asks before replacing |
| Return on a session row | double-click only | rename |
| arrows, Return, Esc in a menu | none | move, choose, close |
| Esc | none | closes a chat sheet, cancels a drag, closes Settings (also ⌘W) |

Proposed, drawn but open:
- ⌘F also finds in terminal output.
- F2 renames a session row too, so Return never means rename in one list and open in the other.
- On a permission card key 2 answers the second Yes.

## All IDs

| ID | Feature | Where (artboard, spot) | Status |
|---|---|---|---|
| S-001 | Main window with default and minimum size | Main: window 1440 x 900 shown; default 1100 x 720, minimum 600 x 400, size and place remembered per window | drawn |
| S-002 | In-app title bar with active tab name | Main: no title bar text: the top row (44 px) drags the window; the active tab is the title | changed |
| S-003 | Title bar colour per window | Settings: General: Window colour swatches (Plain, Orange, Sky, Red, Green); it tints only the active-tab line; default is plain, not orange | changed |
| S-004 | New window | Files-Palette: piece "Commands": New Window ⇧⌘N; also File menu (Ref-Menus) | drawn |
| S-005 | Native menu Playdown on macOS | Ref-Menus: menu Playdown: About, Services, Hide Playdown, Hide Others, Show All, Quit Playdown ⌘Q; Check for Updates… and Settings… ⌘, added | drawn |
| S-006 | Native menu File | Ref-Menus: menu File: New Window ⇧⌘N and Close Window kept; session, folder, file and tab commands added, because every command needs a menu home | changed |
| S-007 | Native menu Edit on macOS | Ref-Menus: menu Edit: Undo, Redo, Cut, Copy, Paste, Select All kept; Find, Find in Files, Lines, Selection, JSON and voice added (the old menu had no Find) | changed |
| S-008 | Native menu Window on macOS | Ref-Menus: menu Window: Minimize ⌘M, Zoom, Bring All to Front, windows by folder name; Close Window moved to File without a key, so ⌘W is Close Tab only | changed |
| S-009 | Closing a window | System-Dialogs: piece "Close a window": "Its 6 sessions keep running." | drawn |
| S-010 | Quitting the app | System-Dialogs: pieces "Quit with unsaved files" then "Quit while sessions work" | drawn |
| S-011 | Launch state always the start page | Windows, tabs and splits reopen as they were (spec 7); first start shows Sessions "Nothing open yet" | changed |
| S-012 | Open a folder from the shell command | `playdown <dir>` adds the folder to the focused window only | behaviour |
| S-013 | CLI flags version, help, update | --version, --help, update print to the terminal; `playdown <file>` opens the file | behaviour |
| S-014 | Window opened by a paired device | Settings-Remote: Same toast as P-088 when a device opens a folder or window. | changed |
| S-015 | App zoom 50 to 300 percent | System-Dialogs: piece "Zoom": the value flashes as a HUD; Settings, General: Zoom row | changed |
| S-016 | Theme dark, dim, light or auto by clock | Settings: General: Theme (Auto, Dark, Dimmed, Light); Main-Light shows light | drawn |
| S-017 | Overall layout of the main window | Main: sidebar, top row with tabs, pane; Settings, General: Sidebar Left / Right | drawn |
| S-018 | Start page | Sessions: piece "Nothing open yet": one icon and Open Folder (no tagline) | changed |
| S-019 | Start page shortcut hints | No shortcut hints on the start: keys are in tooltips, menus and the palette (rule: none visible at rest) | changed |
| S-020 | Start page recent folders | Sessions: piece "Open folder, held": Recent list with Clear Recent; recent sessions are in the palette (Files-Palette "Palette, just opened") and History | changed |
| S-021 | Terminal fills main area when no tabs | Any tab may fill the main area; the start is the empty chat (Main-New) | behaviour |
| S-022 | Empty editor group | Files-Views: piece "Empty pane": only the + | changed |
| S-023 | Editor split panes with draggable dividers | Layout-Split: two panes, one 1 px divider; Layout-Drag "Divider: resize, double-click evens" | drawn |
| S-024 | Drag ghost label | Layout-Drag: ghost names the item; "Drop to split right" names the destination; Files-Tree ghost "+ Copy 2 items" tells copy from move | changed |
| S-025 | Toast | System-Dialogs: pieces "Toast with undo", "Toast, error", "Toast, done": close and action buttons; errors stay | changed |
| S-026 | Icon rail | Main: no rail: three view icons in the sidebar's top row | changed |
| S-027 | Rail item Files | Files-Editor: top row: Files icon on | drawn |
| S-028 | Rail item Servers | Sessions: a server is a group in the sidebar (piece "Worktrees, a server, a folded folder"); connecting is a dialog (Sessions-Sources) | changed |
| S-029 | Rail item Meters | Main: sidebar foot: Meters icon; opens the Meters tab | changed |
| S-030 | Rail item Outline | Files-Views: piece "Outline": opens from the jump bar (⇧⌘O) | changed |
| S-031 | Rail item Agent setup opens a tab | Agent-Setup: a tab page, opened from the Go menu and the palette (no rail item) | changed |
| S-032 | Rail toggle rules | One sidebar view at a time; choosing the shown view again does nothing; ⌘B hides the sidebar | changed |
| S-033 | Stacked sidebar sections | Main: one view at a time (Sessions, Files, Search) instead of stacked sections | changed |
| S-034 | Fold a sidebar section | Sessions: piece "Worktrees, a server, a folded folder": tide-api folded, its mark stays; remembered | drawn |
| S-035 | Files header shows the folder name | Files-Editor: folder name is the group label (tooltip full path); no "Files" header | changed |
| S-036 | Collapse sidebar to the rail | Layout-Dock: sidebar hidden: lights and Show sidebar in the pane's strip; marks move into the tabs | drawn |
| S-037 | Resize sidebar by dragging its edge | Drag the sidebar edge: 180 to 420 px, default 248 | behaviour |
| S-038 | Outline heading list in the sidebar | Files-Views: piece "Outline": popover list | changed |
| S-039 | Open folder | Sessions: piece "Open folder, held" and the foot icon: a folder is added as a group, never replaces one | changed |
| S-040 | Files header action buttons | Files-Tree: piece "Pointer on a folder": New file, New folder, Refresh, More on hover; all also in the menu | changed |
| S-041 | New file from the header | Files-Tree: piece "New file, rename": inline field in the tree | changed |
| S-042 | New folder from the header | Files-Tree: piece "Pointer on a folder": New folder icon; same inline field | changed |
| S-043 | Refresh the tree | Files-Tree: pieces "Pointer on a folder" (Refresh) and "Reading the folder" (spinner) | changed |
| S-044 | Close folder | System-Dialogs: piece "Close a folder"; command in Sessions "Folder menu" | drawn |
| S-045 | Local and server roots stacked | Files-Tree: piece "This Mac and a server": groups with a server glyph | changed |
| S-046 | Open a folder on the server | Sessions-Sources: piece "Folder on a server" | drawn |
| S-047 | Tree loading state | Files-Tree: piece "Reading the folder" | drawn |
| S-048 | Empty state no local folder | Files-Tree: piece "No folder yet": icon and Open Folder | changed |
| S-049 | Empty state no server folder | Files-Tree: piece "This Mac and a server": "buildbox" group with the open-folder icon | changed |
| S-050 | Error state cannot list folder | Files-Tree: piece "Folder cannot be read": reason and Try again | changed |
| S-051 | Empty folder message | Files-Tree: piece "Empty folder": "Empty" | changed |
| S-052 | Very large folder notice | Files-Tree: piece "Very large folder": "First 60,000 files shown" | changed |
| S-053 | What the tree lists and leaves out | Files-Tree: piece "Pointer on a folder": node_modules shown greyed and folded; dotfiles listed | changed |
| S-054 | Auto refresh on disk changes | Refresh 150 ms after a burst; clean open files reload (toast "reloaded", System-Dialogs) | behaviour |
| S-055 | Reveal a file in the explorer | Reveal unfolds, selects and scrolls; also "Reveal in Files" in the tab menu (Ref-Menus) | behaviour |
| S-056 | Folder row | Files-Editor: folder rows with chevron; open subfolders are remembered | drawn |
| S-057 | File row | Files-Editor: file rows with git letters M and A at the right | changed |
| S-058 | Double-click HTML opens the system browser | Ref-Menus: File row menu: Open in Browser (double-click still works) | changed |
| S-059 | Multi-select add with modifier click | Files-Tree: piece "Several selected, one marked to compare" | drawn |
| S-060 | Multi-select range with Shift-click | Shift-click selects the visible range from the anchor | behaviour |
| S-061 | Clear multi-select with Esc | Ref-Shortcuts: Files tree: Esc clears the selection | drawn |
| S-062 | Rename by Enter key | Files-Tree: Enter opens, F2 renames (piece "New file, rename" shows the field) | changed |
| S-063 | Delete by key | Ref-Shortcuts: Files tree: ⌘⌫ or Delete | drawn |
| S-064 | Copy path by key | Ref-Shortcuts: Files tree: ⌘C copies paths | drawn |
| S-065 | No arrow keys or type-ahead in tree | Ref-Shortcuts: Files tree: arrow keys move, typing jumps (new) | changed |
| S-066 | Row menu Open in Browser | Ref-Menus: File row menu: Open in Browser | drawn |
| S-067 | Row menu Reveal in Finder | Ref-Menus: File row menu: Reveal in Finder | drawn |
| S-068 | Row menu Copy Path | Ref-Menus: File row menu: Copy Path | drawn |
| S-069 | Row menu Copy Relative Path | Ref-Menus: File row menu: Copy Relative Path | drawn |
| S-070 | Row menu Rename | Ref-Menus: File row menu: Rename | drawn |
| S-071 | Row menu New File | Ref-Menus: File row menu: New File | drawn |
| S-072 | Row menu New Folder | Ref-Menus: File row menu: New Folder | drawn |
| S-073 | Row menu Compare with Selected | Ref-Menus: File row menu: Compare with "totals.ts" names the marked file | changed |
| S-074 | Row menu Select for Compare | Files-Tree: piece "Several selected, one marked to compare": compare mark on totals.ts; command in the file row menu (Ref-Menus) | changed |
| S-075 | Row menu Diff vs HEAD | Ref-Menus: File row menu: Diff Against HEAD, greyed for an unchanged file | changed |
| S-076 | Row menu Delete | Ref-Menus: File row menu: Delete, red, last | drawn |
| S-077 | Row menu order | Ref-Menus: File row menu: groups open, copy, edit, compare, delete | drawn |
| S-078 | Selection menu for several rows | Files-Tree: piece "Several selected…": Copy 2 Paths, Delete 2 Items | drawn |
| S-079 | No menu on tree background | Ref-Menus: Tree background menu added | changed |
| S-080 | Context menu widget | Ref-Menus: every menu shows keys, checks, greyed and red items; Esc, arrow keys and Return work in a menu (Ref-Shortcuts, General) | changed |
| S-081 | Start a drag after 5 px | Layout-Drag: piece "Esc cancels a drag" | changed |
| S-082 | Move files in the tree by drag | Layout-Drag: piece "Files: move into a folder": outlined target, "2 items → cart" | drawn |
| S-083 | Refused moves | A refused target does not light up; a name clash is a toast | behaviour |
| S-084 | Drag local rows onto a server folder | Files-Tree: piece "Copy to a server by drag": ghost says "+ Copy 2 items" | changed |
| S-085 | Drop OS files onto the tree | Dropped files are copied; a taken name gets " (1)"; a failure is a toast | behaviour |
| S-086 | Drop OS files outside the tree | Layout-Drag: piece "Files onto a chat: attach"; dropped anywhere else each file opens as a tab | changed |
| S-087 | Drop an OS folder opens it as workspace | Layout-Drag: piece "Folder from Finder: add it": the folder is added, nothing is replaced | changed |
| S-088 | Drop from OS onto a server folder | A drop on a server folder uploads, folders included | behaviour |
| S-089 | Upload progress block | System-Dialogs: piece "Upload": name, bar, cancel | drawn |
| S-090 | Editor tab | Files-Views: piece "Tab states" | drawn |
| S-091 | Editor tab context menu | Ref-Menus: Tab menu: Close, Close Others, Close All, Copy Path, Reveal in Files, Split Right, Split Down | changed |
| S-092 | Close a tab with unsaved edits | System-Dialogs: piece "Close an unsaved tab": asks (D-14) | changed |
| S-093 | Close Others and Close All keep unsaved | Close Others and Close All keep unsaved tabs open | behaviour |
| S-094 | Drag a tab to split | Layout-Drag: piece "Tab to an edge: split" | drawn |
| S-095 | Drag a tab to another group | Layout-Drag: piece "Tab to the dock"; a pane that empties closes | drawn |
| S-096 | Reorder tabs by drag does not work | Layout-Drag: piece "Tab between tabs: reorder": insertion line | changed |
| S-097 | Virtual tabs | Files-Views: Diff strip: italic tab names "discount.ts ↔ HEAD", "↔ on disk", "totals.ts ↔ rules.ts" | drawn |
| S-098 | Annotate switch in group header | Files-Preview: Notes icon in the top row, only for previewable files | changed |
| S-099 | Edit or preview button | Files-Preview: pencil / eye icon in the top row | drawn |
| S-100 | Split right button | Files-Views: piece "Tab states": split icon with tooltip | drawn |
| S-101 | Picker overlay behaviour | Files-Palette: one overlay near the top, 600 wide; type, ↑ ↓, Enter, Esc | drawn |
| S-102 | Quick open | Files-Palette: pieces "Palette, just opened" (recent sessions and files) and "Typing a name" | changed |
| S-103 | Global search in files | Files-Search: sidebar Search view: field with case, word, regex | changed |
| S-104 | Global search results | Files-Search: results by folder and file with counts; a click opens at the line | drawn |
| S-105 | Global search states | Files-Palette: piece "Search: working, none, too many": "First 500 of many. 2 large files skipped." | drawn |
| S-106 | Global search limits | Files-Search: options, replace and lasting results added | changed |
| S-107 | Command palette | Files-Palette: piece "Commands": same palette after ">" or ⇧⌘P, keys at the right | changed |
| S-108 | Palette lists the 41 standard actions | Files-Palette: piece "Commands"; the full list is the menu bar (Ref-Menus); commands that cannot run here are left out | drawn |
| S-109 | Palette New agent terminal | Files-Palette: piece "Commands": New Agent Terminal (claude) | drawn |
| S-110 | Palette Split terminal or add a pane | Ref-Menus: View: Split Right, Split Down | drawn |
| S-111 | Palette arrange terminal panes | Ref-Menus: View: Even Out Panes (replaces "arrange") | changed |
| S-112 | Palette Connect to server | Sessions: piece "Open folder, held": Connect to Server… | drawn |
| S-113 | Palette Disconnect from server | Files-Palette: piece "Commands for a server": Disconnect from buildbox | drawn |
| S-114 | Palette Show server folder in explorer | Files-Palette: piece "Commands for a server": Show buildbox in Files | drawn |
| S-115 | Palette Open a folder on server | Files-Palette: piece "Commands for a server": Open a Folder on buildbox… | drawn |
| S-116 | Palette New local terminal | Files-Palette: piece "Commands": New Local Terminal | drawn |
| S-117 | Palette New worktree and agent | Files-Palette: pieces "Commands" and "Worktrees and recent folders": New Worktree… | drawn |
| S-118 | Palette Switch to worktree | Files-Palette: piece "Worktrees and recent folders": Switch to Worktree fix/cart-test | drawn |
| S-119 | Palette Remove worktree | Files-Palette: piece "Worktrees and recent folders": Remove Worktree pr-214 | drawn |
| S-120 | Palette Close folder | Sessions: piece "Folder menu": Close Folder | drawn |
| S-121 | Palette Close server folder in explorer | Files-Palette: piece "Commands for a server": Close buildbox's Folder | drawn |
| S-122 | Palette Open recent folder | Files-Palette: piece "Worktrees and recent folders": Open Recent ~/code/pier-ui | drawn |
| S-123 | Commands missing from the palette | Every menu command is in the palette, including window, theme, dock side, rename, update check | changed |
| S-124 | Shortcut Open folder | Ref-Shortcuts: General: ⌘O Open folder | drawn |
| S-125 | Shortcut Quick open | Ref-Shortcuts: Palette and pickers: ⌘P is one palette for files, sessions and commands (> @ :), not a files-only picker | changed |
| S-126 | Shortcut Search in files | Ref-Shortcuts: Find: ⇧⌘F opens the Search view in the sidebar (same key, new place: results stay) | changed |
| S-127 | Shortcut Command palette | Ref-Shortcuts: Palette and pickers: ⇧⌘P opens the same palette on commands (same key) | changed |
| S-128 | Shortcut Save file | Ref-Shortcuts: Editor: ⌘S Save | drawn |
| S-129 | Shortcut Go to line | Ref-Shortcuts: Editor: ⌘G Go to line; also Go menu and the editor text menu | drawn |
| S-130 | Shortcut Toggle edit or preview | Ref-Shortcuts: Preview and notes: ⌘E Preview or source | drawn |
| S-131 | Shortcut Collapse or expand sidebar | Ref-Shortcuts: General: ⌘B Show or hide the sidebar | drawn |
| S-132 | Shortcut Show or hide Outline | Ref-Shortcuts: Editor: ⇧⌘O opens the outline list from the jump bar (same key; the sidebar has no Outline section) | changed |
| S-133 | Shortcut Close tab | Ref-Shortcuts: Tabs and panes: ⌘W Close tab; on the last tab the window stays, so it no longer clashes with Close Window | changed |
| S-134 | Shortcut Close other tabs | Ref-Shortcuts: Tabs and panes: ⌥⌘W Close other tabs | drawn |
| S-135 | Shortcut Close all tabs | Ref-Shortcuts: Tabs and panes: ⇧⌘W Close all tabs | drawn |
| S-136 | Shortcut Split right | Ref-Shortcuts: Tabs and panes: ⌘\ Split right; one command for any pane, a terminal included | drawn |
| S-137 | Shortcut Next tab | Ref-Shortcuts: Tabs and panes: ⌃⇥ Next tab | drawn |
| S-138 | Shortcut Previous tab | Ref-Shortcuts: Tabs and panes: ⌃⇧⇥ Previous tab | drawn |
| S-139 | Shortcut Focus next group | Ref-Shortcuts: Tabs and panes: ⌥⌘→ Next pane | drawn |
| S-140 | Shortcut Focus previous group | Ref-Shortcuts: Tabs and panes: ⌥⌘← Previous pane | drawn |
| S-141 | Shortcut Zoom in | Ref-Shortcuts: General: ⌘= Zoom in | drawn |
| S-142 | Shortcut Zoom out | Ref-Shortcuts: General: ⌘- Zoom out | drawn |
| S-143 | Shortcut Reset zoom | Ref-Shortcuts: General: ⌘0 Actual size | drawn |
| S-144 | Shortcut Format JSON | Ref-Shortcuts: Editor: ⌥⇧F Format JSON; greyed in the Edit menu for other files (Ref-Menus) | drawn |
| S-145 | Shortcut Minify JSON | Ref-Shortcuts: Editor: ⇧⌘M Minify JSON; greyed in the Edit menu for other files (Ref-Menus) | drawn |
| S-146 | Shortcut Toggle terminal | Ref-Shortcuts: Terminal and dock: ⌃` Show or hide the dock | drawn |
| S-147 | Shortcut New terminal session | Ref-Shortcuts: Sessions: ⌘T New terminal | drawn |
| S-148 | Shortcut Next terminal session | Ref-Shortcuts: Sessions: ⌥⌘↓ Next session, in the order of the sidebar, dock open or not | drawn |
| S-149 | Shortcut Previous terminal session | Ref-Shortcuts: Sessions: ⌥⌘↑ Previous session | drawn |
| S-150 | Shortcut Close terminal session | Ref-Shortcuts: Terminal and dock: ⌘X End session only while a terminal has focus; asks first while it works (it used to end without asking) | changed |
| S-151 | Shortcut Focus terminal or editor | Ref-Shortcuts: Tabs and panes: ⌘J Focus the dock or the pane | drawn |
| S-152 | Shortcut Switch terminal pane | Ref-Shortcuts: Terminal and dock: ⌥⌘J Next pane in the dock | drawn |
| S-153 | Shortcut Unsplit terminal | Ref-Shortcuts: Terminal and dock: ⇧⌘\ Unsplit; also in the View menu (Ref-Menus), no longer by key only | drawn |
| S-154 | Shortcut Toggle annotate mode | Ref-Shortcuts: Preview and notes: ⇧⌘A Notes | drawn |
| S-155 | Action Browse skills, agents and commands | Ref-Shortcuts: Sessions, row Not set: Skills and commands; Go menu: Skills and Commands… | drawn |
| S-156 | Action Pull requests | Ref-Shortcuts: Sessions, row Not set: Pull requests; File menu and both + menus: Pull Requests… | drawn |
| S-157 | Action Agent setup | Ref-Shortcuts: General, row Not set: Agent setup; Go menu: Agent Setup | drawn |
| S-158 | Action Show or hide Meters | Ref-Shortcuts: General, row Not set: Meters; Go menu: Meters | drawn |
| S-159 | Action Voice input | Ref-Shortcuts: Voice, row Not set: Start voice input; Edit menu: Start Voice Input | drawn |
| S-160 | Action Keep awake on or off | Ref-Shortcuts: General, row Not set: Keep awake on or off; Session menu: Keep Awake | drawn |
| S-161 | Action New Claude session as chat | Ref-Shortcuts: Sessions: ⌘N New chat (was not set) | changed |
| S-162 | Action Resume Claude session | Ref-Shortcuts: Sessions: ⇧⌘H Resume a session, opens History (was not set) | changed |
| S-163 | Action Show Claude session as chat or terminal | Ref-Shortcuts: Sessions, row Not set: Show as terminal or chat; Session menu: Show as Terminal | drawn |
| S-164 | Shortcut Open settings | Ref-Shortcuts: General: ⌘, Settings | drawn |
| S-165 | Fixed keys select tab 1 to 9 | Ref-Shortcuts: Tabs and panes: ⌘1 to ⌘9, now can be rebound; Go menu: Tab 1 to 9 | changed |
| S-166 | Fixed key Find | Ref-Shortcuts: Find: ⌘F, now can be rebound; also finds in terminal output (proposal) | changed |
| S-167 | Fixed key Ctrl+C in a Claude chat | Ref-Shortcuts: Chat and message box: ⌃C Stop the turn, clear the box, arm exit, exit | drawn |
| S-168 | Fixed keys in the files tree | Ref-Shortcuts: Files tree: Return opens, F2 renames, arrow keys move, typing jumps; ⌘C, ⌘⌫ or Delete, Esc kept; all can be rebound | changed |
| S-169 | Fixed key New window | Ref-Shortcuts: General: ⇧⌘N New window, now can be rebound | changed |
| S-170 | Fixed keys for voice input | Ref-Shortcuts: Voice: hold right ⌥, tap right ⌥, Esc | drawn |
| S-171 | Prompt dialog keys | Ref-Shortcuts: Palette and pickers: Return and Esc in a name prompt, ⌘Return in a text prompt | drawn |
| S-172 | Second action key in pickers | Ref-Shortcuts: Palette and pickers: ⌘Return rows; the same actions are now menu items too (Ref-Menus: History row, Pull request row) | changed |
| S-173 | Rebinding shortcuts in Settings | Ref-Shortcuts: Changed or new: a taken key names its owner and asks before it is replaced (Settings, Shortcuts); fixed keys can be rebound; reset and clear per key are on Settings | changed |
| S-174 | New worktree and agent prompt | Sessions-Sources: piece "New worktree": branch field, "Start an agent in it" | drawn |
| S-175 | Worktree creation errors | Sessions-Sources: piece "Worktree could not be made": the error sits at the field | changed |
| S-176 | Remove worktree | System-Dialogs: piece "Remove a worktree" | drawn |
| S-177 | Pull requests picker | Sessions-Sources: piece "Pull requests"; also in the + menu and File menu | changed |
| S-178 | Pull request row | Sessions-Sources: PR row: number, title, author, branch; checks as a status mark | changed |
| S-179 | Check out a pull request | Sessions-Sources: piece "Pull requests": "Checking out 214 into a worktree" | drawn |
| S-180 | Open a pull request on GitHub | Sessions-Sources: PR row: Open on GitHub icon on hover (⌘↵ kept) | changed |
| S-181 | Pull request states | Sessions-Sources: pieces "Pull requests, GitHub not ready" and "Pull requests, none" | drawn |
| S-182 | Browse skills, agents and commands | Chat-Desktop: "Skills in the palette": reached from the palette by typing "/"; ⌘↵ puts /name in the message box. | changed |
| S-183 | Servers panel | Sessions-Sources: piece "Connect to a server": a dialog instead of a panel | changed |
| S-184 | Current connection block | Sessions: piece "Worktrees, a server, a folded folder": the group "buildbox · harbor-shop"; New Terminal, Reconnect, Disconnect in its menu (Ref-Menus) | changed |
| S-185 | Host field | Sessions-Sources: piece "Connect to a server": Host | drawn |
| S-186 | Folder field | Sessions-Sources: piece "Connect to a server": Folder | drawn |
| S-187 | Show this folder in the explorer checkbox | The server folder always shows as a group; the checkbox is gone | changed |
| S-188 | Connect and Cancel buttons | Sessions-Sources: pieces "Connect to a server" (Cancel, Connect) and "Connecting" (Cancel; Esc cancels) | drawn |
| S-189 | Connect steps | Sessions-Sources: piece "Connecting": one step line | drawn |
| S-190 | Login approval | Sessions-Sources: piece "Server wants a login": address and Open Login Page | drawn |
| S-191 | Connect failure | Sessions-Sources: piece "Could not connect": reason and Try Again | drawn |
| S-192 | Recent servers list | Sessions-Sources: piece "Connect to a server": the list under the fields; a click fills, Enter connects | changed |
| S-193 | Tailscale machines list | Sessions-Sources: piece "Connect to a server": buildbox, lab-linux, studio-mini greyed | drawn |
| S-194 | Tailscale list states | Sessions-Sources: piece "Connect to a server": refresh icon at the left of the buttons | changed |
| S-195 | Servers panel note | No note: machines that cannot be used are greyed | changed |
| S-196 | What happens after connecting | Running server sessions appear under the server's group | behaviour |
| S-197 | Connect to the same host again | Connecting again only changes the start folder | behaviour |
| S-198 | Switch servers | Several servers may be connected, each as its own group | changed |
| S-199 | Disconnect from a server | System-Dialogs: piece "Disconnect a server": also names running terminals | changed |
| S-200 | Dropped server connection | Sessions: piece "Worktrees, a server, a folded folder": dashed marks on the server's sessions while reconnecting | changed |
| S-201 | Save conflict on a server file | System-Dialogs: piece "Save conflict" | drawn |
| S-202 | Not possible with server files | Commands that cannot work on a server file are greyed in its menus | behaviour |
| S-203 | Prompt dialog | System-Dialogs: piece "Name prompt"; app shortcuts are off behind a dialog | changed |
| S-204 | Rename terminal dialog | Sessions: piece "Renaming": inline field; empty name returns to the automatic title | changed |
| S-205 | Delete confirmation | System-Dialogs: piece "Delete" | drawn |
| S-206 | Close folder confirmation | System-Dialogs: piece "Close a folder" | drawn |
| S-207 | Disconnect confirmation | System-Dialogs: piece "Disconnect a server" | drawn |
| S-208 | Remove worktree confirmation | System-Dialogs: piece "Remove a worktree" | drawn |
| S-209 | Restart after an update confirmation | Settings: Dialog "Restart to update": counts every window and the working sessions. | drawn |
| S-210 | Update states | Settings: Piece "Update states": checking, up to date, available, updating, ready, failed. The state survives closing Settings (piece "Update waiting": dot on the gear). | drawn |
| S-211 | Actions that never confirm | System-Dialogs: now asked: "End a working session", "Close an unsaved tab", "Close a window", quit | changed |
| S-212 | Explorer toasts | System-Dialogs: piece "Toast with undo": "Moved totals.ts to the Trash", Undo | changed |
| S-213 | Upload toasts | System-Dialogs: piece "Upload"; a cancelled upload says so in the same toast | drawn |
| S-214 | Save failure toast | System-Dialogs: piece "Toast, error": "Couldn't save discount.ts", Retry | drawn |
| S-215 | JSON toasts | System-Dialogs: pieces "Toast, done" ("JSON formatted") and "More toasts" ("JSON minified") | changed |
| S-216 | Worktree and pull request toasts | Sessions-Sources: errors at the field ("Worktree could not be made"); progress in the PR list foot | changed |
| S-217 | Server folder toast | System-Dialogs: piece "More toasts": "buildbox: ~/tide-api opened" | drawn |
| S-218 | Terminal split toast | No toast: commands that need a split are greyed when there is none | changed |
| S-219 | Chat and terminal switch toasts | Sessions-Sources: pieces "Chat becomes a terminal" and "Cannot switch yet" | drawn |
| S-220 | Keep awake failure toast | System-Dialogs: piece "More toasts": "Could not keep the Mac awake" | drawn |
| S-221 | Notification Agent needs input | System-Dialogs: piece "Notification, needs you" | drawn |
| S-222 | Notification Agent finished | System-Dialogs: piece "Notification, finished" | drawn |
| S-223 | Notification Command failed or finished | System-Dialogs: pieces "Notification, command failed" and "Notification, command finished" | drawn |
| S-224 | Notification rules | A click on a notification opens that session | changed |
| S-225 | Status bar file path | Files-Editor: jump bar: path segments (no status bar) | changed |
| S-226 | Status bar word, character, line counts | Files-Views: piece "Outline": tooltip on line:column "24 lines · 96 words · 702 characters" | changed |
| S-227 | Status bar voice pill | Files-Palette: piece "Voice: listening": floating pill | changed |
| S-228 | Status bar zoom value | System-Dialogs: piece "Zoom": HUD; zoom commands in the View menu | changed |
| S-229 | Status bar meters chip | Meters: Same as P-101. | changed |
| S-230 | Status bar agent chip | Sessions: marks at the right of each row; a folded folder shows its most urgent mark; Go > Next Session That Needs You (Ref-Menus) | changed |
| S-231 | Status bar server chip | Sessions: server glyph on the group; dashed marks while reconnecting | changed |
| S-232 | Status bar terminal button | Main: dock toggle at the far right of the top row | changed |
| S-233 | Status bar keep awake cup | Settings: Cup in the sidebar foot without a label; accent colour while it holds the Mac awake; the tooltip says until when (pieces "Cup while awake", "Cup at rest"). | changed |
| S-234 | Keep awake menu | Settings: Piece "Keep awake menu": While agents work, 1 hour, 2 hours, 4 hours, Until turned off, Keep screen on, Off; a check on the current choice; same for all windows. | drawn |
| S-235 | Keep awake palette action | Settings: Palette action "Keep awake" toggles Off and "Until turned off" (palette board). | behaviour |
| S-236 | Status bar theme button | Settings: General: Theme; View > Theme (Ref-Menus); no button in the window | changed |
| S-237 | Status bar settings button | Settings: Gear at the right of the sidebar foot (pieces "Cup at rest", "Keep awake menu"); it opens the Settings window. The key ⌘, lives in the menu and tooltip. | drawn |
| S-238 | Missing from the status bar | Files-Editor: line and column at the right of the jump bar; branch in session Details (Sessions) | changed |
| S-239 | Show or hide the terminal panel | Layout-Split: dock shown at the bottom; toggle at the top right; ⌃` | drawn |
| S-240 | Terminal dock bottom | Layout-Split: bottom dock with a plain tab strip (no side list) | changed |
| S-241 | Terminal dock right | Layout-Dock: dock at the right | drawn |
| S-242 | Resize the terminal panel | Drag the dock edge; size remembered per side | behaviour |
| S-243 | New session plus menu | Sessions: piece "Folder menu, also on + held": New Chat, New Terminal, New Agent Terminal, Resume…, New Worktree…, Pull Requests… | changed |
| S-244 | New terminal | Layout-Split: dock strip: + (New terminal) | drawn |
| S-245 | Session tab | Sessions: piece "At rest": kind glyph, name, mark; no chips; exit code in the tooltip | changed |
| S-246 | Session tab tooltip | Sessions: piece "Pointer on a row and a folder": tooltip "Working · 6 min" | changed |
| S-247 | Session name rule | Your name, else the program's title, else the shell | behaviour |
| S-248 | Session status idle | Foundations: Status marks: idle has no mark | changed |
| S-249 | Session status working | Foundations: Status marks: Working, blue open ring, turning | drawn |
| S-250 | Session status blocked | Foundations: Status marks: Needs you, amber disc (one word for it everywhere) | changed |
| S-251 | Session status done | Foundations: Status marks: Finished, green check | changed |
| S-252 | Exit code badge | Sessions: piece "Worktrees, a server, a folded folder": red triangle, tooltip "Failed · exit 1" | changed |
| S-253 | Terminal tab context menu | Sessions: piece "Session menu" | drawn |
| S-254 | Chat tab context menu | Sessions: piece "Session menu": Show as Terminal, Copy Session ID | drawn |
| S-255 | Server terminals have no context menu | Sessions: server sessions get the same "Session menu" | changed |
| S-256 | Kill a session | System-Dialogs: piece "End a working session"; × on a hovered row (Foundations, Rows) | changed |
| S-257 | Terminal empty state | Files-Views: piece "Empty pane": the + (New terminal in the dock) | changed |
| S-258 | Switch between chat UI and terminal | Sessions-Sources: piece "Chat becomes a terminal" | drawn |
| S-259 | Next and previous session | Ref-Shortcuts: Sessions: ⌥⌘↓ ⌥⌘↑ next, previous session | drawn |
| S-260 | Move focus between editor and terminal | Ref-Shortcuts: Tabs and panes: ⌘J | drawn |
| S-261 | Sessions cannot be reordered | Layout-Drag: piece "Session: reorder, or to a pane" | changed |
| S-262 | Split the terminal or add a pane | Layout-Dock: dock split in two panes; split icon on the strip | drawn |
| S-263 | Pane header | Layout-Dock: a pane's own tab strip is its header | changed |
| S-264 | Focused pane frame | Layout-Split: focused pane: 2 px accent line under its active tab (no frame) | changed |
| S-265 | Drop on a pane edge | Layout-Drag: piece "Tab to an edge: split" | drawn |
| S-266 | Drop on the panel rim | Layout-Drag: piece "Tab to the dock" | drawn |
| S-267 | Drop in a pane middle | A drop in the middle of a pane moves the tab there | behaviour |
| S-268 | Resize terminal panes | Layout-Drag: piece "Divider: resize, double-click evens" | drawn |
| S-269 | Arrange terminal panes | Ref-Menus: View: Even Out Panes | changed |
| S-270 | Unsplit the terminal | Closing or moving a pane's last tab removes the pane | behaviour |
| S-271 | Move between panes by keyboard | Ref-Shortcuts: Tabs and panes: ⌥⌘→ ⌥⌘← | drawn |
| S-272 | Click another tab while split | A click on a tab shows it in its own pane | behaviour |
| S-273 | Terminal view | Layout-Split: terminal in the dock | drawn |
| S-274 | Terminal process ended | Sessions-Sources: piece "Terminal ended": "Exited with code 1", Run again | changed |
| S-275 | Terminal start failure | Sessions-Sources: piece "Terminal did not start": reason and Try Again | changed |
| S-276 | Terminal in use on another device cover | Layout-Dock: cover "In use on Pixel phone", Take Back Here | drawn |
| S-277 | Actions from a paired device | Settings-Remote: Same toast as P-088; while a device is connected the devices mark shows in the sidebar foot (piece "A device is connected"). | changed |
| S-278 | Paste into the terminal from other tools | Pasted text never sends Enter | behaviour |
| S-279 | Missing terminal features | Ref-Menus: Terminal view menu: Copy, Paste, Find…, Clear; links open on ⌘-click | changed |
| C-001 | New chat | Main-New: + after the tabs starts an empty chat at once (⌘N) | changed |
| C-002 | New Claude session in a terminal | Sessions: piece "Folder menu": New Agent Terminal | drawn |
| C-003 | Which folder a chat runs in | Main-New: the folder is in the mobile status line above the message box; a click there changes it until the first message | changed |
| C-004 | Resume picker | Sessions-History: a tab page, all folders | changed |
| C-005 | Resume picker row | Sessions-History: row: title, matching line, age; open sessions carry their mark | changed |
| C-006 | Resume picker search | Sessions-History: search field: full text | changed |
| C-007 | Resume picker states | Sessions-History: row "The transcript is no longer on this Mac"; empty and loading as in the search view (Files-Palette) | changed |
| C-008 | Resume picker keys | Sessions-History: row hover: Fork, Open in a terminal (tooltip ⌘↩) | changed |
| C-009 | Resuming an open session focuses it | Resuming an open session focuses its tab | behaviour |
| C-010 | Reading a past conversation | Chat-Rows: "Opening" shows "Loading…". No 6 MB cut and no "Earlier messages are not shown.": older turns load when you scroll to the top ("Older turns loading"). | changed |
| C-011 | Empty chat | Chat-Rows: "Empty chat": the tablet line "Say something to Claude to begin."; the folder is in the status line, there and in every chat. | changed |
| C-012 | Ended session placeholder | Chat-Rows: "Ended session": "This session has ended." | drawn |
| C-013 | Fork session from a message | Chat-Desktop: "Pointer on your message": the fork button appears left of copy; "Your message menu": "Fork Session from Here". Pictures are not carried over. | drawn |
| C-014 | Fork refusal toasts | Chat-Composer: "Short status messages": the two fork texts appear for a moment on the status line (tablet), not as toasts. | changed |
| C-015 | Exit Claude Code | Chat-Desktop: /exit, /quit or Ctrl+C twice turns the tab into a terminal; a toast says how to resume. | behaviour |
| C-016 | Close or kill a chat | System-Dialogs: piece "End a working session" | changed |
| C-017 | Chats are not reopened after a restart | Sessions live in the engine and are listed again after a restart (spec 7) | changed |
| C-018 | Chat tab badge | Chat-Desktop: No "UI" badge: tabs carry no badge or icon (BRIEF). A chat is known by its icon in the sidebar. "Chat tab menu" shows a chat tab. | changed |
| C-019 | Chat tab status | Chat-Desktop: Status is the mark in the sidebar row (Sessions board), not on the tab; with the sidebar hidden it sits before the tab name. | changed |
| C-020 | Chat tab title | Chat-Desktop: Tab name: first message, then Claude's title; the engine owns it. | behaviour |
| C-021 | Rename a chat | Chat-Desktop: "Chat tab menu": "Rename"; an empty name brings the automatic one back. | drawn |
| C-022 | Chat tab context menu | Chat-Desktop: "Chat tab menu": Open to the Side, Move to Dock, Rename, Show as Terminal, Details, Copy Session ID, End Session. Same as the session menu in the sidebar. | drawn |
| C-023 | Chat in a split | Chat-Desktop: "Narrow pane": a chat in a 420 px pane, list padding 16 and no centred column (the tablet's split form). | drawn |
| C-024 | System notifications for chats | System-Dialogs: pieces "Notification, needs you" and "Notification, finished" | drawn |
| C-025 | Show chat as terminal | Chat-Desktop: "Chat tab menu": "Show as Terminal". Refused before the first message and while Claude works (the two last lines of Chat-Composer "Short status messages"). The change itself: Sessions-Sources "Chat becomes a terminal". | drawn |
| C-026 | Show terminal as chat | Chat-Desktop: "Terminal becomes a chat": "Switching to chat", up to 15 s. | drawn |
| C-027 | Switch failure toasts | Chat-Composer: "Short status messages", last two lines: on the status line, not toasts. An engine error uses the same line. | changed |
| C-028 | Where switching is available | Chat-Desktop: Switching is offered for local terminals only; elsewhere the menu entry is absent. | behaviour |
| C-029 | Your message bubble | Chat-Rows: "Your messages". Bubble at most 80% wide, column 740 (tablet), not 85% and 860. | changed |
| C-030 | Copy your message | Chat-Rows: "Your messages": copy icon left of the time; a check for 1.5 s after a copy. | drawn |
| C-031 | Message time | Chat-Rows: "Your messages": the time under the bubble. Pointer on it gives the full date and time (system tooltip, not drawn). | drawn |
| C-032 | Day dividers | Chat-Rows: "Your messages": Yesterday, Today. | drawn |
| C-033 | Pictures on a message | Chat-Rows: "Your messages": 72 px thumbnails on the bubble; a picture that is not loaded shows the picture icon. | drawn |
| C-034 | Full-size picture overlay | Chat-Rows: "Picture viewer", "Full picture failed". As on the tablet it zooms (click 2.5x, pinch to 6x); no save, no next and previous. | changed |
| C-035 | File chips on a message | Chat-Rows: "Your messages": file chip "discount-rules.pdf" on the bubble. | drawn |
| C-036 | Slash command line | Chat-Rows: "Your messages": a slash command is a bubble with the command in the code font and a time (tablet), not a quiet line. No copy, no menu. | changed |
| C-037 | Command answered by Claude Code itself | Chat-Rows: "Notes and dividers": "Switched to Sonnet 5.5", "Effort: High", "Ultracode on". | drawn |
| C-038 | Reply text as markdown | Chat-Rows: "Reply", "Other markdown": headings, lists, task list, quote, rule, table, code block, link. Never HTML; Mermaid stays a code block. | drawn |
| C-039 | Reply streaming | Chat-Rows: "Reply being written". Only the last part is redrawn, 10 to 15 times a second (spec 6). No cursor mark, as on the tablet. | drawn |
| C-040 | Thinking row | Chat-Rows: "Notes and dividers": "Thinking…", then "Thought for 12s". The line does not unfold (tablet). | changed |
| C-041 | Compacted conversation row | Chat-Rows: "Notes and dividers": divider "Conversation compacted". No summary to unfold (tablet). | changed |
| C-042 | Notices | Chat-Rows: "Notes and dividers": quiet line (info, warn) and red line (error). | drawn |
| C-043 | Stopped turn notice | Chat-Rows: "Notes and dividers": "Stopped." | drawn |
| C-044 | Failed turn notice | Chat-Rows: "Notes and dividers": red line "API error: …"; "Could not send": the red box. | drawn |
| C-045 | Background task ended line | Chat-Tools: "Row end words": a background command that ended is a row "Command" with "finished" (green dot) or "exit 1" (amber dot), not a line of text. | changed |
| C-046 | Turn footer | Chat-Rows: "Reply": "14:02 · 48s · $0.18 total" under the reply. | drawn |
| C-047 | Working indicator | Chat-Rows: "Reply being written": status line "Working…" with the turning mark. No elapsed time, as on the tablet. | drawn |
| C-048 | Claude continues by itself | Chat-Rows: A turn Claude starts itself has no bubble above it; it begins with the first row of that turn. | behaviour |
| C-049 | Rewound branches | Chat-Rows: Only the current branch is listed after a rewind; no switcher. | behaviour |
| C-050 | Follow new output | Chat-Rows: The list follows new output; scrolling up releases it, the bottom (or "Latest") takes it back. | behaviour |
| C-051 | Latest button | Chat-Rows: "Pinned message, Latest": the "Latest" button, no count. | drawn |
| C-052 | Pinned message | Chat-Rows: "Pinned message, Latest": the latest own message pinned at the top, one line (tablet), not two. A click scrolls to it. | changed |
| C-053 | Tool card anatomy | Chat-Tools: "Tool rows, closed", "Row end words": dot (blue running, green done, amber with a red border failed, grey stopped), bold verb, detail in the code font, end word, chevron. | drawn |
| C-054 | Which tool cards open by default | Chat-Tools: Rows start closed (tablet); only "Update todos" and the workflow card start open. Edit, Write, Plan and Question open on a click. | changed |
| C-055 | Tool verbs | Chat-Tools: "Tool rows, closed": the 17 verbs; any other tool by its own name. | drawn |
| C-056 | Tool input while streaming | Chat-Tools: No raw JSON while the input arrives: the row shows the verb and the blue dot ("Row end words", first row). | changed |
| C-057 | Long tool output | Chat-Tools: "Bash, open": long output scrolls inside the box (260 high), as on the tablet. No "Show N more lines". | changed |
| C-058 | Bash tool card | Chat-Tools: "Bash, open", "Bash, failed": "$ command", then the output. | drawn |
| C-059 | Edit and MultiEdit tool card | Chat-Tools: "Edit, open": diff without line numbers. | drawn |
| C-060 | Write tool card | Chat-Tools: "Write, open": the content as added lines. | drawn |
| C-061 | Read tool card | Chat-Tools: "Tool rows, closed": "Read" with the path; the row has nothing to open. | drawn |
| C-062 | Update todos tool card | Chat-Tools: "Update todos": done struck through with a check, in progress bold, pending with a ring. | drawn |
| C-063 | Search, Find files, Web search, Fetch cards | Chat-Tools: "Search and fetch, open": Search, Find files, Fetch, Web search with their output. | drawn |
| C-064 | Plan tool card | Chat-Tools: "Plan, open": the plan as markdown. | drawn |
| C-065 | Question tool card | Chat-Tools: "Question, answered": question and answer as text. | drawn |
| C-066 | MCP tool card | Chat-Tools: "Other tools, open": "create_issue" with the server "tracker", input as JSON, result. | drawn |
| C-067 | Any other tool card | Chat-Tools: "Other tools, open": "NotebookRead", input as JSON plus output. | drawn |
| C-068 | Pictures in tool results | Chat-Tools: "Other tools, open": "Read docs/checkout-flow.png" shows "[image]". | drawn |
| C-069 | ToolSearch calls are hidden | Chat-Tools: ToolSearch calls never get a row. | behaviour |
| C-070 | Background status chip on a tool card | Chat-Tools: "Row end words": running, done, failed, stopped, no result. | drawn |
| C-071 | Agent card | Chat-Tools: "Tool rows, closed" and "Row end words": "Agent", "type · description", end word. | drawn |
| C-072 | Agent card open | Chat-Tools: "Agent, open": nested rows, then the report. | drawn |
| C-073 | Background agent states | Chat-Tools: "Row end words": the five agent rows. No stop action, as on the tablet. | drawn |
| C-074 | Agent work loaded from history | Chat-Tools: No "Loading the agent's work…" line (tablet has none): the nested rows appear when they are loaded. | changed |
| C-075 | Workflow card | Chat-Tools: "Workflow running": header "Workflow", "name · task id", "5 agents · 2m · 86k tokens"; open at first. | drawn |
| C-076 | Workflow current step line | Chat-Tools: "Workflow running": the line "implementer: Edit: src/checkout/discount.ts". | drawn |
| C-077 | Workflow phases | Chat-Tools: "Workflow running": "Phase 2 of 4 · Implement · next: Verify" with chips done, now, to-do, skipped; "Workflow failed": failed and stopped chips. | drawn |
| C-078 | Workflow agent rows | Chat-Tools: "Workflow running": agent rows, "Show 2 earlier agents"; "Workflow failed": "3 older agents not shown". | drawn |
| C-079 | Workflow agent row unfolded | Chat-Tools: "Workflow running": "implementer" unfolded to its newest steps. | drawn |
| C-080 | All steps of a workflow agent | Chat-Tools: "Workflow running": "Hide steps" with the numbered list; "Workflow failed": "The oldest 30 steps are left out."; "Agent steps: loading, none, failed". | drawn |
| C-081 | Workflow footer | Chat-Tools: Last line of each workflow card: "Started in the background", "Completed", "Not finished in this session", with the counts. | drawn |
| C-082 | Workflow starting state | Chat-Tools: "Workflow starting": "starting…", "Starting agents…". | drawn |
| C-083 | Workflow in a resumed chat | Chat-Tools: In a resumed chat the card is rebuilt from the run's files and looks the same. | behaviour |
| C-084 | Background running bar | Chat-Tools: "Background pill" (accent mark: agents run), "Background pill, commands only" (quiet). Shown only while something runs. | drawn |
| C-085 | Background running list | Chat-Tools: "Running in the background": the sheet inside the pane; a row scrolls to its card. Esc and a click outside close it. | drawn |
| C-086 | Request card general rules | Chat-Requests: "Request in the chat": the card is the last row of the chat (tablet), not a strip above the message box; one at a time; the status line says "Waiting for your answer". | changed |
| C-087 | Permission request for a command | Chat-Requests: "Request in the chat": "Allow Bash?", "$ pnpm test discount". | drawn |
| C-088 | Permission request for a file change | Chat-Requests: "File change": "Allow Edit?" with the path and the diff; the diff box scrolls (160 high). | drawn |
| C-089 | Permission request for MCP or other tool | Chat-Requests: "Other tool": "Allow create_issue?" with server and input on the title line. | drawn |
| C-090 | Permission answers | Chat-Requests: Every permission piece: "Yes", the second Yes when Claude Code offers one, "No". Keys 1 and 3 as today, after 0.5 s; key 2 for the second Yes is a proposal (decisions). | drawn |
| C-091 | Remembered rule wording | Chat-Requests: The second Yes in "Request in the chat", "File change", "Folder access", "Other tool"; "No rule offered" has none. | drawn |
| C-092 | Say no with a reason | Chat-Requests: "No, with a reason": the field under the buttons; "No" sends it. | drawn |
| C-093 | Question request | Chat-Requests: "One question", "Option picked", "Several questions": header, question, options with a line of detail, "Submit answers" (off until all are answered), "Skip". | drawn |
| C-094 | Plan approval request | Chat-Requests: "Plan": "Ready to code? Claude's plan:", the plan, three answers; "After the plan: Accept edits": the mode button follows. | drawn |
| C-095 | Request withdrawn | Chat-Requests: A card answered elsewhere or made void by a stop just goes; "After Yes" and "After an answer" show what is left. While another device holds the chat: "In use on another device". | behaviour |
| C-096 | Unsupported requests | Chat-Requests: Requests the app does not know are refused without a row. | behaviour |
| C-097 | Message text field | Chat-Composer: "Empty" ("Message Claude…"), "Several lines"; grows from 1 to 6 lines (tablet; was 240 px), then scrolls. One placeholder, not three. | drawn |
| C-098 | Send button | Chat-Composer: "Empty": the round Send button; it does nothing while the box is empty. | drawn |
| C-099 | Stop button | Chat-Composer: "Claude works": Stop takes the place of Send while the box is empty. Key: Chat-Desktop "Stop key". | drawn |
| C-100 | Writing while Claude works | Chat-Composer: Text typed while Claude works is sent after the turn: see C-143. | behaviour |
| C-101 | Ctrl+C ladder as in a terminal | Chat-Composer: Ctrl+C: stop, then clear the box, then (twice within 2 s) leave Claude Code. Unchanged. | behaviour |
| C-102 | Earlier messages with arrow keys | Chat-Composer: ↑ and ↓ in an empty box step through earlier messages. Unchanged. | behaviour |
| C-103 | Slash menu | Chat-Composer: "Slash list": commands above the box, name and description; a click inserts, it does not run. | drawn |
| C-104 | Slash menu states | Chat-Composer: No "Loading commands…" and no "No commands" row (tablet): the list shows only when something matches. | changed |
| C-105 | File menu on @ | Chat-Composer: "@" opens the sheet "Project file" ("Project file", "Project file, searching", "Project file, nothing matches"); it lists the chat's folder and inserts @path. | changed |
| C-106 | Paste pictures | Chat-Desktop: "Picture pasted": a chip with thumbnail and ✕ in the box; the same limits as attached pictures. | drawn |
| C-107 | Attach or drop files is missing | Chat-Composer: A dropped or attached file is attached, never opened as a tab: C-146, C-147. | behaviour |
| C-108 | Text sent from elsewhere | Chat-Composer: Text from voice, a note or a skill is put at the cursor, never sent. | behaviour |
| C-109 | Draft kept | Chat-Composer: The draft stays with the session while it lives, also under a request card. | behaviour |
| C-110 | Message box focus rules | Chat-Composer: The box has the focus when its chat is shown; a request card takes it only in that chat. | behaviour |
| C-111 | Warm-up | Chat-Composer: "Claude is starting": the status line says "Starting Claude…" with its own mark, so a start no longer looks like work. | behaviour |
| C-112 | Mode pill | Chat-Composer: The mode is a round icon button (tablet), no word; "Bypass permissions": red icon and a red line around the box. The name is the tooltip. | changed |
| C-113 | Mode menu | Chat-Composer: "Mode": the sheet with the five modes, icon, description, check; the list comes from the engine. | drawn |
| C-114 | Shift+Tab cycles the mode | Chat-Composer: ⇧⇥ steps through the modes; Bypass permissions is never in the round. Unchanged. | behaviour |
| C-115 | Bypass confirmation | Chat-Composer: "Bypass confirm": dialog inside the pane, Cancel and Turn on. | drawn |
| C-116 | Mode refused line | Chat-Composer: "Mode refused": the red box above the status line. | drawn |
| C-117 | Mode changed by Claude | Chat-Composer: The mode button follows a change made by Claude (Chat-Requests "After the plan: Accept edits"). | behaviour |
| C-118 | Model pill | Chat-Composer: "Empty": "Opus 5.5 · High"; "Ultracode on": "Sonnet 5.5 · Ultracode". An unknown model reads "Model". | drawn |
| C-119 | Model list | Chat-Composer: "Model": the sheet; names and descriptions come from the engine; "Earlier versions" folds. | drawn |
| C-120 | Changing the model | Chat-Composer: The model can change while Claude works ("Model while Claude works"); the chat gets "Switched to …" (Chat-Rows "Notes and dividers"). | behaviour |
| C-121 | Effort slider | Chat-Composer: "Model" (High), "Earlier versions, Auto, Ultracode" (Auto), "Model while Claude works" (off). | drawn |
| C-122 | Ultracode switch | Chat-Composer: "Model": "Ultracode off"; "Earlier versions, Auto, Ultracode": "Ultracode on". Only when Claude Code offers it. | drawn |
| C-123 | Typed /model and /effort keep pill in step | Chat-Composer: A typed /model or /effort moves the pill and the sheet. | behaviour |
| C-124 | Tokens in context | Chat-Composer: "Status line": "45.2k tokens" in the idle line. | drawn |
| C-125 | Cost of this run | Chat-Composer: "Status line": "$0.31" in the idle line. | drawn |
| C-126 | Rate and plan limits have no chat UI | Chat-Rows: No own limit UI: the limit arrives as a notice line ("Notes and dividers": "The usage limit resets at 18:00."). Numbers are on the Meters board. | behaviour |
| C-127 | Not logged in has no chat UI | Chat-Rows: No login UI in the chat: a failed start shows the red box ("Could not send"); logging in is in Settings, Accounts. | behaviour |
| C-128 | Claude Code not found notice | Chat-Rows: "Claude Code not found". | drawn |
| C-129 | Process ended notice | Chat-Rows: "Process ended": exit code and the last error lines; the next message resumes. | drawn |
| C-130 | Could not start or send notices | Chat-Rows: "Could not send": the same red box carries all five texts. | drawn |
| C-131 | Web links | Chat-Rows: A web link opens the browser; the window never navigates. Drawn as a link in "Reply". | behaviour |
| C-132 | Paths look like links | Chat-Rows: "Reply": the path "src/checkout/discount.ts:21" in the accent colour. | drawn |
| C-133 | Click a path | Chat-Rows: A click on a path opens the file at the line and reveals it in the tree. | behaviour |
| C-134 | Modifier click on any word or link | Chat-Rows: ⌘-click: a web address opens the browser, a path shows in Finder. | behaviour |
| C-135 | Path problem toasts | Chat-Composer: "Short status messages": the four path texts appear on the status line, not as toasts. | changed |
| C-136 | Right-click a web link | Chat-Desktop: "Link menu": Open in Browser, Copy Link, Copy Message. | drawn |
| C-137 | Right-click a path | Chat-Desktop: "Path menu": Open in Playdown, Reveal in Finder, Copy Path, Copy Message. | drawn |
| C-138 | Right-click your message | Chat-Desktop: "Your message menu": Fork Session from Here, Copy Message. "Reply menu": Copy Message. | drawn |
| C-139 | Skills, agents and commands picker | Chat-Desktop: "Skills in the palette": a palette mode ("/"), not a modal: kind icon, name, description, where it comes from. | changed |
| C-140 | Skills picker actions | Chat-Desktop: "Skills in the palette", last line: Open ↩, Insert in message ⌘↩ (not for agents). | drawn |
| C-141 | Skills picker states | Chat-Desktop: "Skills: looking", "Skills: none"; nothing matches is the palette's "No match" (Files-Palette). | drawn |
| C-142 | Phone drives the same chat | Settings-Remote: Messages and answers from a phone are normal chat rows; only the devices mark in the sidebar foot says a device is connected. | behaviour |
| C-143 | Queue one message while Claude works | Chat-Desktop: "Queued while Claude works": the tablet's form, a bubble with "Sends when Claude is done · Cancel"; more text stays in the box. Also Chat-Composer "Sent while Claude works". | drawn |
| C-144 | Copy a reply | Chat-Rows: "Reply": copy icon at the start of the line under the reply; not while the reply is being written ("Reply being written" has none). | drawn |
| C-145 | Context percentage | Chat-Desktop: "Context left": tooltip on the status line, "45.2k of 200k · 77% left". The line itself is unchanged; no red from 80% (decisions). | changed |
| C-146 | Attach files | Chat-Composer: "Add to message": + opens the sheet (tablet); "Attachments": chips with ✕ in the box. Pictures up to 5 MB, other files by path. Desktop tiles: decisions. | changed |
| C-147 | Drop files on a chat | Chat-Desktop: "Files dragged in": dashed accent outline on the pane; the files are attached. | drawn |
| C-148 | Long chats drawn in part | Chat-Rows: Only the rows near the screen are drawn. A cut turn says so: "Earlier steps" ("Show 42 earlier steps"), "Earlier steps loading". | behaviour |
| C-149 | Hidden chats keep place and open cards | Chat-Desktop: A hidden chat keeps its scroll place, open rows and draft (spec 6). | behaviour |
| C-150 | Calmer streaming | Chat-Desktop: Streaming text is drawn 10 to 15 times a second (spec 6). | behaviour |
| C-151 | Unused chats free their process | Chat-Desktop: An unused chat frees its process after 30 min; nothing changes on screen. | behaviour |
| C-152 | Effort kept on restart | Chat-Desktop: The effort level is kept when the process restarts. | behaviour |
| E-001 | Editor group | Layout-Split: each pane has its own plain-text tab strip; right pane holds discount.ts | drawn |
| E-002 | Empty editor group | Files-Views: piece "Empty pane": only the + (no "No file open" text, no key hint) | changed |
| E-003 | Start page instead of the editor | Sessions: piece "Nothing open yet": one icon and Open Folder; with a folder open the start is the empty chat (Main-New) | changed |
| E-004 | Terminal takes the whole main area | A pane shows whatever tab is in it; a terminal may fill the main area (D-05), no separate editor area | behaviour |
| E-005 | Split right button | Files-Views: piece "Tab states", fourth strip: split icon on hover with tooltip "Split right ⌘\" | drawn |
| E-006 | Split right shortcut | Ref-Shortcuts: Tabs and panes: ⌘\ Split right | drawn |
| E-007 | Split by dragging a tab | Layout-Drag: piece "Tab to an edge: split": half-pane overlay | drawn |
| E-008 | Tab drag ghost | Layout-Drag: drag ghost chip with the tab name under the pointer | drawn |
| E-009 | Move a tab to another group | Layout-Drag: piece "Tab between tabs: reorder": insertion line gives a real drop position | changed |
| E-010 | Resize editor splits | Layout-Drag: piece "Divider: resize, double-click evens"; keyboard resize in View menu (Ref-Menus) | changed |
| E-011 | Focus next or previous group | Ref-Shortcuts: Tabs and panes: ⌥⌘→ ⌥⌘← Next, previous pane | drawn |
| E-012 | Group closes by itself when empty | A pane closes when its last tab closes; the last pane stays, empty (Files-Views "Empty pane") | behaviour |
| E-013 | Focus the editor from the terminal | Ref-Shortcuts: Tabs and panes: ⌘J moves focus between dock and pane | drawn |
| E-014 | Layout is not restored at start | Layout, tabs and splits are restored at start (spec 7: desktop stores tab layout); nothing to draw | changed |
| E-015 | Tab strip | Files-Views: piece "Tab states": plain-text tabs, tooltip with the full path | drawn |
| E-016 | Tab visual states | Layout-Split: normal, active (weight 600), active in the focused pane (accent line) | drawn |
| E-017 | Duplicate-name hint on tabs | Files-Views: piece "Tab states", second strip: "cart / types.ts", "checkout / types.ts" | drawn |
| E-018 | Unsaved dot | Files-Editor: dot after the tab name only (no status bar) | changed |
| E-019 | Close one tab | System-Dialogs: piece "Close an unsaved tab": closing an unsaved tab asks (D-14) | changed |
| E-020 | Close other tabs | Close Others keeps unsaved tabs open; they keep their dot | behaviour |
| E-021 | Close all tabs in the group | Close All keeps unsaved tabs open; they keep their dot | behaviour |
| E-022 | Tab context menu | Ref-Menus: Tab menu: adds Copy Path, Reveal, Split Right, Split Down, Move to Dock | changed |
| E-023 | Next and previous tab | Ref-Shortcuts: Tabs and panes: ⌃Tab, ⌃⇧Tab | drawn |
| E-024 | Select tab by number | Ref-Shortcuts: Tabs and panes: ⌘1 to ⌘9 | drawn |
| E-025 | Reorder tabs only moves to the end | Layout-Drag: piece "Tab between tabs: reorder": drop at any position | changed |
| E-026 | Opening an open file reuses its tab | One buffer per file, shared by all panes that show it | behaviour |
| E-027 | File entry points | System-Dialogs: Tree, palette, search, chat path, drop, new file; a failed open shows a toast (piece "More toasts") | behaviour |
| E-028 | Custom tab label for a skill file | A skill file's tab reads "{skill} / SKILL.md" (same form as the duplicate-name hint) | behaviour |
| E-029 | Tabs follow rename, delete and folder close | Tabs follow rename; a deleted file keeps its tab struck through (Files-Views "Tab states") | behaviour |
| E-030 | Agent setup tab | Agent-Setup: Tab "Agent setup" in the main window, one at most. | drawn |
| E-031 | Title bar shows the active file name | Main: no title text in the window; the active tab is the title (macOS window title kept for Mission Control and the Window menu) | changed |
| E-032 | Markdown file kind | Markdown opens in preview | behaviour |
| E-033 | HTML file kind | Local HTML opens in preview on macOS; elsewhere as code | behaviour |
| E-034 | JSON file kind | .json, .jsonc and .json5 all get JSON colours and tools | changed |
| E-035 | Image file kinds | Ref-Menus: Image tab menu: "Open as Text" for SVG | changed |
| E-036 | Code file kinds | Highlighting only | behaviour |
| E-037 | Other files open as plain text | Plain text | behaviour |
| E-038 | Binary or non-UTF-8 file | Files-Views: piece "Not text": one line and Show in Finder | drawn |
| E-039 | Size limits when opening text | Files-Views: piece "Large file": size and Open Anyway | drawn |
| E-040 | No opening state for slow files | Files-Views: piece "Opening": tab appears at once with a spinner | drawn |
| E-041 | Save | Files-Editor: unsaved dot on the discount.ts tab; it goes when saved (⌘S, File menu) | drawn |
| E-042 | Save failed | Files-Views: piece "Save failed": toast stays until dismissed, with Save As… | changed |
| E-043 | Save conflict dialog for server files | System-Dialogs: piece "Save conflict": also for local files | changed |
| E-044 | Compare first from a save conflict | System-Dialogs: piece "Save conflict", Compare button; opens the tab "discount.ts ↔ on disk" (Files-Views, Diff) | drawn |
| E-045 | Local file changed on disk, no edits | Files-Views: piece "Tab states": changed-on-disk mark on the tab for a moment | changed |
| E-046 | Local file changed on disk, with edits | System-Dialogs: piece "Save conflict" is shown at the next save instead of overwriting | changed |
| E-047 | File deleted on disk | Files-Views: piece "Tab states": name struck through | changed |
| E-048 | Unsaved work at quit | System-Dialogs: piece "Quit with unsaved files" | drawn |
| E-049 | Status bar for the open file | Files-Editor: no status bar: line and column at the right end of the jump bar | changed |
| E-050 | Editor basics | Files-Editor: line numbers, active line, 13 px mono | drawn |
| E-051 | Selection | Single selection, as before | behaviour |
| E-052 | Markdown editing | Fenced code coloured; lists continue on Enter | behaviour |
| E-053 | Frontmatter in the editor | Files-Views: piece "Markdown source, folding": tinted frontmatter block with a left line | drawn |
| E-054 | Folding | Files-Views: piece "Markdown source, folding": chevrons in the gutter, folded "5 lines" | drawn |
| E-055 | Editor themes follow the app theme | Editor colours follow the app theme (Main-Light, Foundations) | behaviour |
| E-056 | Find and replace panel | Files-Views: piece "Find and replace": match counter added; options are icons | changed |
| E-057 | Find keys | Ref-Shortcuts: Find: F3, ⇧F3, Enter, ⇧Enter, Esc, ⇧⌘L, ⌘D | drawn |
| E-058 | Go to line | Files-Views: piece "Go to line": field under line:column in the jump bar | changed |
| E-059 | Editing keys | Ref-Shortcuts: Editing keys | drawn |
| E-060 | Format JSON | Files-Views: piece "JSON": Format ⌥⇧F in the jump bar menu | drawn |
| E-061 | Minify JSON | Files-Views: piece "JSON": Minify ⇧⌘M in the jump bar menu | drawn |
| E-062 | Invalid JSON | Files-Views: piece "JSON": the line is tinted and named ("Trailing comma") | drawn |
| E-063 | Sort keys option | Files-Views: piece "JSON": Sort Keys check in the jump bar menu | drawn |
| E-064 | Git change marks in the gutter | Files-Editor: gutter: green lines 10 and 11, blue line 12 | drawn |
| E-065 | Click a git mark | Files-Editor: gutter marks; a click opens the diff tab (Files-Views, Diff) | drawn |
| E-066 | Gutter baseline after a commit | Baseline refreshes when .git changes, in worktrees too | behaviour |
| E-067 | Zoom applies to the whole app | Zoom applies to the whole window | behaviour |
| E-068 | Read-only editor | Files-Views: piece "Read only": lock in the jump bar, tooltip names the device | drawn |
| E-069 | Edit or preview toggle | Files-Preview: top right: pencil (Edit) when in preview, eye when editing | drawn |
| E-070 | View mode belongs to the group | View mode is kept per file, not per pane | changed |
| E-071 | Side-by-side edit and preview | Split right, then switch one side to edit; no scroll sync | behaviour |
| E-072 | Rendered markdown | Files-Preview: rendered page, column 740 | drawn |
| E-073 | Code highlighting in preview | Files-Preview: code block at the bottom of the page | drawn |
| E-074 | Task lists in preview | Files-Preview: "Open points" task list; a tick writes to the file (proposal) | drawn |
| E-075 | Links in preview | Web links open the browser; relative file links open a tab | behaviour |
| E-076 | Images in markdown | Relative images load from the file's folder | behaviour |
| E-077 | Frontmatter card | Files-Preview: frontmatter card at the top | drawn |
| E-078 | Mermaid diagrams | Files-Views: piece "Diagram": drawn diagram | drawn |
| E-079 | Mermaid errors | Files-Views: piece "Diagram": source outlined in red with the error line | drawn |
| E-080 | Mermaid fence variants | ```mermaid and ~~~mermaid fences are read | behaviour |
| E-081 | Find in preview | Files-Views: piece "Find in preview": field, 3 / 9, previous, next, close | drawn |
| E-082 | Find in preview limits | Plain text, no options, about 500 hits | behaviour |
| E-083 | JSON preview is unreachable | Still unreachable, as today (proposal: delete the dead code) | behaviour |
| E-084 | Empty document preview | An empty document shows a blank page | behaviour |
| E-085 | Live HTML page | Files-Views: piece "Web page preview": Reload and Open in browser added to the strip | changed |
| E-086 | HTML live reload | Reloads when the page or a file it loads changes | changed |
| E-087 | HTML preview loading state | Files-Views: piece "Opening": the same spinner while a page loads | drawn |
| E-088 | HTML preview error state | Files-Views: piece "Preview failed": one line and Open in Browser | drawn |
| E-089 | What the page may load | Same limits; a refused file is named in a toast | behaviour |
| E-090 | HTML preview limit of 8 | More than 8 previews: the oldest reloads when shown again | behaviour |
| E-091 | Links in the HTML page | Web links to the browser; local files as tabs | behaviour |
| E-092 | App shortcuts inside the HTML page | ⌘W, ⌘S, ⌘\, ⌘1 to 9, ⌘F always reach the app | changed |
| E-093 | No find in HTML preview | ⌘F in a web page preview does nothing; Find is greyed in the Edit menu | behaviour |
| E-094 | Open in real browser | Files-Views: piece "Web page preview": Open in browser icon in the strip | drawn |
| E-095 | Image view | Files-Views: piece "Image": centred on a checkerboard | drawn |
| E-096 | Image viewer has no controls | Files-Views: piece "Image": zoom out, percent, zoom in, fit; size in the jump bar | changed |
| E-097 | Image states | Files-Views: pieces "Opening" and "Large file" serve images too | drawn |
| E-098 | Image changed on disk | The image reloads when the file changes | changed |
| E-099 | Diff against HEAD | Files-Views: piece "Diff against HEAD" | drawn |
| E-100 | Compare two files | Files-Views: Diff strip: tab "totals.ts ↔ rules.ts"; the marked file is named in the tree menu (Ref-Menus) | drawn |
| E-101 | Compare your edits | Files-Views: Diff strip: tab "discount.ts ↔ on disk" | drawn |
| E-102 | Compare from Agent setup | Agent setup opens the same diff tab | behaviour |
| E-103 | Diff layout | Files-Views: piece "Diff against HEAD": side by side with syntax colours; icon switches to one column | changed |
| E-104 | Diff colours and legend | Files-Views: no legend: removed rows red, added rows green, changed characters marked (line 13) | changed |
| E-105 | Collapsed unchanged parts | Files-Views: "8 unchanged lines", "6 unchanged lines" | drawn |
| E-106 | Diff loading and error | Files-Views: pieces "Opening" and "Diff failed" | drawn |
| E-107 | No differences | Files-Views: piece "Nothing differs": "No differences" | changed |
| E-108 | Missing diff tools | Files-Views: Diff strip: change count "2 / 3", previous, next, one-column toggle | changed |
| E-109 | Diff does not update | The diff follows the file while it is open | changed |
| E-110 | Annotate mode switch | Files-Preview: Notes icon at the top right, on per file | changed |
| E-111 | Annotations panel | Files-Preview: notes panel at the right | drawn |
| E-112 | Resize the annotations panel | Panel width 200 px to 60%, remembered | behaviour |
| E-113 | Pick a markdown block | Files-Preview: hovered paragraph with a + mark | drawn |
| E-114 | Quote exact text | Selected text is quoted (300 characters), else the block | behaviour |
| E-115 | Pick an HTML element | Files-Views: piece "Web page preview": dashed amber outline and a number | changed |
| E-116 | Note prompt | Files-Views: piece "New note": inline field with the quote; Esc keeps the draft | changed |
| E-117 | Marks on annotated places | Files-Preview: accent bar plus the note's number in the margin | changed |
| E-118 | Note list | Files-Preview: panel: number, quote, comment; delete on hover | changed |
| E-119 | Jump to a note | A click on a note scrolls to its place and flashes it | behaviour |
| E-120 | Delete a note | Files-Preview: trash on the hovered note; a toast offers Undo | changed |
| E-121 | A note cannot be edited | Files-Preview: pencil on the hovered note | changed |
| E-122 | Clear a file's notes | Ref-Menus: Notes panel menu: Clear Notes in This File (asks first) | changed |
| E-123 | Notes in other files | Files-Preview: other files' notes are listed under the file name (README.md) | changed |
| E-124 | Annotation empty states | Files-Views: piece "No notes yet": one icon and one line | changed |
| E-125 | Copy as prompt | Files-Preview: copy icon in the panel foot | drawn |
| E-126 | Send to terminal | Files-Preview: panel foot: target session and send; Files-Views "Send to", "Notes sent" with Undo | changed |
| E-127 | Prompt format | Same prompt format | behaviour |
| E-128 | Where notes are kept | Kept by the desktop app (spec 7), copied once from the old app | behaviour |
| E-129 | Notes after edits, rename, delete | A note is tied to its quote and follows a rename | changed |
| E-130 | Outline section | Files-Views: piece "Outline": opens from the symbol in the jump bar (no sidebar section) | changed |
| E-131 | Outline heading list | Files-Views: piece "Outline": list of symbols; headings for markdown | drawn |
| E-132 | Jump to a heading | Choosing an entry moves the cursor or scrolls the preview | behaviour |
| E-133 | Outline states | Files-Views: piece "Outline": the current entry is marked; typing filters | changed |
| E-134 | Outline on other file kinds | Code files list symbols, not # comments | changed |
| E-135 | Hold to talk | Files-Palette: piece "Voice tooltip": "Voice hold right ⌥" | drawn |
| E-136 | Tap to start and stop | Ref-Shortcuts: Voice: tap right ⌥ to start and stop | drawn |
| E-137 | Custom voice shortcut | Settings: Window "Voice": Shortcut with key caps; unset = dashed cap "Set" (states piece). | drawn |
| E-138 | Cancel voice input | Files-Palette: piece "Voice: listening": × on the pill; Esc also cancels | changed |
| E-139 | Voice status pill | Files-Palette: piece "Voice: listening": floating pill above the focused field (no status bar) | changed |
| E-140 | Voice limits | Files-Palette: piece "Voice: last 10 seconds": the time turns amber | changed |
| E-141 | Transcribing | Files-Palette: piece "Voice: writing it down" | drawn |
| E-142 | Where the dictated text goes | Text goes to the focused field; an editor counts as a field | changed |
| E-143 | Nothing heard toasts | Files-Palette: piece "Voice messages": "No speech heard" | drawn |
| E-144 | Voice error toasts | Files-Palette: piece "Voice messages": blocked microphone with Open System Settings | changed |
| E-145 | Voice is off message | Files-Palette: piece "Voice messages": "Voice is off" with Turn On | changed |
| E-146 | Voice on or off setting | Settings: Window "Voice": Hold right ⌥ to talk, switch; disabled until engine and model exist (piece "Voice setup states" row 1). | drawn |
| E-147 | Install the speech engine | Settings: Piece "Voice setup states": Speech engine Install; installing with the ring and Stop; installed "whisper.cpp 1.7.4" + Remove in the window (remove is new). | drawn |
| E-148 | Download the voice model | Settings: Piece "Voice setup states": Model, 574 MB, Download; progress bar "212 of 574 MB" with stop; Remove in the window (new). | drawn |
| E-149 | Choose the voice model | Settings: Window "Voice": Model, select "large-v3-turbo". | drawn |
| E-150 | Voice language | Settings: Window "Voice": Language, segmented Auto / Indonesian / English. | drawn |
| E-151 | Voice setup finished and refresh | Settings: No Refresh button: the rows refresh themselves and the switch turns on when both parts exist. | changed |
| E-152 | New worktree and agent | Sessions-Sources: New worktree | drawn |
| E-153 | Switch or remove a worktree | Files-Palette: piece "Worktrees and recent folders": Switch to Worktree, Remove Worktree | drawn |
| E-154 | Pull request picker | Sessions-Sources: Pull requests | drawn |
| E-155 | Check out a pull request | Sessions-Sources: piece "Pull requests": Enter checks out ("Checking out 214 into a worktree"); Open on GitHub icon on the row | drawn |
| E-156 | Git status list missing on desktop | Files-Editor: Changed files carry M and A letters in the tree; no stage or commit (open question, D-15) | behaviour |
| P-001 | Settings modal | Settings: Own macOS window 780 x 560 instead of a 560 px modal; closes with the red light, ⌘W or Esc. Drawn seven times, once per section. | changed |
| P-002 | Four settings tabs | Settings: Seven sections in a left column (General, Sessions, Voice, Accounts, Remote, Engine, Shortcuts) with a search field; the last section is remembered. Left column of every window; piece "Search". | changed |
| P-003 | Toast messages | System-Dialogs: toast pieces | drawn |
| P-004 | Prompt dialog with one text input | System-Dialogs: piece "Name prompt" | drawn |
| P-005 | Theme setting | Settings: Window "General": Theme, segmented Auto / Dark / Dimmed / Light, no emoji. | drawn |
| P-006 | Auto theme schedule | Settings: Piece "Tooltips": the tooltip of Auto, "Light from 06:00, dark from 18:00". | drawn |
| P-007 | Title bar colour swatches | Settings: Named "Window colour" (there is no title bar); five round swatches in "General", Plain = the accent; names as tooltips (piece "Tooltips": Orange). | changed |
| P-008 | Sidebar position setting | Settings: Window "General": Sidebar, segmented Left / Right. | drawn |
| P-009 | Zoom setting | Settings: Window "General": Zoom, minus, 100%, plus; a click on the percent resets. | drawn |
| P-010 | JSON sort keys setting | Settings: Window "General": Sort JSON keys, switch. | drawn |
| P-011 | Install the playdown command | Settings: Piece "Command line tool states": Install, installing; installed in "General". | drawn |
| P-012 | Command installed state and uninstall | Settings: Window "General": Command line tool, /usr/local/bin/playdown, Remove (no confirm: one click installs it again). | drawn |
| P-013 | Command install errors | Settings: Piece "Command line tool states" row 3: fail mark, "No folder in PATH can be written", Retry. | drawn |
| P-014 | Shell command playdown path | `playdown <path>` opens a folder, or a file as a tab | behaviour |
| P-015 | Shell command playdown update | `playdown update` prints to the terminal | behaviour |
| P-016 | Shell flags version and help | --version and --help print to the terminal | behaviour |
| P-017 | App version and update check | Settings: Window "General": Updates, 2.0.4, Check. | drawn |
| P-018 | Up to date toast | Settings: No toast: a green check beside the version (piece "Update states" row 2). | changed |
| P-019 | Update in place | Settings: Piece "Update states" rows 3 and 4: "2.1.0 available" + Update; progress bar, percent, cancel. | drawn |
| P-020 | Restart to finish | Settings: Piece "Update states" row 5: "2.1.0 ready", Restart. | drawn |
| P-021 | Restart confirm | Settings: Dialog "Restart to update": "2 windows close and 3 working sessions stop." | drawn |
| P-022 | Update by command on Linux | Settings: Linux stays on the old app (N-056); no "Copy command" row in this macOS design. | behaviour |
| P-023 | Update by download page | Settings: An install that cannot update in place gets the same "Update" button; it opens the download page. | behaviour |
| P-024 | Update errors | Settings: Piece "Update states" row 6: fail mark, "No connection", Retry; the other error texts use the same row. | drawn |
| P-025 | Notifications switch | Settings: Three switches under "Notify when" in "Sessions": a session needs you, a session finishes, a command fails. Refused permission: piece "Notifications blocked" (mark + Open System Settings). | changed |
| P-026 | Failed command marks switch | Settings: Window "Sessions": Mark failed commands, switch. | drawn |
| P-027 | Agent command setting | Settings: Window "Sessions": Agent command, text field "claude". | drawn |
| P-028 | Meters in status bar switch | Settings: No status bar: the switch is "Meters in the sidebar" in "Sessions"; what it turns on is drawn on the Meters board. | changed |
| P-029 | quota-axi install row | Settings: Piece "Usage limits states" row 1: quota-axi, Install. No paragraphs. | drawn |
| P-030 | quota-axi installed, update, uninstall | Settings: Window "Accounts": quota-axi 0.9.2, Remove; states piece: "0.9.4 available", Update, Remove; dialog "Remove usage tool" names the Keychain permissions. | drawn |
| P-031 | Node.js missing row | Settings: Piece "Usage limits states" row 2: Node.js, mark Missing, Install. | drawn |
| P-032 | Stop an install | Settings: Stop is a button in the installing row (states piece row 3, also Speech engine); no toast, the row returns to Install. | changed |
| P-033 | Provider list | Settings: Window "Accounts" under "Usage limits": provider rows Cursor, Gemini, z.ai, sorted by state. | drawn |
| P-034 | Provider login state | Settings: State is a mark instead of four texts: green check logged in, amber disc not logged in, turning ring waiting (window "Accounts" Cursor; states piece Gemini, Copilot). Names in tooltips. | changed |
| P-035 | Connect or disconnect a provider | Settings: A switch per provider instead of Connect / Disconnect buttons (window "Accounts"). | changed |
| P-036 | Allow Keychain access | Settings: Window "Accounts": Gemini, button "Keychain…"; waiting state in the states piece (ring, button disabled). The long explanation is gone. | drawn |
| P-037 | Show all or hide providers | Settings: Window "Accounts": quiet button "Show all 19". | drawn |
| P-038 | Check providers again | Settings: Window "Accounts": reload icon (Check again) at the end of the provider list. | drawn |
| P-039 | Privacy paragraph | Settings: One .risk sentence under the providers instead of the privacy paragraph. | changed |
| P-040 | Add another account | Settings: Window "Accounts": field "Account folder" + Add; typed state in piece "Account row states". | drawn |
| P-041 | Accounts found on this computer | Settings: Window "Accounts": row with the search glyph, ~/.codex-team, Add; tooltip "Found on this Mac" in the states piece. | drawn |
| P-042 | Extra account row | Settings: Window "Accounts": row ~/.claude-work, mark, email, Log in. | drawn |
| P-043 | Log in to an extra account | Settings: Log in opens a terminal tab in the main window and Settings stays open; the row shows the working mark and Cancel and updates itself (states piece row 2). | changed |
| P-044 | Remove an extra account | Settings: Trash icon on row hover (states piece row 1), also in the row's context menu; dialog "Remove account". | drawn |
| P-045 | Account folder errors | Settings: States piece: .risk line "Eight accounts is the most. Remove one first." | drawn |
| P-046 | Claude Code login state | Settings: One Claude Code row (mark, email · plan, Log out); the two mechanisms for Claude limits are one. | changed |
| P-047 | Connect or disconnect the status line | Settings: No separate status-line row: the status line is connected when the account is logged in and removed with Log out; a failure shows in the row (states piece row 3). | changed |
| P-048 | Log in to Claude Code | Settings: Log in / Log out button on the Claude Code row ("Accounts"; logged-out state in "Engine states" row 3). | drawn |
| P-049 | Check Claude Code again | Settings: The state refreshes itself; the reload icon in "Accounts" checks everything again. | changed |
| P-050 | Status line errors | Settings: Errors show in the row (fail mark, short text, Retry: states piece row 3) instead of three toasts. | changed |
| P-051 | Voice on or off | Settings: Same row as E-146. | drawn |
| P-052 | whisper.cpp install | Settings: Same rows as E-147. | drawn |
| P-053 | Voice model choice | Settings: Same control as E-149. | drawn |
| P-054 | Voice model download | Settings: Same rows as E-148. | drawn |
| P-055 | Voice language | Settings: Same control as E-150. | drawn |
| P-056 | Voice refresh | Settings: Same as E-151. | changed |
| P-057 | Push to talk and tap mode | Settings: Right ⌥: hold after 150 ms, tap within 250 ms, 120 s at most; the row "Hold right ⌥ to talk" names it. | behaviour |
| P-058 | Voice pill in the status bar | Files-Palette: piece "Voice: listening": floating pill (no status bar) | changed |
| P-059 | Where dictated text goes | Focused field, else the active terminal or chat; never Enter | behaviour |
| P-060 | Voice messages | Files-Palette: piece "Voice messages": four toasts, two with a fix button | changed |
| P-061 | Remote access switch | Settings-Remote: Window "Remote": Remote access, switch, with the one .risk sentence. | drawn |
| P-062 | Companion not installed | Settings-Remote: E-spec 3.4: remote is part of the engine, nothing to install. | removed |
| P-063 | Remote start error | Settings-Remote: Piece "Remote row states" row 1: fail mark, "Port 7423 is in use", Retry (names the port, not playdown-remote). | drawn |
| P-064 | Companion stopped | Settings-Remote: E-spec 3.4: no child process that can stop alone. | removed |
| P-065 | Companion version and update | Settings-Remote: E-spec 3.4: remote updates with the app. | removed |
| P-066 | HTTPS via Tailscale switch | Settings-Remote: Window "Remote": HTTPS via Tailscale, switch; dialog "HTTPS, first time". | drawn |
| P-067 | HTTPS states | Settings-Remote: Ready: address + copy icon (window); setting up and error with Retry (piece "Remote row states" rows 2, 3). | drawn |
| P-068 | One-time link and QR | Settings-Remote: "One-time link" row with copy and QR icons (window); piece "One-time link": a picture QR and the address. Tailscale only, no Wi-Fi tab, no collapsible. | changed |
| P-069 | Companion arguments | Settings-Remote: E-spec 3.4: no companion arguments; the Telegram token has its own field. | removed |
| P-070 | Connected companions list | Settings-Remote: E-spec R3: no connected companions list. | removed |
| P-071 | Bridge socket line | Settings-Remote: E-spec R3: no bridge socket line. | removed |
| P-072 | Telegram has no UI of its own | Settings-Remote: Window "Remote": Telegram, token as dots, Test, switch; empty, test sent and token refused in piece "Remote row states". | drawn |
| P-073 | Pair a device button | Settings-Remote: Window "Remote": "Pair…" on the Devices row. | drawn |
| P-074 | Pairing dialog | Settings-Remote: Dialog "Pair a device" (pieces "Pair, app", "Pair, browser"); Done closes the dialog but pairing stays open until the time runs out, and a request opens the approve dialog wherever the user is. | changed |
| P-075 | Pairing way one in a browser | Settings-Remote: Piece "Pair, browser": QR, 6-digit code, address with copy. | drawn |
| P-076 | Pairing way two in the Playdown app | Settings-Remote: Piece "Pair, app": QR, code, the Tailscale address; no Wi-Fi addresses. | drawn |
| P-077 | Pairing timer | Settings-Remote: Timer icon and "4:32" at the bottom left of the pair dialog. | drawn |
| P-078 | Approve a device | Settings-Remote: Dialog "Approve a device": "Let this device in?", Pixel phone · Android, 129 724, Deny / Approve. | drawn |
| P-079 | Access on approval | Settings-Remote: Dialog "Approve a device": segmented Everything / Look only. | drawn |
| P-080 | Pairing request outcomes | Settings-Remote: Pieces "Approved", "Denied", "Device limit" (12 devices). | drawn |
| P-081 | Pairing closed | Settings-Remote: Piece "Expired": "Pairing closed", "No device asked within 5 minutes.", Done / Open again. | drawn |
| P-082 | Paired devices list | Settings-Remote: Window "Remote": Devices list, glyph phone / tablet / globe, name, last seen; platform and link in the tooltip (piece "Device row, hover and rename"). | drawn |
| P-083 | Change device access | Settings-Remote: Window "Remote": segmented Everything / Look only on each device row. | drawn |
| P-084 | Rename a device | Settings-Remote: Piece "Device row, hover and rename": pencil on hover; the name becomes a field (48 characters). | drawn |
| P-085 | Remove a device | Settings-Remote: Piece "Device row, hover and rename": trash on hover; dialog "Remove a device". | drawn |
| P-086 | Device list not saved warning | Settings-Remote: Piece "Devices not saved": toast with Retry. | drawn |
| P-087 | Terminal in use elsewhere | Layout-Dock: cover "In use on Pixel phone", Take Back Here | drawn |
| P-088 | Changes made from a device | Settings-Remote: What a device does is named once in a toast (piece "Device did something": "Pixel phone opened tide-api"); proposal, see decisions. | changed |
| P-089 | Uploads from a device | Settings-Remote: Uploads from a device (8 MB each, kept 3 days) have no desktop UI. | behaviour |
| P-090 | Plan limits on a device | Settings-Remote: Plan limits are read for a device without desktop UI. | behaviour |
| P-091 | Keep awake control | Settings: Same as S-233. | changed |
| P-092 | Keep awake menu | Settings: Same menu as S-234. | drawn |
| P-093 | Keep awake while agents are working | Settings: "While agents work" holds 5 more minutes after the last agent; the tooltip then reads "Awake while agents work". | behaviour |
| P-094 | Keep the screen on too | Settings: Piece "Keep awake menu": "Keep screen on" with its own check. | drawn |
| P-095 | Keep awake quick toggle | Settings: Same as S-235. | behaviour |
| P-096 | Keep awake errors | Meters: Piece "Keep awake failed": toast with Retry. | drawn |
| P-097 | Notification Agent needs input | System-Dialogs: piece "Notification, needs you" | drawn |
| P-098 | Notification Agent finished | System-Dialogs: piece "Notification, finished" | drawn |
| P-099 | Notification Command failed | System-Dialogs: piece "Notification, command failed" | drawn |
| P-100 | Notification Command finished | System-Dialogs: piece "Notification, command finished" | drawn |
| P-101 | CPU and RAM status chip | Meters: No status bar: with "Meters in the sidebar" on, the Meters icon in the sidebar foot becomes two small rings (CPU, memory), amber or red when Busy or Critical; numbers in the tooltip; a click opens Meters (piece "Meters in the sidebar"). | changed |
| P-102 | Agent counts status chip | Sessions: marks per row instead of a count chip; Go > Next Session That Needs You | changed |
| P-103 | Theme status button | Settings: No status bar and no theme button: Theme is the segmented control in "General". | changed |
| P-104 | Zoom status value | Settings: No status bar value: Zoom is the row in "General". | changed |
| P-105 | Meters view | Meters: Tab page "Meters" in the main window; it reads only while the tab is visible. | drawn |
| P-106 | CPU gauge | Meters: CPU ring: 23%, "10 cores"; Busy from 70% and Critical from 90% recolour the arc and add a mark. | drawn |
| P-107 | Memory gauge | Meters: Memory ring: 78%, "25.0 of 32 GB", amber arc and the mark Busy (macOS pressure). | drawn |
| P-108 | CPU sparkline | Meters: Line "CPU, 2 minutes" at the top right, with the hover value "92% 14:32:10". | drawn |
| P-109 | Top processes | Meters: "Top processes" is always open (not folded): 10 rows, name, app, CPU, memory; sort by a click on the CPU or Memory header (arrow on CPU). | changed |
| P-110 | End a process | Meters: Word button "Quit" on row hover (row node), also in the row's context menu; dialog "Quit a process". | drawn |
| P-111 | Force quit a process | Meters: "Force quit" in the dialog "Quit a process" and in the toast "Process would not quit". | drawn |
| P-112 | Process errors | Meters: Piece "Process would not quit": toast; the second error text uses the same toast. | drawn |
| P-113 | Accounts header | Meters: "Accounts" with the icons Refresh and Manage accounts (opens Settings, Accounts). | drawn |
| P-114 | Accounts empty and loading | Meters: Piece "No accounts": "No account connected." + Connect…; loading = the turning ring (piece "Account states" row 2). | drawn |
| P-115 | Account card | Meters: An account is a plain block: name, email · plan, a mark. The nine badges become four marks (check live, ring reading or waiting, amber disc log in / setup / Keychain, dashed ring stale or not available), names in tooltips: piece "Account states". | changed |
| P-116 | Limit bars | Meters: Bars "5-hour" and "Weekly": percent, tick for the time passed, "resets in …"; spend and outlook in the bar's tooltip ("May run out about 5 h before the reset"). | drawn |
| P-117 | Account card actions | Meters: "Log in" sits in the account row (Claude Code ~/.claude-work) and the page refreshes itself afterwards; "Open Settings" is the Manage icon. | changed |
| P-118 | Account card footer | Meters: Updated time, credits and source are the tooltip of the account's mark (not drawn open). | changed |
| P-119 | Terminals on the account | Meters: Table "Sessions, 6 hours": name, model, context bar, "Cost, est."; agent terminals are rows too (PR 214 review). | drawn |
| P-120 | Sessions list in Meters | Meters: Table "Sessions, 6 hours", grouped by folder (harbor-shop, tide-api). | drawn |
| P-121 | Limit reached in a session | Meters: Piece "Limit reached": weekly bar at 100% in red, fail mark, and the session row "until Friday 09:00". | drawn |
| P-122 | Agent setup tab | Agent-Setup: Tab page; opened from the palette and the Go menu; no beta badge in the tab. | changed |
| P-123 | Agent setup scope | Agent-Setup: Toolbar: segmented Global / harbor-shop (the project). | drawn |
| P-124 | Agent setup refresh | Agent-Setup: Toolbar right: reload icon (Refresh). | drawn |
| P-125 | Agent setup read error | Agent-Setup: Piece "Read error": fail mark, "~/.codex/skills could not be read.", Retry. | drawn |
| P-126 | Agent setup kinds | Agent-Setup: Toolbar: segmented Skills 13 / Rules 4 / Subagents 3; subagents are read-only (no cell buttons). | drawn |
| P-127 | Agent setup empty lists | Agent-Setup: Piece "No rules": "No rules yet." + Add a rule; skills and subagents use the same line. | drawn |
| P-128 | Show all agents checkbox | Agent-Setup: Eye icon "Show all agents" in the toolbar (on), only shown when some agents are absent. | changed |
| P-129 | Notes and one-click fix | Agent-Setup: Piece "Rules": "CLAUDE.md does not load AGENTS.md." + button "Add the line". | drawn |
| P-130 | Also read by the agents list | Agent-Setup: Piece "Rules": "Also read", ~/.claude/CLAUDE.md and ~/.codex/AGENTS.md with Open and Reveal icons. | drawn |
| P-131 | Matrix legend | Agent-Setup: No legend: check = reads it, empty = does not, amber not-equal sign = a different copy, "?" = not known; each cell has a tooltip (drawn: "Codex reads a different copy"). | changed |
| P-132 | Agent matrix | Agent-Setup: Table item x agent (Claude Code, Codex, OpenCode, Copilot CLI, Antigravity); lock in the Antigravity column of piece "Rules". | drawn |
| P-133 | Matrix cell click | Agent-Setup: Every cell is a button: a click adds or removes through the change plan (dialog "Change plan"). | behaviour |
| P-134 | Matrix row details | Agent-Setup: Row "commit-style" opened: places with the agents that read them, source and size, Open, Reveal, preview of SKILL.md. | drawn |
| P-135 | Compare copies | Agent-Setup: Compare icon on the differing place of the opened row; "Compare copies" in piece "Row menu"; opens a diff tab. | drawn |
| P-136 | Keep one copy | Agent-Setup: Piece "Row menu": "Keep one copy…". | drawn |
| P-137 | Edit a rule from its row | Agent-Setup: Piece "Rules": pencil on row hover; "Edit…" in the row menu (disabled for a skill). | drawn |
| P-138 | Give a rule to all agents | Agent-Setup: Piece "Rules": check-circle icon on row hover; "Give to all agents shown…" in the row menu. | drawn |
| P-139 | Delete a rule or skill | Agent-Setup: Piece "Row menu": "Delete…" (red); skills go to the Trash. | drawn |
| P-140 | Update a skill from its repository | Agent-Setup: Piece "Row menu": "Update from its repository…"; what changes is shown in the change plan. | drawn |
| P-141 | Adopt a managed skill | Agent-Setup: Piece "Row menu": "Copy to the shared folder…" (enabled for managed skills). | drawn |
| P-142 | Managed skills group | Agent-Setup: Group "Managed by Claude Code" at the end of the table, with the source word (plugin, claude.ai) after the name. | drawn |
| P-143 | Change plan and confirm | Agent-Setup: Dialog "Change plan": steps, "Read by afterwards", "No longer read by", one .risk line, Cancel / Apply. | drawn |
| P-144 | Blocked change | Agent-Setup: A toast instead of a dialog (piece "Blocked change": "Rules for Antigravity are locked"). | changed |
| P-145 | Unsaved file guard | Agent-Setup: A toast with "Show" instead of a dialog (piece "Unsaved file guard"). | changed |
| P-146 | Files changed meanwhile | Agent-Setup: Piece "Files changed meanwhile": toast; the table is refreshed. | drawn |
| P-147 | Change result toast | Agent-Setup: Piece "Change failed": "Stopped after step 1 of 2" + Details; success uses the same toast with a check. | drawn |
| P-148 | Backups have no UI | Agent-Setup: The last 50 backups are kept; the change plan says "A backup is kept". A restore screen is still open (decisions). | behaviour |
| P-149 | Rule size limits | Agent-Setup: The rule editor shows the size ("412 bytes"); an agent whose limit the text exceeds is switched off under "For" (Antigravity, tooltip names the limit). | changed |
| P-150 | Add a rule | Agent-Setup: Dialog "Rule editor": title, text, "For" with a checkbox per agent, Cancel / Save. | drawn |
| P-151 | Edit a rule | Agent-Setup: Edit uses the same dialog; proposal: the title can be changed (rename). | changed |
| P-152 | Discard guard | Agent-Setup: Dialog "Discard guard": "Discard what you typed?", Keep editing / Discard. | drawn |
| P-153 | Fetch a skills repository | Agent-Setup: Dialog "Install from a repository": address field + Fetch; opened with the download icon in the toolbar. | drawn |
| P-154 | Trust warning | Agent-Setup: Dialog "Install from a repository": .risk line "Skills can run commands. Playdown does not check them." | drawn |
| P-155 | Choose skills to install | Agent-Setup: Dialog "Install from a repository": skills with checkboxes; words "differs from yours", "same as yours" (a skill that cannot be installed is greyed the same way). | drawn |
| P-156 | Read a skill before install | Agent-Setup: Dialog "Install from a repository": eye icon per skill; it opens SKILL.md and the file list in a preview tab. | drawn |
| P-157 | Replace installed copies | Agent-Setup: Dialog "Install from a repository": checkbox "Replace my copy of commit-style". | drawn |
| P-158 | Install skills | Agent-Setup: Dialog "Install from a repository": primary button "Install 3 skills"; Cancel is off while installing. | drawn |
| P-159 | Fetch errors | Agent-Setup: Piece "Fetch error": .risk line under the address ("No repository at this address."); the six texts use this line. | drawn |
| P-160 | Rebind a shortcut | Settings: Window "Shortcuts": actions in plain groups with key caps, a filter field; on hover change, reset, clear (row "Go to anything"); piece "Shortcut recording and clash": "Press keys…", and "⌘B is used by Show sidebar." with Replace. | changed |
| P-161 | Reset all shortcuts | Settings: Window "Shortcuts": quiet button "Reset all"; dialog "Reset shortcuts". | drawn |
| P-162 | Default keys for files and search | Settings: Window "Shortcuts", group Files: ⌘O, ⌘P, ⇧⌘F, ⇧⌘P, ⌘S (the full list is on Ref-Shortcuts). | drawn |
| P-163 | Default keys for view and tabs | Settings: Window "Shortcuts", groups View and Tabs: ⌘B, ⌘E, ⌘\, ⌘W, ⌃Tab (the rest is below the cut; full list on Ref-Shortcuts). | drawn |
| P-164 | Default keys for zoom, JSON, annotate | Settings: Window "Shortcuts", group View: Zoom in ⌘= (the rest is below the cut). | drawn |
| P-165 | Default keys for the terminal | Settings: Window "Shortcuts", group Terminal: ⌘T, ⌃` (the rest is below the cut). | drawn |
| P-166 | Actions without a default key | Settings: Window "Shortcuts": "Voice input" with the dashed key cap "Set". | drawn |
| P-167 | Remembered layout without a setting | Settings: Window size, panel sizes and tab layout are remembered by the desktop; there is no setting. | behaviour |
| P-168 | Close a window | System-Dialogs: piece "Close a window" | drawn |
| P-169 | Quit | System-Dialogs: piece "Quit while sessions work": Cancel, Keep Running, Stop and Quit | drawn |
| N-001 | Engine starts by itself | System-Engine: pieces "Starting" and "Did not start" (reason, Try Again) | drawn |
| N-002 | Engine status | Settings: Window "Engine" row 1: mark Running, 1.0.3 · 212 MB · 7 sessions, Stop; stopped state in piece "Engine states" (dashed mark, Start). | drawn |
| N-003 | Engine mode switch | Settings: Window "Engine": Keep running after quit, switch. | drawn |
| N-004 | Start at login switch | Settings: Window "Engine": Start at login, switch. | drawn |
| N-005 | Turning Engine mode off | System-Dialogs: piece "Background running off" | drawn |
| N-006 | Menu bar icon | System-Engine: piece "Menu bar, running in the background": Open Playdown, Stop Engine… | drawn |
| N-007 | Engine is busy when stopping | Settings: Dialog "Stop engine": "3 sessions are working and will stop." | drawn |
| N-008 | Quit confirmation | System-Dialogs: piece "Quit while sessions work": names the busy sessions; three choices | drawn |
| N-009 | Unsaved files at quit | System-Dialogs: piece "Quit with unsaved files", shown first | drawn |
| N-010 | Closing one window keeps sessions | System-Dialogs: piece "Close a window": sessions keep running | drawn |
| N-011 | Quit in Engine mode | System-Engine: piece "Quit, background running on": no question | drawn |
| N-012 | Disconnected state | System-Engine: piece "Connection lost: content stays": dashed marks, foot mark, "Waiting for connection" | drawn |
| N-013 | Engine crashed | System-Engine: piece "Engine crashed and came back": Resume 3 Chats; lost terminals named | drawn |
| N-014 | Engine needs a restart | System-Engine: piece "Engine too old for this app": "3 sessions will stop.", Later | drawn |
| N-015 | Older engine | System-Engine: piece "Older engine: still used": foot mark with tooltip; missing features are hidden | drawn |
| N-016 | Folder access refused | System-Engine: piece "Folder access refused": names notes-site, Open System Settings | drawn |
| N-017 | Disk full notice | System-Engine: piece "Disk full" | drawn |
| N-018 | History not available mark | Sessions-History: greyed row "The transcript is no longer on this Mac" | drawn |
| N-019 | Engine data damaged or too new | System-Engine: pieces "Engine data damaged" and "Engine data from a newer version" | drawn |
| N-020 | Browser and phone access unavailable | Settings-Remote: Piece "No Tailscale": "Tailscale is not running." + Open Tailscale instead of the rows. | drawn |
| N-021 | Session Detail screen | Sessions: piece "Details": popover; rows without data are left out | drawn |
| N-022 | Current CPU and RAM split | Sessions: piece "Details": rows claude and its tools with CPU and memory | drawn |
| N-023 | Top 5 processes of the session | Sessions: piece "Details": five processes | drawn |
| N-024 | CPU and RAM graphs | Sessions: piece "Details": graph with 1h / 24h / 7d, Average and Peak | drawn |
| N-025 | Gaps in graphs | Meters: Same graph: the lines stop where the Mac slept (moon glyph on the axis), no joining line. | drawn |
| N-026 | Whole-computer graphs | Meters: Graph under the rings: segmented CPU / Memory and 1h / 24h / 7d; lines System, Agents, Engine, Playdown named at their ends. | drawn |
| N-027 | SSH session message | Sessions: piece "Details, session on a server": "No CPU or memory for server sessions yet" | drawn |
| N-028 | Clear CPU and RAM history | Settings: Window "Engine": Usage history, 7 days · 14 MB, Clear; dialog "Clear usage history". | drawn |
| N-029 | Sessions survive an engine restart | System-Engine: piece "Engine crashed and came back" | drawn |
| N-030 | Workspaces separate from windows | Main: folders are groups in one sidebar; a window may hold several | changed |
| N-031 | Idle Claude stopped | Chat-Rows: An idle Claude process is stopped without any visible state; the next message resumes. | behaviour |
| N-032 | Show more on cut content | Chat-Rows: No "Show more" (tablet): output, diff and step boxes scroll inside (Chat-Tools "Bash, open"); a cut turn says "Show 42 earlier steps" ("Earlier steps"). | changed |
| N-033 | Older turns loaded on demand | Chat-Rows: Older turns are asked for page by page at the top of the list: "Older turns loading". | behaviour |
| N-034 | Dangerous modes always marked | Chat-Composer: "Mode": the Bypass permissions row is red; "Bypass permissions": red icon and box line. | drawn |
| N-035 | Two owners of settings | Settings: Rows owned by the engine (agent command, accounts, remote, engine, keep awake) change live while the window is open; they look the same as desktop rows. | behaviour |
| N-036 | Telegram as a real setting | Settings-Remote: Same row as P-072. | drawn |
| N-037 | Keep awake is remembered | Settings: The choice is an engine setting: after a restart the same item is checked. | behaviour |
| N-038 | First start copies the old app | System-Engine: piece "First start": "Theme, layout, shortcuts and notes came over from the old app" | drawn |
| N-039 | Engine update waits | Settings: Dialog "Restart to update" names the working sessions; "Later" waits until none is working. | drawn |
| N-040 | Claude Code check | Settings: Window "Engine": Claude Code, mark, 2.4.1; piece "Engine states": not found + Install, logged out + Log in, untested version with the amber mark. | drawn |
| N-041 | Everything by keyboard | Ref-Shortcuts: line under the title: all commands work from the keyboard; table Changed or new lists every key that differs from the old app | drawn |
| N-042 | Engine shell commands | Engine shell commands (start, stop, status, logs, pair, devices, update) are terminal only | behaviour |
| N-043 | Computers page | Settings-Computers: pieces "Standalone", "Computers, on the Master", "On a Member" | drawn |
| N-044 | Add a computer via SSH | Settings-Computers: pieces "Add over SSH" and "Adding" | drawn |
| N-045 | Invite and join a group | Settings-Computers: pieces "Invite", "Join a group" (warning), "Master approves" | drawn |
| N-046 | Computer states | Settings-Computers: piece "Computers, on the Master": lab-linux Update, old-nuc "seen 2 h ago" | drawn |
| N-047 | Rights per computer | Settings-Computers: "Members see each other" switch, "Look only", "Remove, leave" | drawn |
| N-048 | Sessions grouped by computer | Settings-Computers: piece "Sessions by computer" | drawn |
| N-049 | Wi-Fi and LAN access removed | Settings-Remote: Spec ch.1: no Wi-Fi or LAN tab, address, badge, warning or setting. | removed |
| N-050 | Browser access without Tailscale removed | Settings-Remote: E-spec 4.3: Tailscale is always required. | removed |
| N-051 | Separate playdown-remote program removed | Settings-Remote: E-spec 3.4: no install, restart, version, update or arguments rows. | removed |
| N-052 | Third-party companions removed | Settings-Remote: E-spec R3: no "Connected" list, no bridge socket line. | removed |
| N-053 | SSH servers panel removed later | Servers are drawn now (Sessions-Sources); Computers replace them later (Settings-Computers) | behaviour |
| N-054 | No chat cache on disk | Chat-Rows: Spec ch.7: no chat cache on disk. Nothing to draw. | removed |
| N-055 | Notifications only while the desktop is open | Notifications only while the desktop is open (D-23) | behaviour |
| N-056 | Linux and Windows stay on Tauri | Linux and Windows stay on the old app for now | behaviour |
| N-057 | Which Tauri features are dropped is open | Open in the spec (R7) | behaviour |
