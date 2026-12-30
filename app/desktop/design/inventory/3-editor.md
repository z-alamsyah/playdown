# 3. Editor, preview, diff, annotations, outline, voice input

Source: Playdown Tauri desktop v0.41.1 snapshot (`tauri-src`). Read from code, never run. Paths are relative to `src/lib/` unless they start with `src/`, `src-tauri/` or `server/`. `components/` is written `c/`.

Marks: **[lib]** = behaviour of a CodeMirror package default (labels checked in the published packages at the locked versions, not in Playdown code). **[unsure]** = inferred, needs a run to confirm.

Shortcuts shown are the macOS defaults. App-level ones can be rebound in Settings > Shortcuts; elsewhere ⌘ is Ctrl.

## 1. Editor groups, splits and layout

| ID | Feature | Where / how reached | States and details | Source |
|---|---|---|---|---|
| E-001 | Editor group | Main area; one or more groups | Each group has its own tab strip, action buttons, pane, and one view mode (`edit` / `preview`) shared by all its tabs. Any press in a group makes it active; the active header has an accent style | c/EditorGroup.svelte:75-79; types.ts:73; src/app.css:1046 |
| E-002 | Empty group | No tab in the group while the layout is shown | Text "No file open" and "⌘P search files" (label hard-coded, ignores rebinding) | c/EditorGroup.svelte:154-159 |
| E-003 | Start page instead of editor | No folder and no tab open | Logo, "Playdown", "Lightweight markdown editor & viewer", "Open Folder", hints, up to 5 Recent folders (owned by the shell inventory) | src/App.svelte:64-66,433-459 |
| E-004 | Terminal takes the whole main area | Terminal open and no tab in any group | Editor area is removed; opening a file brings it back | src/App.svelte:67-72,431 |
| E-005 | Split right (button) | Rightmost button in group header, title "Split right (⌘\)" | Disabled when the group has no tab. New group shows the active file in the same view mode and becomes active; the old group switches to a neighbouring tab if it has one, so the same file is shown twice only when it was the only tab | c/EditorGroup.svelte:115-120; stores/groups.svelte.ts:749-764 |
| E-006 | Split right (shortcut) | ⌘\, palette "Split right" | Splits the terminal instead when the terminal was used last or fills the area; key repeat ignored | src/App.svelte:223-226,378 |
| E-007 | Split by dragging a tab | Drag a tab over any pane | Outer 22% of an edge = left / right / top / bottom split; middle = move into that group. Overlay previews the half (or full pane). Splits nest without a limit. Dragging a group's only tab to its own edge does nothing | c/EditorGroup.svelte:26-53,161-163; stores/groups.svelte.ts:712-741 |
| E-008 | Drag ghost | While dragging a tab | Drag starts after 5 px; a ghost with the tab name follows the pointer; the close button never starts a drag | actions/dnd.ts:4,26,40; src/App.svelte:412-416 |
| E-009 | Move tab to another group | Drop in the centre of another pane | Goes to the end; if already open there, that tab is activated and the dragged one goes away | stores/groups.svelte.ts:695-708 |
| E-010 | Resize splits | Drag the divider (aria "Resize panes") | Row or column; each side keeps at least 12% of the pair. No double-click reset, no keyboard way | c/Layout.svelte:15-42,57-61 |
| E-011 | Focus next / previous group | ⌘⌥→ / ⌘⌥←, palette | Wraps around; in the terminal it moves between terminal panes. Changes the active group only, does not move keyboard focus into the editor | src/App.svelte:231-236; stores/groups.svelte.ts:426-432 |
| E-012 | Group closes by itself | Last tab closed or dragged out | Group is removed when another exists and the split collapses; the first remaining group becomes active. No "close group" / "unsplit editor" command | stores/groups.svelte.ts:566-580,655-663 |
| E-013 | Focus editor from terminal | ⌘J "Focus terminal / editor" | From the terminal, focuses the active group's editor. Nothing happens if that group shows a preview, image or diff | src/App.svelte:248-255; stores/groups.svelte.ts:384-387 |
| E-014 | Layout is not restored | App start | "Every launch begins on the start page": tabs, splits and view modes of the last run are not reopened | src/App.svelte:82-84 |

## 2. Tabs

| ID | Feature | Where / how reached | States and details | Source |
|---|---|---|---|---|
| E-015 | Tab strip | Top of each group | Horizontal scroll, tab max width 200 px with ellipsis; tooltip is the full path | c/TabBar.svelte:29-42; src/app.css:452-474 |
| E-016 | Tab visual states | Tab | Normal; `active` (front tab of a group, bold); `current` (front tab of the active group, solid accent fill) | c/TabBar.svelte:33-34; src/app.css:1052-1065 |
| E-017 | Duplicate-name hint | Two tabs in one group with the same name | Parent folder name shown after the tab name | c/TabBar.svelte:19-25,44 |
| E-018 | Unsaved dot | Tab, also left side of the status bar | "●", title "Unsaved changes" (tab) / "Unsaved" (status bar) | c/TabBar.svelte:45-47; c/StatusBar.svelte:102 |
| E-019 | Close one tab | × (title "Close (⌘W)"), ⌘W, tab menu "Close" | Never asks. An unsaved buffer stays in memory out of sight; opening the file again shows the edits | stores/groups.svelte.ts:566-580,668-674 |
| E-020 | Close others | Tab menu "Close Others", ⌘⌥W, palette "Close other tabs" | Keeps the chosen tab and every unsaved one, without a message | stores/groups.svelte.ts:643-653 |
| E-021 | Close all | Tab menu "Close All", ⌘⇧W, palette "Close all tabs" | This group only; keeps unsaved tabs, without a message | stores/groups.svelte.ts:628-641 |
| E-022 | Tab context menu | Right-click a tab | Exactly: Close, Close Others, separator, Close All. No copy path, reveal, split, rename or pin | c/TabBar.svelte:9-17 |
| E-023 | Next / previous tab | ⌃Tab / ⌃⇧Tab, palette | Wraps, in tab order (not recent-use order) | stores/groups.svelte.ts:410-419 |
| E-024 | Select tab by number | ⌘1 to ⌘9 | Position in the active group; ⌘9 is the ninth tab, not the last. Not rebindable and not in the palette | src/App.svelte:362-367 |
| E-025 | Reorder tabs | Drop a tab on the centre of its own pane | Only effect is moving it to the end. The tab strip has no drop position, though the store accepts one and the README says "drag tabs to reorder" | stores/groups.svelte.ts:685-692,719; README.md:89 |
| E-026 | Open file: reuse | Any open action | An already open file in the target group is just activated; the same file can be open in several groups, sharing one buffer | stores/groups.svelte.ts:230-248 |
| E-027 | File entry points | Tree click, Quick Open, global search (jumps to the line), path clicked in chat (jumps to the line, keyboard stays in the chat), Skills picker, Agent setup, link in HTML preview, new file, OS drop outside the sidebar | Tree, chat and new-file paths can show an error toast ("Couldn't open {name}: {error}" from the tree). Quick Open and Skills picker ignore the failure; an OS drop only logs it | c/FileTree.svelte:127-129; c/QuickOpen.svelte:52; c/GlobalSearch.svelte:89-96; claude-ui/links.ts:161; src/App.svelte:147-151 |
| E-028 | Custom tab label | Skills picker | A skill's file is labelled `{skill}/SKILL.md` | c/SkillsPicker.svelte:65-66 |
| E-029 | Tabs follow rename / delete / close | Explorer actions | Rename keeps tab, buffer and unsaved text. Delete closes tabs under the path. Closing a folder with unsaved files asks "Close the folder? Unsaved changes will be lost." | stores/groups.svelte.ts:583-626; fileActions.ts:130-145 |
| E-030 | Agent setup tab | Sidebar rail icon, palette | Virtual tab "Agent setup", one at most across groups; no path or counts in the status bar (content in another inventory) | stores/groups.svelte.ts:320-331; c/StatusBar.svelte:82-83 |
| E-031 | Titlebar file name | Window title area | "Playdown" then "— {active tab name}" | src/App.svelte:474-480 |

## 3. File kinds, opening and saving

| ID | Feature | Where / how reached | States and details | Source |
|---|---|---|---|---|
| E-032 | Markdown | `.md .markdown .mdx .mdown` | Opens in preview; editor and preview available | fileKind.ts:7,36; stores/groups.svelte.ts:245-247 |
| E-033 | HTML | `.html .htm` | On macOS and stored locally: opens in preview. On a server or another OS: editor only, coloured as code | fileKind.ts:25-38 |
| E-034 | JSON | `.json` only | Editor with JSON colours, format, minify. `.jsonc`, `.json5` etc. are plain text | fileKind.ts:18 |
| E-035 | Images | `png jpg jpeg gif webp svg bmp ico avif` | Image pane only. An SVG cannot be viewed or edited as source | fileKind.ts:6; c/EditorGroup.svelte:134-135 |
| E-036 | Code | ts tsx js jsx mjs cjs go rs py rb java kt kts swift c h cc cpp hpp cs php sh bash zsh yml yaml toml xml html htm css scss less sql vue svelte lua zig dart ex exs erl hs scala clj r pl proto graphql gql tf nix cmake gradle bat ps1 dockerfile; also Dockerfile, Makefile, CMakeLists.txt | Highlighting only; no diagnostics or completion setup. Files with no matching grammar stay uncoloured | fileKind.ts:10-12; editor/setup.ts:152-167 |
| E-037 | Everything else | Other extensions | Opened as plain text | fileKind.ts:21 |
| E-038 | Binary / not UTF-8 | Opening such a file | Local: read fails, system error text. Server: "Not a text file." No "open anyway", encoding choice or external-app offer | src-tauri/src/lib.rs:324-326; src-tauri/src/server_fs.rs:713 |
| E-039 | Size limits when opening text | Any file | Local: none. Server: 10 MB, "{name} is too large to open here (over 10 MB)." A path clicked in chat opens by itself only up to 2 MB and if its first 8 KB is text | server/src/files.rs:40,312-332; src-tauri/src/lib.rs:273-298 |
| E-040 | Opening state | While a file loads | None: the tab appears once the content has arrived, also for a slow server file | stores/groups.svelte.ts:242-244 |
| E-041 | Save | ⌘S, palette "Save file" | Manual only, no autosave. Works from preview too. No success message, the dot disappears. Saves of one file queue; text typed during a save stays unsaved | stores/groups.svelte.ts:98-144; editor/setup.ts:90-99 |
| E-042 | Save failed | After save | Toast for 4 s: "Couldn't save {name}: {error}"; file stays unsaved. Server file over 10 MB: "files over 10 MB can't be saved to a server from here" | stores/groups.svelte.ts:119-122; tauri/fs.ts:104-124 |
| E-043 | Save conflict (server files only) | File changed or deleted on the server since opened | System dialog "Save": "{name} was changed on the server since you opened it." (or "was deleted"), then an explanation. Buttons: "Replace", "Use the server's", "Compare first" | stores/groups.svelte.ts:123-138; server/src/files.rs:367-377 |
| E-044 | Compare first | Third button of the conflict dialog | Opens a diff tab "{name} (your changes)"; edits stay unsaved; save again to decide | stores/groups.svelte.ts:137,309-311 |
| E-045 | Local file changed on disk, no edits | Agent or other app writes it | Reloaded silently in place, no marker. Only for changes the folder watcher reports, so files outside the open folder are not refreshed | src/App.svelte:156-173; stores/groups.svelte.ts:150-173 |
| E-046 | Local file changed on disk, with edits | Same | Edits kept, no notice. The next save overwrites the disk version; local writes have no version check | stores/groups.svelte.ts:152; src-tauri/src/lib.rs:329-331 |
| E-047 | File deleted on disk | Outside the app | Tab stays with its old text and no marker | stores/groups.svelte.ts:157-159 |
| E-048 | Unsaved work at quit | Window close / app quit | No prompt found: no close or before-unload handler in the frontend or backend. Only folder close and update restart ("Unsaved changes will be lost.") warn | src-tauri/src/lib.rs:1004; stores/appUpdate.svelte.ts:53-65 |
| E-049 | Status bar for the open file | Bottom left / right | Relative path (tooltip full path), unsaved dot, "{n}w · {n}c · {n}L" for words, characters, lines. Images and diffs show "0w · 0c · 0L". No cursor position, language, encoding or line ending | c/StatusBar.svelte:82-109 |

## 4. Text editor

| ID | Feature | Where / how reached | States and details | Source |
|---|---|---|---|---|
| E-050 | Editor basics | Edit mode, or any file without a preview | Line numbers, active line and its number highlighted, fold gutter, bracket matching, indent on input, undo/redo, wrapping always on (no setting), 14 px mono, line height 1.6 | editor/setup.ts:51-57,101-131 |
| E-051 | Selection | Editor | Drawn selection and rectangular selection are loaded, but multiple selections are not enabled, so column selection and "select next occurrence" probably keep one range **[unsure]** | editor/setup.ts:108-109 |
| E-052 | Markdown editing | Markdown files | Markdown grammar; fenced code coloured by language once the grammar pack has loaded. List continuation on Enter comes from the markdown package **[lib]** | editor/setup.ts:80-82,136-150 |
| E-053 | Frontmatter in editor | Markdown starting with `---` | Block tinted with a left border; folds as one from its first line | editor/frontmatter.ts:12-65; src/app.css:523 |
| E-054 | Folding | Fold gutter, keys **[lib]** | Markdown, JSON and grammars that support it | editor/setup.ts:106,125 |
| E-055 | Editor themes | Follow the app theme | Three GitHub palettes: Dark, Dimmed, Light; switched live, without losing the editor | editor/setup.ts:38-44; c/EditorPane.svelte:63-69 |
| E-056 | Find / replace panel | ⌘F (no palette command); works from outside the editor | Docked at the top of the editor. **[lib]** fields "Find", "Replace"; buttons "next", "previous", "all", "replace", "replace all", ×; checkboxes "match case", "regexp", "by word". No match counter. Find and replace always shown together | src/App.svelte:354-360; editor/setup.ts:118; stores/groups.svelte.ts:367-381 |
| E-057 | Find keys | Editor **[lib]** | F3 / ⇧F3 next / previous, Enter / ⇧Enter in the field, Esc closes, ⌘⇧L select all matches, ⌘D next occurrence. ⌘G and ⌘⇧G for next / previous are removed | editor/setup.ts:120-127 |
| E-058 | Go to line | ⌘G, palette "Go to line" | **[lib]** panel "Go to line" with "go"; takes a line, +/- offset, %, and `:column`. Does nothing when the group's mode is preview | stores/groups.svelte.ts:390-398 |
| E-059 | Editing keys | Editor **[lib]** | ⌘/ comment, ⌥↑/↓ move line, ⇧⌥↑/↓ copy line, ⌘⇧K delete line, ⌘Enter blank line, ⌘[ ⌘] indent, Tab / ⇧Tab indent, ⌘I select parent, ⌃L select line, ⌘⇧\ matching bracket, ⌘U undo selection, ⌘Z / ⌘⇧Z | editor/setup.ts:120-127 |
| E-060 | Format JSON | ⇧⌥F, palette "Format JSON" | Two-space indent, undoable. Toasts (2 s): "JSON formatted ✓" or "Already formatted". No button. Nothing happens on other file kinds | stores/groups.svelte.ts:265-281,351-353 |
| E-061 | Minify JSON | ⌘⇧M, palette "Minify JSON" | One line; same toasts, so minify also says "JSON formatted ✓" | stores/groups.svelte.ts:356-358,280 |
| E-062 | Invalid JSON | Format or minify | Toast "Invalid JSON (line N): {message}"; cursor jumps there and centres. The position is often missing in the macOS web view, then no line and no jump | stores/groups.svelte.ts:281-298 |
| E-063 | Sort keys option | Settings > General > JSON, "Sort keys on format / minify": On / Off | Default Off; sorts deeply, arrays keep their order | c/Settings.svelte:1310-1320; stores/groups.svelte.ts:25-35 |
| E-064 | Git change marks | Thin gutter by the text | Green bar added, blue bar modified, red triangle deleted, compared with HEAD and the unsaved text; recomputed 300 ms after typing. Only local files inside an open git folder and tracked; otherwise no gutter | editor/gitGutter.ts:20-48,69-97; c/EditorPane.svelte:37-60; src/app.css:2601-2625 |
| E-065 | Click a git mark | Press in that gutter | Opens the "{name} (HEAD)" diff tab. A press anywhere in the gutter does it, also on lines without a mark. No inline peek, no revert | editor/gitGutter.ts:87-92 |
| E-066 | Baseline after commit | Commit while open | Marks refresh when `.git` in the open folder changes; in a worktree only when the file is reopened | c/EditorPane.svelte:46-55; README.md:74 |
| E-067 | Zoom | ⌘= ⌘- ⌘0, trackpad pinch | Whole app, not the document; "{n}%" in the status bar | src/App.svelte:195-200,242-244; c/StatusBar.svelte:120 |
| E-068 | Read-only editor | Only a remote device with view-only access | Text can be selected, not changed; not a desktop state | editor/setup.ts:116-117 |

## 5. Edit / preview and markdown preview

| ID | Feature | Where / how reached | States and details | Source |
|---|---|---|---|---|
| E-069 | Edit / preview toggle | Button in group header (eye in edit, pencil in preview), title "Toggle edit / preview (⌘E)"; ⌘E; palette | Shown only for files with a preview; ⌘E does nothing elsewhere. Two modes only | c/EditorGroup.svelte:96-114; stores/groups.svelte.ts:556-563 |
| E-070 | View mode belongs to the group | Switching tabs | Toggling one file changes all previewable tabs of the group; opening any markdown/HTML file as a new tab sets the group to preview; a file made with "New File…" opens in edit | stores/groups.svelte.ts:247; fileActions.ts:213-217; types.ts:73 |
| E-071 | Side-by-side edit and preview | Split right, then toggle one side | Preview follows typing live through the shared buffer. No one-click action and no scroll sync | stores/groups.svelte.ts:749-764; c/PreviewPane.svelte:19-24 |
| E-072 | Rendered markdown | Preview | GitHub-like style, max width 820 px; headings, lists, tables with horizontal scroll, quotes, code, bare links linked, smart quotes. Raw HTML is shown as text. No footnotes, math, callouts or emoji codes configured | markdown/render.ts:33-53; src/app.css:592-723 |
| E-073 | Code highlighting in preview | Fenced code with a known language | Plain first, re-rendered when the highlighter has loaded. No copy button or language label | markdown/render.ts:8-48; c/PreviewPane.svelte:33-36 |
| E-074 | Task lists | `- [ ]` items | Checkboxes are enabled, but nothing writes a tick to the file, so it is lost on the next render | markdown/render.ts:50; c/PreviewPane.svelte:200-216 |
| E-075 | Links in preview | Click | http(s) opens the system browser. No handler for relative files, `mailto:` or others; what a click then does is **[unsure]**. `#anchors` are left to the web view | c/PreviewPane.svelte:208-216 |
| E-076 | Images in markdown | `![]()` | Source is used unchanged; no rewriting to the document's folder, so relative local images very likely fail **[unsure]** | c/PreviewPane.svelte:201-231; markdown/render.ts |
| E-077 | Frontmatter card | Above the preview | Title "frontmatter", one row per key; lists joined with ", ", objects as JSON. Hidden when absent, not an object, or invalid YAML (no error shown). Read-only; not annotatable and not searched | c/PreviewPane.svelte:26-31,251-263; markdown/render.ts:95-105 |
| E-078 | Mermaid diagrams | ```` ```mermaid ```` block | Loaded on first need; `dark` or `default` theme, redrawn on theme change. No zoom, pan, copy or export; no loading state, source text shows until drawn | c/PreviewPane.svelte:218-230 |
| E-079 | Mermaid errors | Bad diagram, load failure | A load failure is only logged. No error design in Playdown code; what Mermaid itself draws for a syntax error is **[unsure]** | c/PreviewPane.svelte:220-229 |
| E-080 | Mermaid fence variants | `~~~mermaid`, ```` ``` mermaid ````, other casing | Block is prepared but the "has Mermaid" test needs the exact text ```` ```mermaid ````, so alone it stays raw text | markdown/render.ts:77-79,110 |
| E-081 | Find in preview | ⌘F in a markdown preview | Sticky bar: field "Find in preview", counter "{cur}/{total}" or "0", ↑ "Previous (⇧↵)", ↓ "Next (↵)", ✕ "Close (Esc)". Case-insensitive, wraps, stops after about 500 hits, re-applied after re-render | c/PreviewPane.svelte:39-134,235-250 |
| E-082 | Find in preview: limits | Same | No match across formatting (`**bold** word`) or coloured code; no case / whole word / regexp options, no replace | c/PreviewPane.svelte:80-105 |
| E-083 | JSON preview | Not reachable | Code exists for a formatted view and "Invalid JSON — …", but JSON is never previewable, so no user sees it | markdown/render.ts:114-136; fileKind.ts:35-38; c/EditorGroup.svelte:145-147 |
| E-084 | Empty document | Preview of an empty file | Blank pane, no message | c/PreviewPane.svelte:203 |

## 6. HTML preview (macOS, local files)

| ID | Feature | Where / how reached | States and details | Source |
|---|---|---|---|---|
| E-085 | Live page | Open `.html`, or ⌘E | Page runs its scripts in a sandboxed frame on white, without access to the app. Forms and dialogs allowed; popups, camera, microphone and screen capture are not. No toolbar: no reload, address, device width or zoom | c/HtmlPreviewPane.svelte:13-17,251-260 |
| E-086 | Live reload | Typing or a change on disk | Reloads 400 ms after the last change, unsaved text included. Page state is reset, scroll position restored. Only the HTML file triggers it: a changed CSS or JS file does not | c/HtmlPreviewPane.svelte:53-74,141-153 |
| E-087 | Loading state | First load | Blank until the page is up | c/HtmlPreviewPane.svelte:246-261 |
| E-088 | Error state | Cannot open | Message plus button "Open in Browser". Texts: "Only local files can be previewed", "This file is too large to preview" (over 5 MB), "Cannot open {path}: …", "{path} is not a file", "Only .html files can be previewed" | c/HtmlPreviewPane.svelte:246-250; src-tauri/src/html_preview.rs:26,77-103 |
| E-089 | What the page may load | Page resources | Its own folder and below, up to 20 MB each: html htm css js mjs json map svg png jpg jpeg gif webp avif ico bmp woff woff2 ttf otf txt csv md. Others refused silently, e.g. `.env`, video, audio, PDF; `../` refused | src-tauri/src/html_preview.rs:28,196-220,253-282 |
| E-090 | Preview limit | More than 8 open previews | The oldest session is dropped; its next edit then shows the error text "closed" | src-tauri/src/html_preview.rs:24,105-114,129-138 |
| E-091 | Links in the page | Click | Web links go to the system browser; files in the folder open as a tab in the same group; `#` jumps stay in the page. At most one opened per 2 s | c/HtmlPreviewPane.svelte:163-196; src-tauri/html-preview/sdk.js:211-224 |
| E-092 | App shortcuts inside the page | Page has focus | Allowed: view and annotate toggles, Quick Open, palette, search, sidebar, Outline, tab and group moves, zoom, terminal toggle / focus, Settings, Skills, PRs, Meters. Not passed on: ⌘W, ⌘S, split, new terminal, ⌘1-9, ⌘F | c/HtmlPreviewPane.svelte:198-242 |
| E-093 | Find in HTML preview | ⌘F | Not available, no message | stores/groups.svelte.ts:370-372 |
| E-094 | Open in real browser | Tree menu "Open in Browser"; double-click in the tree; error state | Local HTML only. A double-click also opens the tab, since single click does. No button in the preview | fileActions.ts:315-320,342-344; c/FileTree.svelte:131 |

## 7. Image viewer

| ID | Feature | Where / how reached | States and details | Source |
|---|---|---|---|---|
| E-095 | Image view | Open an image | Centred on a checkerboard, scaled down to fit, natural size at most | c/ImagePane.svelte:21-29; src/app.css:286-333 |
| E-096 | Image controls | - | None: no zoom, pan, actual size, background switch, dimensions, file size, copy or save | c/ImagePane.svelte:21-29 |
| E-097 | Image states | Loading / error | "Loading image…"; error text in red. Limits: local 25 MB "Image too large to preview (>25 MB)", server 10 MB. Works for server files | c/ImagePane.svelte:22-28; src-tauri/src/lib.rs:417-419; server/src/files.rs:40 |
| E-098 | Image changed on disk | Agent rewrites it | Not refreshed until the pane is reopened | c/ImagePane.svelte:12-18 |

## 8. Diff and compare

| ID | Feature | Where / how reached | States and details | Source |
|---|---|---|---|---|
| E-099 | Diff against HEAD | Tree menu "Diff vs HEAD" (git folder, local file) or git gutter | Tab "{name} (HEAD)"; header "− {name} @ HEAD" and "+ Working copy". Uses unsaved text when the file is open. No palette command or tab-menu item | fileActions.ts:358-360; stores/groups.svelte.ts:314-316; c/DiffPane.svelte:44-51,107-110 |
| E-100 | Compare two files | Tree menu "Select for Compare" on one, then "Compare with Selected" on another | Tab "{left} ↔ {right}". The marked file has no visible sign and the second item only appears once one is marked; the mark clears after comparing | fileActions.ts:345-362; stores/groups.svelte.ts:303-305 |
| E-101 | Compare your edits | "Compare first" in the save conflict | Header "− {name} as saved now" and "+ Your edits" | c/DiffPane.svelte:46-51 |
| E-102 | Compare from Agent setup | Agent setup table and repo install | Same diff tab for skill files | agentcfg/Matrix.svelte:87; agentcfg/RepoInstall.svelte:164; agentcfg/store.svelte.ts:294 |
| E-103 | Diff layout | Diff tab | Always side by side, one shared scroll, line numbers on both sides, wrapping, read-only, no syntax colours (no language loaded) | c/DiffPane.svelte:112-131; src/app.css:2347-2356 |
| E-104 | Change colours and legend | Header right | Legend "removed", "added", "edited": red, green, amber line with an edge; within edited lines the changed characters are marked | c/DiffPane.svelte:63-102,147-151; src/app.css:2358-2392 |
| E-105 | Collapsed unchanged parts | Runs of 6+ equal lines | 3 lines of context, then **[lib]** "{n} unchanged lines"; click to expand | c/DiffPane.svelte:125 |
| E-106 | Diff loading / error | Diff tab | "Loading diff…"; red error: "Invalid diff reference.", "File is outside the workspace", or git's own text for a file not in HEAD | c/DiffPane.svelte:53-58,133-136,155-156; src-tauri/src/lib.rs:522-538 |
| E-107 | No differences | Identical sides | No message; whole text collapsed | c/DiffPane.svelte:121-132 |
| E-108 | Missing diff tools | - | No next / previous change, change count, inline view, ignore whitespace, swap, revert, accept, stage, or list of changed files | c/DiffPane.svelte:142-158 |
| E-109 | Diff does not update | File changes while open | Read once on open; only a theme change or leaving and returning to the tab rebuilds it | c/DiffPane.svelte:53-137; c/EditorGroup.svelte:137-139 |

## 9. Annotations and sending to the agent

| ID | Feature | Where / how reached | States and details | Source |
|---|---|---|---|---|
| E-110 | Annotate mode switch | Switch "Annotate" in the group header, title "Annotate mode (⌘⇧A)"; ⌘⇧A; palette "Toggle annotate mode" | One state for all groups; switch shown only for previewable files. Turning it on moves the current group to preview. Off after restart | c/EditorGroup.svelte:65-72,83-95; src/App.svelte:210-217; stores/annotations.svelte.ts:28-29 |
| E-111 | Annotations panel | Opens with annotate mode, on the side opposite the sidebar | Title "Annotations" or "Annotations · {n}"; × "Close annotate mode (⌘⇧A)" ends the mode; the panel cannot be open without the mode | c/AnnotationPanel.svelte:72-85; src/App.svelte:422-426,484-492 |
| E-112 | Resize the panel | Drag its inner edge | 200 px to 60% of the window, default 280, remembered | c/AnnotationPanel.svelte:51-69; stores/settings.svelte.ts:87 |
| E-113 | Pick a block (markdown) | Hover, click | Innermost block highlighted on hover; click opens the note prompt; links do not open meanwhile | c/PreviewPane.svelte:136-187 |
| E-114 | Quote exact text | Select text, then click | Quote is the selection (max 300 characters), else the block's text (max 200) | c/PreviewPane.svelte:170-175 |
| E-115 | Pick an element (HTML) | Hover, click | Blue outline on hover. Quote = selection, text, or alt / aria-label / title. Also stores tag, selector and source line. ⌘-click acts as a normal click, so links work. Elements made by scripts get their nearest parent's line | src-tauri/html-preview/sdk.js:30-34,65-79,97-139,192-211; c/HtmlPreviewPane.svelte:94-114 |
| E-116 | Note prompt | Modal after a pick | Title "Annotate line {n}" or "Annotate <{tag}> (line {n})"; quote above; text area "What should change here?"; hint "⌘↵ to submit"; "Cancel" / "Add". Enter = new line. Esc, Cancel or a click outside discards the text without asking. Empty: Add does nothing | c/PreviewPane.svelte:176-186; c/HtmlPreviewPane.svelte:103-113; c/PromptModal.svelte:24-82 |
| E-117 | Marks on annotated places | Preview | Markdown: accent bar at the left, also when annotate mode is off. HTML: dashed amber outline. No number or note text at the spot | c/PreviewPane.svelte:189-198; src/app.css:2190; src-tauri/html-preview/sdk.js:33,156-164 |
| E-118 | Note list | Panel | Active file's notes sorted by line. Card: "L{n}", `<tag>` for HTML (tooltip: selector), quote (2 lines), comment, × "Delete annotation" | c/AnnotationPanel.svelte:101-125 |
| E-119 | Jump to a note | Click a card, or Enter on it | Preview: smooth scroll and 1.2 s flash; editor: cursor at the line. If the markdown block is gone, the nearest one before it | stores/groups.svelte.ts:450-457,499-548 |
| E-120 | Delete a note | × on the card | Immediate, no undo | c/AnnotationPanel.svelte:113-120 |
| E-121 | Edit a note | - | Not possible: delete and add again. No status, reply, severity or manual order | stores/annotations.svelte.ts:55-79 |
| E-122 | Clear a file's notes | Link "clear all for this file" | Dialog "Clear annotations": "Remove all annotations for this file?" | c/AnnotationPanel.svelte:42-49,126 |
| E-123 | Notes in other files | Bottom of the panel | "+{n} other file(s) included in the export"; not clickable, no list of which | c/AnnotationPanel.svelte:128-132 |
| E-124 | Empty states | Panel | No tab: "Open a markdown or HTML file to annotate." No notes: "Click a block or element in the preview to annotate it. Select text first to quote it precisely." (also shown for images, code and diffs) | c/AnnotationPanel.svelte:97-100 |
| E-125 | Copy as prompt | Panel button | Copies notes of all files; label becomes "Copied!" for 1.6 s; notes stay. Disabled without notes | c/AnnotationPanel.svelte:24-30,88-90 |
| E-126 | Send to terminal | Panel button | Opens the terminal if hidden, creates a session if none, pastes into the active session without Enter; an active chat session gets it in its composer. Then deletes the notes of every file at once, without asking or undo. No choice of target, no preview, no confirmation of arrival | c/AnnotationPanel.svelte:32-40; c/TerminalView.svelte:444-453; claude-ui/ClaudeView.svelte:148-155 |
| E-127 | Prompt format | Copy / send | "Apply the following review feedback. For each item, locate the quoted text near the given line and revise it according to the comment."; extra sentence if HTML notes exist; then `## {relative path}` and "1. Line N — "quote"" with the comment below (HTML adds `<tag>` and the selector) | stores/annotations.svelte.ts:82-111 |
| E-128 | Where notes are kept | App data `annotations.json` | Per full path, across restarts and projects; nothing is written to the repo. Save or load errors only logged | stores/annotations.svelte.ts:23-39,113-120 |
| E-129 | Notes after edits, rename, delete | - | Tied to a line number: no re-anchoring when text moves, and a file rename leaves notes under the old path (still exported) | stores/annotations.svelte.ts:4-6; stores/groups.svelte.ts:583-607; README.md:68 |

## 10. Outline

| ID | Feature | Where / how reached | States and details | Source |
|---|---|---|---|---|
| E-130 | Outline section | Sidebar rail icon "Outline of the open document"; ⌘⇧O; palette "Show / hide Outline in the sidebar" | One of four stacked sections (Files, Servers, Meters, Outline), foldable; follows the active tab and live edits | c/Sidebar.svelte:21-40,149; stores/settings.svelte.ts:402-412,594 |
| E-131 | Heading list | Rows "H{level}" plus text | Levels 1-6, indented 12 px per level from the highest used. Only `#` headings; frontmatter and fenced code skipped. No underlined (Setext) headings; inline markup is shown raw | c/Outline.svelte:19-28; markdown/render.ts:145-194 |
| E-132 | Jump to heading | Click | Editor: cursor and focus there; preview: smooth scroll of that pane only | stores/groups.svelte.ts:467-497 |
| E-133 | Outline states | - | "No headings"; "Open a document to see its headings". No current-heading highlight, filter or collapsing | c/Outline.svelte:16-17 |
| E-134 | Outline on other file kinds | Any text file | Not limited to markdown: `# comment` lines in Python, shell or YAML are listed as headings | c/Outline.svelte:5-8; markdown/render.ts:178 |

## 11. Voice input (macOS, beta)

| ID | Feature | Where / how reached | States and details | Source |
|---|---|---|---|---|
| E-135 | Hold to talk | Hold right Option | Microphone opens after 150 ms, so Option + key does not trigger it; release ends the clip | stores/voice.svelte.ts:13-15,156-206 |
| E-136 | Tap to start / stop | Tap right Option, tap again; palette "Voice input (hold to talk, or tap to start / stop)" | Works anywhere in the window except while the window is out of focus | stores/voice.svelte.ts:104-111,185-191 |
| E-137 | Custom shortcut | Settings > Shortcuts, "Voice input", empty by default | Hold (over 250 ms) or tap, same as right Option, which stays active too | stores/voice.svelte.ts:12,143-155; stores/keymap.svelte.ts:133 |
| E-138 | Cancel | Esc; typing another key during a hold; window loses focus | Clip dropped, no message | stores/voice.svelte.ts:88-91,174-182,250-259 |
| E-139 | Status pill | Status bar, only while busy | `starting` and `recording`: blinking red dot, seconds, level bar (starting shows "0s", no text). `transcribing`: "Transcribing…". Tooltip "Voice input: release (or tap) right Option to finish, Esc to cancel". Not clickable; no indicator near the cursor | c/StatusBar.svelte:110-119; stores/voice.svelte.ts:9 |
| E-140 | Limits | - | Under 0.4 s: dropped silently. 120 s: ends and transcribes by itself, no countdown. Microphone not open in 15 s: "The microphone did not start: try again" | stores/voice.svelte.ts:16-21,245,276 |
| E-141 | Transcribing | After a clip | Cannot be cancelled; key presses ignored; no streaming text. Time limit 30 s + twice the clip, at most 180 s | stores/voice.svelte.ts:125-126,261-289; src-tauri/src/voice.rs:328 |
| E-142 | Where the text goes | After transcription | The text field that had focus at the start, at its cursor, with a space added if needed; else the active terminal or chat (opened if needed), never with Enter. The code editor is not a text field here, so dictating in a document goes to the terminal | stores/voice.svelte.ts:27-45,292-307 |
| E-143 | Nothing heard | Toasts, 2 s | "No speech heard" (too quiet, not transcribed) / "No speech recognized" (empty result) | stores/voice.svelte.ts:277-279,293-295 |
| E-144 | Voice errors | Toasts, 4 s | "Microphone blocked: allow Playdown in System Settings > Privacy & Security > Microphone"; "No microphone found"; "Microphone not available in this window"; "Microphone failed: …"; "Voice input failed: …" (also "busy", "model not found: …", "whisper-cli not found: brew install whisper.cpp") | stores/voice.svelte.ts:47-53,286; src-tauri/src/voice.rs:311-384 |
| E-145 | Voice is off | Palette command | "Voice input is off: Settings > Terminal > Voice input" (the tab is named "Terminal & agents"). Right Option does nothing | stores/voice.svelte.ts:105-108; c/Settings.svelte:164 |
| E-146 | On / off | Settings > Terminal & agents > "Voice input (beta)", "Hold right Option to talk": On / Off | Off by default; On disabled until engine and model exist. Other systems: "macOS only for now." | c/Settings.svelte:990-1005 |
| E-147 | Install the engine | Row "whisper.cpp", "Install" | Needs Homebrew (disabled without it, with a hint). "Installing…" + "Stop"; then badge "Installed" and path; error text below. Up to 20 min | c/Settings.svelte:1007-1027; src-tauri/src/voice.rs:42,162-188 |
| E-148 | Download the model | Row "Model", "Download (574 MB)" | "{done} / 574 MB", bar, "Stop"; size and checksum checked. Failed or stopped: starts over. Runs on when Settings is closed | c/Settings.svelte:1028-1063; src-tauri/src/voice.rs:194-254 |
| E-149 | Choose the model | Select, when any model exists | Lists `.bin` files over 10 MB in `~/.playdown/models`; "Choose…" if none set; "Get the recommended model" if the turbo model is absent | c/Settings.svelte:1030-1061; src-tauri/src/voice.rs:122-136 |
| E-150 | Language | Auto / Indonesian / English | Default Auto; a fixed one is described as about twice as fast | c/Settings.svelte:34-38,1064-1071,1081 |
| E-151 | Setup finished / refresh | After install or download; "Refresh" | When both are there voice turns itself on: "Voice input is on: hold right Option to talk." Otherwise a toast names the missing step; "Install stopped." / "Download stopped." | c/Settings.svelte:80-126,1072-1075 |

## 12. Git worktrees and pull requests (`git.rs`)

Listed because `git.rs` serves them; the shell inventory may own the palette UI.

| ID | Feature | Where / how reached | States and details | Source |
|---|---|---|---|---|
| E-152 | New worktree + agent | Palette "New worktree + agent…" (local git folder) | Prompt "New worktree", "branch name, e.g. fix/login", "Create". Made in `<repo>.worktrees/`, new branch from HEAD or an existing one; opens an agent terminal; "Worktree ready: {path}". Errors include "Invalid branch name", "{dir} already exists and is not a worktree" | c/CommandPalette.svelte:107-122; src-tauri/src/git.rs:146-203; stores/worktrees.svelte.ts:43-59 |
| E-153 | Switch / remove worktree | Palette "Switch to worktree: …", "Remove worktree: …" | Removal asks ("The branch is kept."), is refused for the open one, one with terminals started in it, or uncommitted changes | c/CommandPalette.svelte:123-140; stores/worktrees.svelte.ts:61-85; src-tauri/src/git.rs:208-218 |
| E-154 | Pull request picker | Palette "Pull requests (GitHub)" | Up to 30 open PRs with draft, checks (ok / failed / pending) and review state; filter field. States: "Asking GitHub…", "No open pull requests", "Nothing matches", "Checking out #{n}…", gh missing / not signed in / slow | c/PrPicker.svelte:26-31,127-175; src-tauri/src/git.rs:328-378 |
| E-155 | Check out a PR | Enter; ⌘Enter opens GitHub | Own worktree `pr-{n}`, agent terminal, review prompt copied: "PR #{n} is ready in a new terminal. Review prompt copied - paste it into the agent." | c/PrPicker.svelte:65-99; src-tauri/src/git.rs:382-419 |
| E-156 | Git status list | Not in the desktop UI | `git_status` is only served to remote clients; the desktop has no changed-files view and no stage, commit or branch UI in this area | src-tauri/src/git.rs:602; src-tauri/src/rpc.rs:487 |

## UX problems seen in the current UI

Evidence is code, not observation. "Likely" marks conclusions that need a run.

### Work can be lost

1. **Quitting or closing a window with unsaved files does not ask.** No close handler exists (E-048).
2. **A local file changed by an agent while you have edits is overwritten on save, with no warning.** Only server files have a conflict check (`tauri/fs.ts:110-120`, `src-tauri/src/lib.rs:329`). In an app built around agents editing files this is the main case.
3. **The same file open in edit mode in two groups can lose edits.** Each editor copies the text when it mounts and has no update from the shared buffer (`c/EditorPane.svelte:20-34`); typing in the second one writes its older full text over the first one's changes.
4. **"Send to terminal" deletes all notes in all files and projects straight away**, before it is known that the text arrived, with no undo (`c/AnnotationPanel.svelte:37-39`).
5. **Closing an unsaved tab hides the edits** in memory with no sign that they exist (`stores/groups.svelte.ts:668-674`); a later quit drops them.
6. **Esc or a click outside the note prompt discards a long comment** (`c/PromptModal.svelte:44-52`).

### State that surprises

7. **View mode is per group, not per file.** Opening one markdown file flips the others to preview.
8. **A code or JSON file in a group whose mode is "preview" shows the editor, but ⌘G does nothing, Outline clicks do nothing, and ⌘F works only when the editor already has focus** (`stores/groups.svelte.ts:370-372,392,470`). This follows directly after opening a markdown file.
9. **Switching tabs or toggling the mode rebuilds the pane**, so undo history, cursor, folds and scroll position are lost (`c/EditorGroup.svelte:133`).
10. **Closing a tab to the left of the active one activates a different tab**: the index is not adjusted (`stores/groups.svelte.ts:569-578`).
11. **Annotate mode is global but its switch is per group and hidden for other files**; ⌘⇧A on an image or code file opens a panel telling the user to click a preview that is not there.
12. **Annotation marks in markdown are likely wiped on each render**: the effect that adds them is declared before the one that replaces the HTML (`c/PreviewPane.svelte:190,201`), so they may show only after a note is added or removed.
13. **Notes drift**: line anchors are not moved with the text, and a rename orphans them.
14. **Voice in the document goes to the terminal**, while Settings says the text "goes where the cursor was" (`stores/voice.svelte.ts:29-34`; `c/Settings.svelte:1079`).

### Hard to find or missing

15. Format / minify JSON, sort keys, find, go to line, HEAD diff and compare have no visible control near the document. "Select for Compare" gives no feedback at all.
16. Side-by-side edit + preview, the README's headline use, takes a split and then a toggle.
17. Diff has no next / previous change, does not update while an agent works, and there is no list of changed files to start from.
18. Tab reordering, promised in the README, only moves a tab to the end. No keyboard way to split down, move a tab or resize.
19. HTML preview has no reload, no "Open in Browser" button, no find, and does not react to changed CSS or JS files.
20. The image viewer has no controls, and an SVG's source cannot be reached.
21. A note cannot be edited, and there is no list of the other files whose notes will be sent.
22. With no tab open, "Copy as prompt" and "Send to terminal" are disabled even if other files have notes (`c/AnnotationPanel.svelte:15-16`).

### Feedback

23. Several failures are silent or log-only: Quick Open errors, dropped binary files, Mermaid load, invalid frontmatter YAML, saving notes, "Open in Browser".
24. Errors that matter (save failed) are a 4 s toast cut to one line.
25. No loading state for slow server files, diffs are silent when equal, and reloads by an agent leave no trace.
26. Task checkboxes look usable but do not change the file.
27. Labels are off: minify reports "JSON formatted ✓"; the voice message names a tab that does not exist; tooltips and hints show default shortcuts even after rebinding; code comments still call format ⌘⇧F, which is global search.
28. Outline lists `#` comments of scripts as headings.
