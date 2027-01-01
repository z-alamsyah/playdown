# Playdown desktop: feature brief
IDs: S shell, C chat, E editor, P settings area, N new or removed by the specs (inventory of old app 0.41.1, 813 IDs). D-xx and "ch." = SPEC-playdown-desktop (binding). "E-spec" = engine spec chapter, as cited by the inventory. One line per ID: `ids.tsv`. In menu lists, [item] = shown only in some cases.

## 1. Binding spec rules
- ch.1 Desktop is display and interaction only; terminal, chat, files, remote are done by the engine. Focus: Claude Code chat, terminal, plus file editor.
- ch.1 Not goals (removed): session logic in the desktop; chat for agents other than Claude Code; Wi-Fi access.
- ch.3 Every feature names a `caps` group; a group the engine does not announce means the feature is hidden (not disabled).
- D-01 Terminal is rendered only when visible; the rest replays from the engine (cap terminal, stage 1).
- D-05 Tabs, split panes, drag, dock bottom or right (cap terminal, stage 1).
- D-02 Chat: only the visible chat and the turns near the screen are rendered; older turns are requested page by page (stage 2).
- D-03 Composer: draft, attachments, slash menu, message history (cap chat for skills, stage 2).
- D-04 Cards for permission, tool, diff, workflow; "Show more" fetches the full content (cap row, stage 2).
- D-07 Claude session history: list, search, resume, fork (stage 2).
- D-08 Switch a session terminal ⇄ chat (cap chat, stage 2).
- D-06 "In use on another device" and "Take back here" (cap terminal, stage 4); the engine says which device holds the terminal size (`term_owner {id, by}`), or none.
- D-10 Editor, tabs, split, find/replace, quick open, outline (stage 3).
- D-13 Diff and git gutter (stage 3).
- D-14 Unsaved buffers belong to the desktop and are secured before a window closes (stage 3).
- D-15 File tree, search in file contents, worktrees, PR list (caps git, files, stage 3).
- D-11 Preview of markdown, Mermaid, images, HTML; Mermaid and HTML use a system webview created only when the preview opens (cap preview, stage 4).
- D-12 Annotate and send to the agent (stage 4).
- D-20 Multi-window, menus, command palette, shortcuts, theme, zoom (stage 1).
- D-21 Settings screen, including engine-owned settings (cap settings, stage 1).
- D-27 Desktop starts the engine when it is not running and reconnects when the link drops (cap hold, stage 1).
- D-28 Engine status: running or stopped, version, memory, session count, Stop button, Engine mode (cap engine, stage 1).
- D-29 Session Detail and graphs for 1 hour, 24 hours, 7 days (caps detail, usage, stage 3).
- D-22 Panels Meters, Servers, Devices, QR pairing (caps remote, ssh, quota, stage 4).
- D-23 macOS notifications only while the desktop is open (stage 4).
- D-24 Voice input: microphone on the desktop, transcription in the engine (cap voice, stage 4).
- D-25 Agent setup and skill browser (cap setup, stage 4).
- D-26 App update and CLI install (cap update, stage 4).
- ch.3, R4 Other computers (Server Group): later, Desktop 5; `node` id reserved.
- ch.7, K4 What a session is: an engine object with id, label, status (e.g. working), kind (terminal or Claude chat) and workspace. The session list, tab names and workspaces come from the engine; the desktop keeps none of them. Content arrives only after attaching to a session.
- ch.4.1 One desktop process = one engine connection, however many windows.
- ch.4.2 Engine not running: started automatically; on failure show the reason and a retry button.
- ch.4.2 Connection lost: last content stays on screen, marked not connected; reconnects by itself and re-attaches.
- ch.4.2 Engine crashed: restarted; chats are offered resume; the terminals that were lost are named.
- ch.4.2 Older engine: still used; features it lacks are hidden.
- ch.4.2 Engine API not supported: show "Engine perlu di-restart" (engine needs a restart), the number of sessions that will stop, and the button. Never forced.
- ch.4.2 Folder access denied: name the folder, with a button to System Settings.
- ch.4.3 Closing one window: sessions keep running.
- ch.4.3 Cmd+Q or closing the last window, default mode: the engine is asked to quit; if it answers busy (with the busy session ids), show a confirmation with three choices: stop, cancel, or "Tetap jalan di belakang" (keep running in the background, which turns Engine mode on).
- ch.4.3 Cmd+Q in Engine mode: desktop exits, engine keeps running, no question.
- ch.4.3 Unsaved buffers are asked about first, before the quit request.
- K7 If the desktop vanishes without saying goodbye, the engine waits 60 s in default mode, then stops.
- ch.6 Streaming: redraw only the last part of the message; merge updates to at most 10–15 per second.
- ch.6 What is not visible is not drawn: chats and terminals in other tabs release their view and fetch it again when opened.
- ch.6 Agent text is shown as text or markdown, never as HTML.
- ch.6 Permission choices, models, modes and effort levels come only from the engine, never a fixed list in the UI. Dangerous modes are always marked.
- ch.6 Cut content always shows "Show more" or a note that it was cut. Desktop cut limits (draft, K4.5): reply 200,000 characters; user message and plan 64,000; command, command output and other tool results 16,000; diff 2,000 lines of 2,000 characters. The rest is fetched in 64 KB pieces; a piece can be marked partial while the tool still runs.
- ch.6 HTML preview stays isolated (sandboxed) as today.
- ch.7 Desktop-owned data: theme, zoom, shortcuts; window size, panel sizes, tab layout; microphone settings, JSON key order, sidebar; annotations; unsaved buffers.
- ch.7 Not desktop data: conversations; session list and tab names; remote settings, agent command, account folders; CPU/RAM history (all engine).
- ch.7 First launch copies theme, layout, shortcuts and annotations from the Tauri app once; old files stay untouched.
- ch.7 The on-disk chat cache of the phone app is switched off on desktop (removed).
- ch.8 N-22 Every feature usable by keyboard; Tauri shortcuts are kept unless replaced on purpose. N-20 No telemetry; the desktop talks only to the engine.
- ch.6, ch.7, K4–K6 Lists that come from the engine: sessions, workspaces, session history, slash commands and skills, models, modes, effort levels, permission choices, engine-owned settings, paired devices and pairing state, worktrees, PRs, meters, limits, usage graphs, top processes, subagent transcripts.
- K2, K6 Remote: phones and tablets reach the engine only over Tailscale (port 7423, device token); browsers over Tailscale HTTPS or a 100.x address (device cookie or link token); the desktop over a local socket without a token. Pairing, approve/deny, access level, revoke and rename are engine commands; pairing, request, devices, https and urls arrive as live events. Look-only devices cannot write and read only inside open folders.
- Removed by the specs: Wi-Fi/LAN access [N-049, ch.1]; browser access without Tailscale [N-050, E-spec 4.3]; separate playdown-remote program with its install, restart, version/update and arguments rows [N-051, P-062, P-064, P-065, P-069, E-spec 3.4]; third-party companions and the bridge socket line [N-052, P-070, P-071, E-spec R3]; chat cache on disk [N-054, ch.7]. Wi-Fi parts of P-068, P-076, P-078, P-082 go too. Later, not yet: SSH Servers panel [N-053]. Still open: which other Tauri features are dropped [N-057].

## 2. Areas
### Shell and windows
- Main window 1100x720, minimum 600x400; size and position remembered [S-001]
- Title bar 32 px, drags the window: logo, "Playdown — {active tab name}", no buttons [S-002, E-031]; colour per window: orange (default), plain, skyblue, darkred, green; also sets the highlight colour [S-003, P-007]
- New window ⌘⇧N: own project, tabs, terminals, server [S-004]; workspaces become separate from windows (today one window = one folder) [N-030]; native menus Playdown, File, Edit, Window [S-005..008]
- Close window and quit: today no confirmation and sessions end [S-009, S-010, P-168, P-169]; new rules in section 1 [N-008..011]
- Launch always on the start page; folder, tabs, splits, view modes and chats are not reopened [S-011, E-014, C-017]
- Shell: `playdown <dir>` opens the folder (running app: main window focused); `--version`, `--help`, `--update` [S-012, S-013, P-014..016]; engine commands start, stop, status, logs, pair, devices, update [N-042]
- Zoom 50–300%: keys step 10%, pinch or Ctrl+wheel 5%, whole app incl. terminal text [S-015, E-067, P-009]; theme dark, dim, light, or auto by clock (dark 18:00–06:00, dim 06:01–10:00 and 15:01–17:59, light 10:01–15:00) [S-016, P-005, P-006]
- Layout: title bar; sidebar, main area (editor + terminal) with status bar; Annotations panel opposite the sidebar; sidebar side left or right mirrors all [S-017, P-008]
- Start page: logo, "Playdown", tagline, "Open Folder", five shortcut hints, up to 5 Recent folders (name + path) [S-018..020, E-003]; with the terminal open and no tabs the terminal fills the main area [S-021, E-004]
- Drag: starts after 5 px; ghost label follows the cursor, adds "-> {folder}" over a valid target [S-024, S-081]
- Status bar, left: relative path + "●" unsaved [S-225, E-049]; right: "{n}w · {n}c · {n}L" [S-226], zoom "100%" [S-228, P-104], theme button cycling dark/dim/light [S-236, P-103]; chips and buttons of other areas sit here too [S-227, S-229..233, S-237]; absent: git branch, line/column, language, encoding [S-238]
Fix: close and quit never ask; `playdown <dir>` switches every window; new window reopens the start folder; tagline "Lightweight markdown editor & viewer"; hints show fixed macOS keys; recents cannot be removed; theme button silently ends auto; ⌘W is both Close Window and Close tab; no Esc to cancel a drag; new window only in the native menu; counts "0w" for images and diffs; nothing restored between launches.
### Sidebar, sessions list, history
- Rail 38 px, always visible: Files, Servers, Meters, Outline toggle views in and out of a stack; Agent setup (below a separator) opens a tab [S-026..032]
- Stacked sections in fixed order Files, Servers, Meters, Outline; fold by header chevron (remembered); Servers/Meters up to 45% height [S-033, S-034]; collapse to the rail ⌘B; resize 160 px to half the window, default 250 [S-036, S-037]
- Outline: rows "H1".."H6" + text, indented by level, click jumps (editor cursor / preview scroll); follows the active tab; states "No headings", "Open a document to see its headings"; lists `#` lines of any text file [S-038, E-130..134]
- Sessions list: the old app has none (sessions are tabs of the terminal panel). By spec the list and names are the engine's and survive an engine restart [N-029]; mark "history not available" when Claude Code deleted the transcript [N-018]; later grouped by computer [N-048]
- Agent chip (status bar): spinner + count working, red ● + count blocked, green ● + count done; click opens the panel at the first blocked, else first done [S-230, P-102]
- New chat: ＋ menu or palette; runs in the window's open folder, else home; process starts with the first message [C-001, C-003]; "New Claude session (terminal)" runs the agent command [C-002]
- Resume picker (modal): sessions of the open folder, newest first, 100 shown of at most 200; row = title, "open" chip, relative age, last prompt; fuzzy on title + last prompt; states "Loading…", error, "No sessions match", "No Claude sessions in this folder yet" [C-004..007]
- Resume: Enter or click opens as chat, ⌘↵ or ⌘-click opens in a terminal, Esc closes; an already open session is focused [C-008, C-009]
- Kill a chat: × on the tab or menu "Kill" [C-016]
Fix: rail mixes four toggles with one tab opener; Meters, Outline, Agent setup have two or three entry points each; resume is one folder, 100 rows, no full-text search, no message count or branch; kill has no confirmation; no folder choice for a new chat; new chat, resume and switch view have no default key; outline lists script comments as headings.
### Terminal
- Panel: show/hide ⌃` (hiding keeps sessions); dock bottom (240 px, 120 px to 85%, vertical session list on the right) or dock right (480 px, 240 px to 80%, tab strip on top); edge drag, size remembered per dock [S-239..242]; "❯_" button in the status bar [S-232]
- ＋ menu: "New terminal ⌘T", "New Claude session (chat UI)" — "New Claude session (terminal)", "Resume Claude session…" [S-243]; a new terminal starts in the open folder or on the connected server [S-244]
- Session tab: status mark, server chip, blue "UI" chip for a chat, "{n}: {name}", red "x{code}", × "Kill"; tooltip explains rename and drag; name = yours, else program title, else shell name [S-245..247]
- Status: idle hollow ring, working spinner, blocked pulsing red dot, done green dot (both stay until you type); exit code badge (zsh, new terminals) [S-248..252]
- Tab menus for local terminal and chat; none for server terminals [S-253..255]; "Rename terminal" dialog on double-click [S-204]; kill by ×, menu, ⌘X or palette [S-256]; empty state "No terminal sessions" [S-257]
- Chat UI ⇄ terminal button [S-258]; next/previous session wraps [S-259]; ⌘J editor ⇄ terminal focus [S-260]; sessions cannot be reordered [S-261]
- Split: add a pane (next hidden tab or a new shell), no limit; pane header 22 px with status, name, × "Hide from split"; focused pane 2 px accent frame [S-262..264]
- Drag a tab or pane header: pane edge (outer 28%) = beside it; panel rim (outer 14 px) = whole side; pane middle = take its place or swap [S-265..267]
- Dividers drag, double-click evens; Arrange cycles grid / one line / stacked; Unsplit keeps the focused pane; pane focus keys; clicking a hidden tab replaces the focused pane [S-268..272]
- View: mono 13 px, blinking cursor, 5,000 lines of history, theme colours, follows zoom [S-273]; "[process exited]" [S-274]; red "[{error}]" on start failure [S-275]
- Cover "In use on another device" + text + "Take back here"; no typing until then [S-276, P-087]; paste from notes and skills never sends Enter [S-278]; absent: output search, clickable links, own context menu, clear [S-279]
Fix: kill never asks, even with a running agent; × kills on a tab, hides on a pane, closes on the panel; ⌘X is Cut elsewhere; status words differ (blocked / needs input, done / finished); "x1" reads as a counter; Arrange names the next layout; no reorder; no restart for an ended process; server tabs lack a menu; rename and divider reset depend on double-click; terminal toggle has four entry points; split layout and open tabs not kept; a visible terminal that finishes while the app is in the background shows nothing.
### Servers (SSH) and other computers
- Panel in one section: current connection (dot, "Connected to {name}" / "Reconnecting to {name}", OS and architecture, "New terminal", "Disconnect") [S-183, S-184]
- Form: Host ("user@host, or a name from ~/.ssh/config"), Folder ("~"), checkbox "Show this folder in the explorer", "Connect" / "Connecting…" + "Cancel" [S-185..188]; while connecting: four step texts; login approval link + "Open login page"; failure in red (seven reasons) [S-189..191]
- "Recent" (up to 8; click fills Host, double-click connects); "Tailscale" list (online Linux first, others greyed) with four states; panel note [S-192..195]
- After connecting: terminal panel opens, sessions running there return as tabs, folder shows in the explorer; same host again only changes the folder; one current server per window [S-196..198]
- Disconnect closes its terminals, tabs and folder here; asks only about unsaved files [S-199]; dropped link: amber dot, auto reconnect, lines printed in the terminal [S-200]; server chip in the status bar [S-231]
- Open a folder on the server by typed path [S-046]; not possible with server files: git diff, gutter, worktrees, PRs, HTML preview, Reveal, Open in Browser, download, chat UI [S-202]
- Later (Desktop 5): Computers page with roles Standalone, Master, Member; add via SSH; invite and join; computer states; rights per computer [N-043..047]; the SSH panel is replaced then [N-053]
Fix: Tailscale list says "Looking..." before it looks and cannot refresh; connect to a recent host only by double-click; recents cannot be removed; server folder is a typed path while local uses a picker; a local terminal while connected only via the palette; disconnect does not mention running terminals; login URL is printed in the terminal.
### Git, worktrees, pull requests
- New worktree + agent: prompt "New worktree" (branch name), creates or reuses `<repo>.worktrees/<branch>`, opens an agent terminal named after the branch; error toasts (four texts, or git's own) [S-174, S-175, E-152]
- Switch to / remove a worktree; removal refused for the open folder or one with terminals; confirm "The branch is kept." [S-176, E-153]
- PR picker: up to 30 open PRs; row "#n title", "draft", author · branch, checks ok / failed / pending, review state [S-177, S-178, E-154]
- Check out: worktree `pr-<n>`, agent terminal "PR #n", review prompt on the clipboard, footer "Checking out #n…"; open on GitHub [S-179, S-180, E-155]
- States: "Asking GitHub…", "No open pull requests", "Nothing matches", gh not found / not signed in / no answer [S-181]; no changed-files list, stage, commit or branch UI on the desktop [E-156]
Fix: worktrees and PRs exist only in the palette; no progress while git runs; open on GitHub is keyboard-only; errors are short toasts.
### Session detail and graphs (new by spec)
- Session Detail: name, folder, branch, kind, opened at; status and since when; model, mode, context, tokens, cost; parts without data hidden [N-021]
- Current CPU and RAM, separately for `claude` and its tools; top 5 processes, read only while the screen is open [N-022, N-023]
- Graphs: 1 hour (5 s points), 24 hours (1 min), 7 days (10 min); average and peak; sleep, engine off or closed session = a gap, not zero and no joining line [N-024, N-025]; server session: "CPU dan RAM belum tersedia untuk sesi di server" [N-027]; whole-computer graphs: see Meters [N-026]
Fix: none recorded (new screen).
### Chat rows and tools
- A chat is a session tab: badge "UI"; status idle / working / blocked / done; title "Claude", then first prompt line (60 chars), then Claude Code's own title; rename by double-click or menu [C-018..021]; tab menu [C-022]; can be any split pane [C-023]
- Chat ⇄ terminal: refused before the first message or while working; "Switching to chat UI…" up to 15 s; three failure toasts; local terminals on macOS and Linux only [C-025..028]
- Opening: "Loading conversation…"; only the last 6 MB, then "Earlier messages are not shown."; failure as a red line [C-010]; empty chat "New Claude session" / "in {folder}" [C-011]; "This session has ended." [C-012]
- Fork from one of your messages: tab "Fork: {name}", conversation up to the reply before, text back in the box; two refusal toasts [C-013, C-014]; `/exit`, `/quit` or Ctrl+C twice turns the tab into a shell [C-015]
- Your message: right-aligned tinted bubble, max 85%, plain text (column max 860 px); copy icon; time; day dividers; 72 px picture thumbnails (max 8) or chip "🖼 N"; full-size overlay; file chips from a phone [C-029..035]
- Slash command as a quiet line; dividers "Switched to {model}", "Effort: High", "Ultracode on/off" [C-036, C-037]; reply: markdown (headings, lists, tables, quotes, task lists, highlighted code, links; raw HTML off); streams with a ▍ cursor [C-038, C-039]
- Collapsed rows: "Thinking…" then "Thought for 12s"; "Conversation compacted" with summary [C-040, C-041]; notices info / warn / error; "Stopped."; failed turn texts; background task ended line with green or red dot [C-042..045]
- Turn footer "09:15 · 42s · $0.31 total"; "Working…" spinner; turns Claude starts by itself; only the current branch after a rewind [C-046..049]
- Scroll: sticks to the bottom until scrolled up; "Latest" pill; your latest message pinned at the top (2 lines) [C-050..052]
- Tool card: header with state (spinner, ● done, ✕ error, ○ stopped), bold verb, mono detail, notes, chevron; open by default for Edit, MultiEdit, Write, TodoWrite, ExitPlanMode, AskUserQuestion at top level; 17 verbs; raw partial JSON while input streams; output 14 lines then "Show N more lines", box scrolls at 480 px [C-053..057]
- Cards: Bash (`$ command`, stdout + stderr); Edit/MultiEdit diff (60 lines then more); Write; Read (path, "N lines"); todos (✓ ▸ ○); Search / Find files / Web search / Fetch; Plan; Question; MCP; any other (JSON input + output); pictures as "[image]"; ToolSearch never shown; raw background status chip [C-058..070]
- No own UI for rate limits or login [C-126, C-127]; red notices "Claude Code was not found…", "Claude Code stopped (exit N)." + last 6 lines, "Could not send / start / reach…" [C-128..130]
- Links: web opens the browser; existing paths in inline code look like links, click opens the editor at the line and reveals in the explorer, ⌘-click shows in the file manager; four problem toasts; right-click menus [C-131..138]
- By spec: idle Claude is stopped with no visible state [N-031]; cut rows say so and offer "Show more" [N-032]; older turns load on demand [N-033]
Fix: replies and code blocks have no copy; fork hidden behind right-click; turn cost is the session total; no rate-limit or login state; tools cut by a stop show a green dot; error lines stay until restart; Mermaid shows as run-together source; task checkboxes click but do nothing; history cut at 6 MB; `/clear` probably leaves old messages; resumed chat starts in "Manual" with no effort; numbers formatted differently across cards ("12.3k" vs "12k", "75m 3s"); folder shown only in the empty state; no elapsed time while working; "Agent command" ignored by the chat.
### Composer and choosers
- Text field grows to 240 px; Enter sends, Shift+Enter new line, IME safe; three placeholders; Send ↑ (disabled when empty); Stop ■ replaces Send while working [C-097..099]
- While Claude works: typing allowed, Enter does nothing [C-100]; Ctrl+C ladder [C-101]; ↑/↓ steps through earlier messages and cleared drafts [C-102]
- "/" menu: Claude Code's commands (+ `/exit`), fuzzy, 50 max, label + argument hint or description, inserts with a space; "Loading commands…", "No commands" [C-103, C-104]; "@" menu: files of the window's folder, inserts "@path " [C-105]
- Paste pictures: chip "🖼 name" with × [C-106]; no attach button, a dropped file opens as a tab [C-107]; text from voice, annotations, skills is inserted at the cursor, never sent [C-108]; draft kept under a request card and across tabs [C-109]; focus rules [C-110]; warm-up starts the process on "/" or the model menu [C-111]
- Mode pill (red in Bypass, plus a red box border); menu "Mode": Manual, Accept edits, Plan, Auto, Bypass permissions (red), each with icon, description, ✓; Shift+Tab cycle skips Bypass; dialog "Bypass permissions?"; red line "Could not switch mode: {reason}"; pill follows Claude Code [C-112..117]; by spec modes come from the engine, dangerous ones marked [N-034]
- Model pill "Opus 5.5 · high · ultracode" or "Default model"; list with name, description, price, group "Earlier versions"; change allowed mid-turn; effort slider Low / Medium / High / Extra high / Max + "Auto" (disabled while working); Ultracode switch; typed `/model`, `/effort` keep the pill in step [C-118..123]
- Right under the box: "45.2k tokens", "$0.31" [C-124, C-125]
- Skills picker (modal): row kind (skill / agent / command), name, description, scope; order project, user, plugins; Enter opens the file, ⌘↵ types `/name `; states "Looking…", "No skills found…", "Nothing matches" [C-139..141, S-182]
Fix: Enter while working ignored without a word; warm-up looks like working and Stop does nothing; no attach, drop opens a tab or replaces the folder; token count has no scale; "@" lists the window's folder, not the chat's; no-match in "/" and "@" shows nothing; typing a skill into the chat only by ⌘↵; footers print ⌘ on Linux and Windows.
### Requests (permission, question, plan)
- Card above the message box, one at a time (first in, first shown), "Working…" hidden meanwhile; box stays usable; takes focus only if you were in this chat; digit keys after 0.5 s [C-086]
- Permission: command ("Allow Bash?", `$ full command`, description); file change ("Allow Edit {path}?" + diff, 40 lines then "… N more lines"); MCP or other tool (input as JSON) [C-087..089]
- Answers: [1] "Yes"; remembered rule (click only; four wordings from Claude Code); [3] or [2] "No, tell Claude what to do instead" → field "What should Claude do instead? (optional)" [C-090..092]
- Question: "Claude has a question" / "N questions"; per question header chip, text, options (label + description), "Other…"; "Submit answers" (disabled until all answered), "Dismiss" [C-093]
- Plan approval: "Ready to code? Here is Claude's plan:" + markdown; [1] "Yes, and auto-accept edits", [2] "Yes, and ask before each edit", [3] "No, keep planning" [C-094]
- Card goes when the turn stops, the process ends, or a phone answers [C-095]; other control requests are refused silently [C-096]
Fix: several waiting requests look like one (no count); single and multiple choice look the same, "Other…" on single choice sends both, Enter there does not submit; digit keys uneven (2 dead with a rule, none on questions); "No" has no visible send button; a diff over 40 lines cannot be reviewed before allowing.
### Workflows and agents
- Agent card: verb "Agent", "type · description"; folded while running shows the current step and a running clock; open: folded "Prompt", nested rows with left rule, report [C-071, C-072]
- Background agent chip "running" / "done" / "failed" / "stopped" / "no result", duration, then "12.3k tokens · 8 tool calls · 1m 5s"; work reloaded from history ("Loading the agent's work…") [C-073, C-074]
- Workflow card (open by default): header state, "Workflow", "name · task id", "N agents · 12m · 212k tokens"; line "{phase or agent}: {newest step}" refreshed every 3 s [C-075, C-076]
- Phases line "Phase 2 of 5 · Title · next: Title", unfolds to chips (✓ done, ● now, ✕ failed, ■ stopped, to-do, skipped) [C-077]
- Agent rows: label, type chip, step or "Done: …" / "Failed: …" / "Stopped", "48 tools · 212k tok · 13m"; over 4 agents "Show N earlier agents"; row unfolds to outcome and newest steps; "Show all N steps" list (limit 1000) [C-078..080]
- Footer "Started in the background" / "Completed" / "Failed" / "Stopped" / "Not finished in this session", counts; "Starting agents…"; rebuilt from files in a resumed chat [C-081..083]
- Running bar above the message box, only while something runs: "1 workflow running (3 agents) · 2 agents running · 1 command", time since the oldest start; click opens a list whose rows scroll to their card [C-084, C-085]
Fix: background work cannot be stopped from the bar, the agent card or the workflow card; running list does not close on Esc or outside click; number formats differ between agent and workflow cards.
### Desktop-only chat features (unmerged branches), quoted in full
- [C-143] UNMERGED: queue one message (both branches). Enter or ↑ while Claude works. Strip above the box: "Sends when Claude is done", the text (or "Attachments"), "Cancel" (tooltip "Put it back in the box"). One at a time; more text stays in the box. Sent when the turn ends; a stop, failed turn or exit puts it back. Send ("Send when Claude is done (Enter)") shows next to Stop. Placeholder "Claude is working… (Enter to send after this, Esc to stop)".
- [C-144] UNMERGED: copy a reply (both). Icon in the turn footer. "Copy reply": all text of the turn's reply as markdown; not while it is being written.
- [C-145] UNMERGED: context percentage (both). Under the message box. "45.2k tokens · 23%", tooltip "Context: 45.2k of 200k tokens"; red from 80%. Only after the first turn, and not right after a model switch.
- [C-146] UNMERGED: attach files (both). ＋ pill, tooltip "Attach files (or drop them on the chat)"; system file dialog. PNG, JPEG, GIF, WebP up to 5 MB go as pictures; anything else as a chip "📄 name" and named by its path in the message. × "Remove file". Sent files show as chips on the message.
- [C-147] UNMERGED: drop files on a chat (both). Drag from the file manager. Dashed accent outline on the chat under the pointer; the files are attached instead of opened.
- [C-148] UNMERGED: long chats drawn in part (slim-chat). Automatic. Newest ~80 rows are drawn, more as you scroll up; "Scroll up for the earlier steps." when a turn is cut; jumps from the pinned message and the running list still work.
- [C-149] UNMERGED: hidden chats keep place and open cards (slim-chat). Automatic. Hidden chats have no rows on the page; scroll position, folded cards and draft are kept.
- [C-150] UNMERGED: calmer streaming (slim-chat). Automatic. Streaming text drawn at most about 12 times a second.
- [C-151] UNMERGED: unused chats free their process (slim-chat). Automatic after 30 min unused. Nothing changes on screen; the next message resumes with the same model, effort and mode. Not while anything runs or waits, nor with a schedule, watch, worktree, session-only rule, /add-dir, /mcp or Ultracode.
- [C-152] UNMERGED: effort kept on restart (slim-chat). Automatic. The effort level is passed when the process starts.
Fix: these rows answer recorded problems: Enter ignored while working [C-143], no reply copy [C-144], token count without a scale [C-145], no attach and a drop opens a tab [C-146, C-147].
### Files tree
- Header shows the folder name (tooltip full path), "Files" when none or a server is in play [S-035]; actions New file, New folder, Refresh, Close folder, Open folder, visible on hover or focus [S-040]
- Open folder: system picker, one folder, replaces the open one, tabs stay [S-039]; New File / New Folder prompts go into the selected folder or root; Refresh keeps expansion; Close folder confirms only with unsaved changes [S-041..044]
- Two stacked roots when a server is connected, each with badge ("Local" / server name), fold chevron, own actions and scrolling [S-045]
- States: "Loading…"; "Open a folder, or drag one onto the window."; link "Open a folder" on {server}; "Can't show this folder: {error}"; "No markdown files found."; "This folder is very large: only part of it is shown." [S-047..052]
- Lists all files incl. dotfiles, folders first; leaves out node_modules, .git, target, dist, build, .svelte-kit, .next, .cache [S-053]; auto refresh 150 ms after a burst, unmodified open files reload [S-054]; reveal (from a chat path): unfold, select, scroll [S-055]
- Rows: folder (caret, icon, name; click selects and toggles); file (click selects and opens; "active" = front tab); double-click .html opens the browser [S-056..058]
- Selection and keys: ⌘-click adds, Shift-click range, Esc clears, Enter renames, ⌘⌫ / Delete deletes, ⌘C copies paths; no arrow keys [S-059..065]
- Row, selection and background menus: see section 4 [S-066..080]
- Drag in the tree: target folder outlined, files inside tinted, selection drags as "{n} items"; refused moves show no highlight; local rows onto a server folder upload a copy [S-082..084]
- Drop from the OS: onto the tree copies (taken name gets " (1)"); elsewhere each file opens as a tab; a folder opens as the workspace; onto a server folder uploads [S-085..088]; upload block "Uploading {label}", bar, "{sent} of {total}", × [S-089]
Fix: header buttons hover-only; "No markdown files found." for any empty folder; hidden folders and large-file skips are silent; Enter renames, no arrow keys; "Select for Compare" gives no feedback; open HTML in browser only by double-click; a folder dropped on a tree folder highlights it, then replaces the workspace; failed imports show nothing; move vs copy ghosts look alike; refresh has no spinner; collapsing a parent forgets open subfolders; no reveal command for the active tab; one file watcher for all windows; "Open folder" means a picker locally and a typed path on a server.
### Editor
- Groups: own tab strip, action buttons, pane, one view mode per group; active group header in accent; empty group "No file open" / "⌘P search files" [E-001, E-002, S-022]
- Splits: Split right button or ⌘\; drag a tab to a pane's outer 22% (overlay shows the half) or centre (move); nested without limit; divider drag, 12% minimum; group closes itself when empty [E-005..012, S-023, S-094, S-095, S-100]; ⌘J from the terminal focuses the editor [E-013]
- Tab: name (max 200 px), parent-folder hint for same names, "●", ×, tooltip path; states normal, active, current; strip scrolls sideways [E-015..018, S-090]
- Closing: one tab never asks (unsaved text stays in memory); Close Others / Close All keep unsaved tabs; tab menu [E-019..022, S-091..093]
- Next/previous tab wraps; ⌘1–⌘9; reorder by drag only moves to the end [E-023..025, S-096]
- Same file opens once per group, shared buffer across groups; entry points tree, Quick Open, search, chat path, skills, Agent setup, HTML link, new file, OS drop; skill tab label "{skill}/SKILL.md"; tabs follow rename/delete; virtual tabs "a ↔ b", "{name} (HEAD)", "{name} (your changes)", "Agent setup" [E-026..029, S-097]
- File kinds: markdown (opens in preview), HTML (preview on macOS for local files), code (highlighting only), everything else plain text [E-032, E-033, E-036, E-037]
- Open problems as states: binary or non-UTF-8 ("Not a text file."), server file over 10 MB, no loading state [E-038..040]
- Save ⌘S, manual only; failure toast "Couldn't save {name}: {error}"; server conflict dialog "Replace" / "Use the server's" / "Compare first" [E-041..043, S-201]; disk changes: silent reload without edits, nothing with edits, deleted file keeps its tab [E-045..047]
- Text editor: line numbers, active line, fold gutter, bracket matching, wrapping always on, 14 px mono, line height 1.6; markdown grammar, frontmatter tint; three themes following the app [E-050..055]
- Find/replace panel docked at top: "Find", "Replace", next, previous, all, replace, replace all, ×, "match case", "regexp", "by word"; find keys; Go to line panel; editing keys [E-056..059]; read-only editor for a view-only device [E-068]
Fix: unsaved tab closes without warning and the text is lost on quit; local save overwrites a file an agent changed; same file in two groups can lose edits; switching tabs loses undo, cursor, folds, scroll; closing a tab left of the active one activates another; reorder only to the end; no keyboard way to split down, move a tab or resize; find, go to line have no visible control; no match counter; save failure is a 4 s one-line toast; no loading state; reloads leave no trace; tab menu lacks copy path, reveal, split.
### Preview
- Edit / preview toggle (eye or pencil) in the group header, only for markdown and local HTML on macOS [E-069, S-099]; mode belongs to the group; side by side needs a split plus a toggle [E-070, E-071]
- Markdown: GitHub-like, max width 820 px; headings, lists, tables, quotes, code (highlighted late), links, smart quotes; raw HTML as text; task-list checkboxes; http(s) links open the browser; images by unchanged source [E-072..076]
- Frontmatter card (title "frontmatter", one row per key) [E-077]; Mermaid blocks drawn on first need, theme dark/default; no error design; only the exact ```` ```mermaid ```` fence [E-078..080]
- Find in preview: field "Find in preview", "{cur}/{total}", ↑ ↓ ✕; case-insensitive, about 500 hits, no options [E-081, E-082]; empty document = blank pane [E-084]
- HTML preview: live page in a sandboxed frame on white, no toolbar; reload 400 ms after a change (scroll kept); blank while loading; error message + "Open in Browser" (five texts) [E-085..088]
- Page may load its own folder (listed file types, 20 MB each); more than 8 previews drops the oldest; web links to the browser, local files as tabs; some app shortcuts pass through; no find; open in the real browser from the tree menu or error state [E-089..094]
Fix: view mode per group flips other tabs; ⌘G, Outline clicks and ⌘F fail on code in a "preview" group; no one-click side by side, no scroll sync; task checkboxes change nothing; relative images and links fail; no copy or language label on code; Mermaid has no loading or error state and misses fence variants; HTML preview has no reload, no browser button, no find, ignores CSS/JS changes, refuses files silently; ⌘W and ⌘S are swallowed by the page; ninth preview shows "closed".
### Diff
- Ways in: tree menu "Diff vs HEAD" or a click in the git gutter (tab "{name} (HEAD)", "− {name} @ HEAD" / "+ Working copy"); "Select for Compare" then "Compare with Selected" (tab "{left} ↔ {right}"); "Compare first" in a save conflict ("{name} (your changes)"); Agent setup [E-099..102, E-044]
- Layout: always side by side, one scroll, line numbers both sides, wrapping, read-only; legend "removed" red, "added" green, "edited" amber with changed characters marked; runs of 6+ equal lines collapse to "{n} unchanged lines" [E-103..105]
- States: "Loading diff…"; red error ("Invalid diff reference.", "File is outside the workspace", git's text); identical sides show no message [E-106, E-107]
- Git gutter: green bar added, blue bar modified, red triangle deleted, against HEAD, recomputed 300 ms after typing; local tracked files only; any gutter click opens the HEAD diff; baseline refreshes when `.git` changes [E-064..066]
- Absent: next/previous change, change count, inline view, ignore whitespace, swap, revert, accept, stage, list of changed files; the diff is read once and does not update [E-108, E-109]
Fix: no way in from the palette or tab menu; marked file for compare has no sign; "Diff vs HEAD" offered for unchanged and untracked files; no syntax colours; silent when equal; does not follow an agent's edits; gutter click on unmarked lines opens the diff; worktree baseline stale until reopen.
### Annotate and notes
- Switch "Annotate" in the group header (only for previewable files), one state for all groups, forces preview; off after restart [E-110, S-098]
- Panel "Annotations · {n}" opposite the sidebar, × ends the mode; resize 200 px to 60%, default 280 [E-111, E-112]
- Pick: markdown block highlighted on hover, click opens the prompt; quote = selection (max 300) or block text (max 200); HTML element with blue outline, stores tag, selector, line [E-113..115]
- Note prompt (modal): "Annotate line {n}" / "Annotate <{tag}> (line {n})", quote, text area "What should change here?", "⌘↵ to submit", "Cancel" / "Add" [E-116]
- Marks: markdown accent bar at the left; HTML dashed amber outline [E-117]
- List: cards "L{n}", `<tag>`, quote (2 lines), comment, × delete; click jumps with a 1.2 s flash; no editing; "clear all for this file" with confirm; "+{n} other file(s) included in the export"; two empty texts [E-118..124]
- "Copy as prompt" (all files; "Copied!" 1.6 s); "Send to terminal" pastes into the active session or chat without Enter, then deletes all notes [E-125, E-126]; fixed prompt format [E-127]
- Stored per full path in app data, nothing in the repo; anchors are line numbers [E-128, E-129]
Fix: Send deletes every note in every file at once, before arrival is known, no undo; no choice of target session; Esc or outside click discards a long comment; a note cannot be edited; delete has no undo; other files with notes are not listed; buttons disabled with no tab open; notes drift when text moves and are orphaned by a rename; marks carry no number and may vanish on render; global mode with a per-group switch that is hidden for other files.
### JSON, data files, images
- JSON (`.json` only): Format ⌥⇧F (two-space indent), Minify ⌘⇧M, toasts "JSON formatted ✓" / "Already formatted"; "Invalid JSON (line N): {message}" with cursor jump; setting "Sort keys on format / minify" [E-034, E-060..063, P-010]; JSON preview code exists but is unreachable [E-083]
- Images (png jpg jpeg gif webp svg bmp ico avif): centred on a checkerboard, scaled to fit; no controls; "Loading image…", red error, limits 25 MB local and 10 MB server; not refreshed when changed on disk [E-035, E-095..098]
Fix: no button for format, minify, sort keys; minify says "JSON formatted ✓"; error line often missing; `.jsonc` and `.json5` are plain text; an SVG's source cannot be reached; no zoom, size, background or copy for images.
### Search and palette
- All pickers: modal list near the top, max 640 px; type to filter, ↑/↓, Enter, Esc or click outside; global shortcuts off while open [S-101]
- Quick open ⌘P: "Search files by name…", fuzzy on relative path, best 100; row name, server badge, path; "No files match" [S-102]
- Search in files ⌘⇧F: "Search in files…", plain, case-insensitive, 200 ms after typing, all open folders; grouped by file (name, badge, path, count) then line number + excerpt with the hit marked; opens at the line; states "Searching…", "No results", "Couldn't search {name}.", "Showing first 500 matches — refine the query."; no options, no replace, results vanish on close [S-103..106]
- Command palette ⌘⇧P: "Run a command…", label left, shortcut or hint right, fuzzy on the label, "No matching command" [S-107]
- Entries: the 41 standard actions [S-108] plus New agent terminal ({command}), Split terminal / add a pane, arrange panes, Connect to server…, Disconnect from {name}, Show {name}'s folder, Open a folder on {name}…, New local terminal, New worktree + agent…, Switch to worktree: {branch}, Remove worktree: {branch}, Close folder, Close {server}'s folder, Open recent: {name} [S-109..122]
- Not in the palette: new window, theme, dock side, rename terminal, check for update, sidebar side, show Files or Servers [S-123]
Fix: "No files match" / "No results" when no folder is open; files over 1.5 MB skipped silently; no recent files, groups or recently used; macOS-only actions listed everywhere; "Split right" next to "Split terminal" does either depending on focus; arrange entry names the next layout.
### Voice (macOS, beta)
- Start: hold right Option (opens after 150 ms) or tap to start/stop; palette command; optional own shortcut; cancel by Esc, another key or lost focus [E-135..138, P-057]
- Pill in the status bar while busy: blinking red dot, seconds, level bar; then "Transcribing…" (cannot be cancelled) [E-139, E-141, S-227, P-058]
- Limits: under 0.4 s dropped, 120 s auto end [E-140]; text goes to the focused text field, else the active terminal or chat, never with Enter [E-142, P-059]
- Toasts: "No speech heard", "No speech recognized", microphone blocked / not found / failed, "Voice input is off: Settings > Terminal > Voice input" [E-143..145, P-060]
- Setup rows in Settings: on/off, whisper.cpp install, model download and choice, language, refresh [E-146..151, P-051..056]
Fix: dictation in a document lands in the terminal; pill not clickable and nothing near the cursor; no countdown; cancel is silent; "off" toast names a tab that does not exist; no way to remove the 574 MB model or whisper.cpp.
### Settings (rows: group, name, control)
- Shell: modal min(560 px, 92vw), "×", backdrop closes; four tabs General, Terminal & agents, Remote, Shortcuts [P-001, P-002]; gear in the status bar [S-237]; layout remembered without a setting [P-167]; two owners [N-035]: engine = remote, HTTPS, Telegram, agent command, shell integration, account folders, meter providers, keep awake, Engine mode, folders; desktop = theme, zoom, title bar colour, shortcuts, layout, voice, JSON order; engine rows can change while the screen is open
- General: Theme, segmented Auto/Dark/Dimmed/Light + schedule text [P-005, P-006]; Title bar color, five swatches [P-007]; Sidebar position, segmented Left/Right [P-008]; Zoom, − / N% / + [P-009]; JSON "Sort keys on format / minify", switch [P-010]; Command line, "Install" / "Uninstall" button + badge [P-011, P-012]; Updates, version text + "Check for update" / "Update to vX" / "Restart to finish" buttons [P-017, P-019, P-020]
- Terminal & agents, basics: "Notify when a background agent needs input / finishes", switch [P-025]; "Show failed commands (zsh; new terminals)", switch [P-026]; "Agent command", text [P-027]; "CPU and memory in the status bar", switch [P-028]
- Terminal & agents, quota-axi: install row with Install / Stop / Update / Uninstall buttons, badge; Node.js install row [P-029..032]
- Terminal & agents, providers: list of 19 with state text, Connect/Disconnect button, "Allow Keychain access" button; "Show all 19 providers" link; "Check again" button; privacy paragraph [P-033..039]
- Terminal & agents, extra accounts (Claude Code, Codex): "Add another X account" button → text input + "Add"; "Found on this computer" list with "Add"; account row with state, "Log in", "Remove"; error toasts [P-040..045]
- Terminal & agents, Claude Code: state text (email · plan), Connect/Disconnect status line, "Log in", "Check again" buttons; error toasts [P-046..050]
- Terminal & agents, Voice input (beta): "Hold right Option to talk", switch; whisper.cpp, Install button/badge; Model, select + Download button with progress; Language, segmented Auto/Indonesian/English; Refresh button [P-051..056]
- Remote: "Remote access (phone · Telegram · companions)", switch [P-061]; "Pair a device…", button [P-073]; "HTTPS via Tailscale", switch [P-066]; "Paired" list rows with access segmented Everything/Look only, "Rename", "Remove" buttons [P-082..085]; collapsible "One-time link and QR code (without pairing)": tabs Tailscale/Wi-Fi, QR, URL + "Copy" [P-068]; collapsible "Advanced": "Companion arguments", text; "Connected" list with "Disconnect"; "Bridge socket" line (removed) [P-069..071]; companion install, start again, update rows (removed) [P-062, P-064, P-065]
- Shortcuts: 41 action rows, each a key-capture button; "reset all" link [P-160, P-161, S-173]
- New by spec: Engine status (state, version, memory, sessions, "Stop") [N-002]; "Run Playdown as Engine", switch [N-003]; "Start at login", switch [N-004]; "Hapus riwayat CPU/RAM" (clear history), button [N-028]; Claude Code check: installed, version, login [N-040]
Fix: "Terminal & agents" is one long scroll in a 560 px modal; no search; last tab forgotten; Esc does not close; long muted paragraphs; two mechanisms for Claude limits, each with Connect, Log in, Check again; no confirm for uninstall quota-axi, remove account, reset all; more than 8 accounts dropped silently; Log in closes Settings; one switch for four notification kinds; emoji in theme buttons, raw swatch names, lower-case links.
### Meters
- Entry: rail icon, palette, status chip "CPU {n}% · RAM {x}/{y} GB" + "Busy" (70%) / "Critical" (90%) [S-029, S-229, P-101]; reads only while visible [P-105]
- "Computer": CPU ring (percent, "N cores"), memory ring ("a/b GB", macOS pressure); "CPU, last 2 min" sparkline with hover value [P-106..108]
- "Top processes" (folded by default): sort CPU / RAM, 10 rows name, app, CPU, memory; "✕" → "Kill?" → quit; "Force" → "Force?"; two error toasts [P-109..112]
- "Accounts": "Refresh", "Manage"; empty "No account connected…" + "Connect in Settings"; card with name, folder tag, email · plan, badge (Live, Waiting, Reading, Stale, Setup, Keychain, Busy, Log in, Unavailable) [P-113..115]
- Limit bars "5-hour", "Weekly": "x% left/used", time marker, "resets in …", spend, outlook; card actions "Log in to X", "Open Settings"; footer "updated Ns ago"; "Terminals" with model, context bar, cost "Estimate" [P-116..119]
- "Sessions": "Claude Code, last 6 h", grouped by folder; "Weekly limit reached · resets in …" [P-120, P-121]; by spec: whole-computer graphs for system, engine, desktop, all agents (place not specified) [N-026]
Fix: kill button is a "✕"; after "Log in" the user must press Refresh; sparkline is the only history.
### Keep awake (macOS)
- Cup in the status bar; label "Awake", "Awake · agents", "Agents", "Awake 1h 20m"; filled while holding the Mac awake [S-233, P-091]
- Menu: "While agents are working" (lets go 5 min after the last agent), "For 1 hour", "For 2 hours", "For 4 hours", "Until I turn it off", "Keep the screen on too", "Off"; same for all windows [S-234, P-092..094]
- Palette action toggles Off ⇄ "Until I turn it off" [S-235, P-095]; toast "Keep awake failed: …" [P-096]; by spec the choice is saved in the engine [N-037]
Fix: only in the status bar, never in Settings; choice lost at restart.
### Remote and pairing
- "Remote access" switch, port 7423; start error "playdown-remote did not start (port in use?)" [P-061, P-063]; removed rows: companion install, stopped/start again, version/update, arguments, connected companions, bridge socket [P-062, P-064, P-065, P-069..071, N-051, N-052]
- HTTPS via Tailscale: switch, first-time confirm "Turn on HTTPS?", states setting up / URL + "Copy" / error [P-066, P-067]
- One-time link and QR (collapsible, open when nothing is paired): text QR, URL + "Copy"; its Wi-Fi tab is removed [P-068, N-049, N-050]; without Tailscale show a reason instead of a QR [N-020]
- Telegram: today only an argument; by spec a real setting [P-072, N-036]
- "Pair a device…" → dialog "Pair a device": "In a browser" (QR, 6-digit code, URL) or "In the Playdown app" (QR, code, addresses with "Tailscale, encrypted" badge); footer "Open for m:ss · more than one device can be paired" [P-073..077]
- Approve: "Let this device in?", name (platform), large confirmation number, "Deny" / "Approve", access "Do everything" / "Look only"; outcome lines; closed reasons + "Open again", "Done" [P-078..081]
- Paired list: name; App or Browser · platform · HTTPS / Tailscale · last seen; access "Everything" / "Look only"; "Rename" (max 48); "Remove" with confirm; save warning [P-082..086]
- What a device causes here: opens, closes, renames, interrupts tabs; opens a folder as a new window; starts an agent login; uploads (8 MB, 3 days); reads plan limits [P-088..090, S-014, S-277]; phone messages and answers appear in the chat unmarked [C-142]
Fix: Telegram hidden in "Advanced" with the token in a plain field; pairing and one-time link side by side with four address kinds; closing the dialog ends pairing and requests need it open; QR drawn as text; nothing marks what a device did.
### Agent setup (beta)
- Opens as a tab "Agent setup" from the rail or palette [P-122, S-031, E-030]; scope "Global" / "Project: {name}"; "Refresh"; read-error band [P-123..125]
- Kinds with counts: Skills, Rules, Subagents (read-only); three empty texts; "Show all agents" checkbox; notes with one fix button; "Also read by the agents" list; legend "● reads it ○ does not ≠ reads a copy with different content ? not known" [P-126..131]
- Matrix item × agent (Claude Code, Codex, OpenCode, Copilot CLI, Antigravity); cell click adds or removes; row details with places, tags, "Open", "Reveal in Finder", preview [P-132..134]
- Row actions: compare copies, keep one, "Edit…", "Give to all agents shown…", "Delete…", "Update from its repository…", "Copy to the shared folder…"; group "Managed by Claude Code (N)" [P-135..142]; compare opens a diff tab [E-102]
- Change flow: plan dialog (steps, "Read by afterwards", "No longer read by", warnings); blocked reason; unsaved-file guard; "files changed in the meantime"; result toast; 50 backups without UI; size-limit notes [P-143..149]
- Rule editor: "Add a rule" (title, text, "For" checkboxes per agent), edit (title fixed), "Discard what you typed?" [P-150..152]
- Install from a repository: address + "Fetch"; trust warning; skill checkboxes with tags; read SKILL.md and files before install; "Replace the installed copy"; "Install N skills"; six fetch errors [P-153..159]
Fix: states are tiny signs with the legend at the bottom; backups cannot be restored; a rule cannot be renamed.
### Updates and command line
- "Command line": "Install" / "Installing…", badge "Installed" + path, "Uninstall" (no confirm), inline errors [P-011..013]
- "Updates": "vX", "Check for update" (only on click); toast "Playdown is up to date (vX)."; "Update to vX" / "Updating…"; "Restart to finish"; confirm "Restart into vX?"; Linux "Copy command"; other installs "Open the download page"; four error texts [P-017..024, S-209, S-210]; by spec an engine update waits until no session is open or the user agrees [N-039]
Fix: no progress, cancel or release notes; never a hint that a version exists; restart confirm counts one window only; `--help` promises files.
### System states, dialogs, toasts
- Engine: starts by itself, failure shows reason + retry [N-001]; turning Engine mode off asks while something works [N-005]; menu bar icon in Engine mode with "Stop engine" [N-006]; stop needs a confirm when sessions work [N-007]
- Connection states: disconnected, crashed, needs restart, older engine, folder access refused [N-012..016]; disk full notice [N-017]; engine data damaged or from a newer version [N-019]; first start copies old app data once [N-038]; notifications only while the desktop is open [N-055]; Linux and Windows stay on the old app [N-056]
- Unsaved work at quit: today no prompt [E-048]; actions that never confirm: kill terminal, close tab, close window, quit, replace folder [S-211]
- Prompt dialog: title, optional detail, input or text area, "Cancel" + named button [S-203, P-004]
- Confirmations: Delete ("Move … to Trash?"), Close Folder, Disconnect, Remove worktree [S-205..208]
- Toast: bottom centre, one at a time, kinds error and ok, 4 s, one line [S-025, P-003]; texts for explorer, upload, save, JSON, worktree and PR, server, terminal split, chat/terminal switch, keep awake [S-212..220]
- Notifications: "Agent needs input", "Agent finished", "Command failed (exit N)" / "Command finished" (commands over 10 s; exit 130 skipped); body = tab name; one switch; permission asked at first use [S-221..224, P-097..100, C-024]
Fix: toast has no close or action button and cuts long errors; app shortcuts stay active behind the prompt; clicking a notification does nothing; a refused permission is not shown.

## 3. Shortcuts
| Keys | Command | ID |
|---|---|---|
| ⌘O | Open folder | S-124 |
| ⌘P | Quick open (find file) | S-125 |
| ⌘⇧F | Search in files | S-126 |
| ⌘⇧P | Command palette | S-127 |
| ⌘S | Save file | S-128 |
| ⌘G | Go to line (edit mode only) | S-129 |
| ⌘E | Toggle edit / preview | S-130 |
| ⌘B, ⌘⇧O | Collapse / expand the sidebar, show / hide Outline | S-131, S-132 |
| ⌘W, ⌘⌥W, ⌘⇧W | Close tab, close other tabs, close all tabs | S-133..135 |
| ⌘\ | Split right; in the terminal: add a pane | S-136 |
| ⌃Tab, ⌃⇧Tab | Next, previous tab | S-137, S-138 |
| ⌘⌥→, ⌘⌥← | Focus next, previous group; in a split terminal: pane | S-139, S-140 |
| ⌘=, ⌘-, ⌘0 | Zoom in, out, reset | S-141..143 |
| ⌥⇧F, ⌘⇧M | Format JSON, Minify JSON | S-144, S-145 |
| ⌃`, ⌘T | Toggle terminal, new terminal session | S-146, S-147 |
| ⌘⌥↓, ⌘⌥↑ | Next, previous terminal session | S-148, S-149 |
| ⌘X | Close terminal session (terminal focused) | S-150 |
| ⌘J, ⌘⌥J, ⌘⇧\ | Focus terminal / editor, switch terminal pane, unsplit terminal | S-151..153 |
| ⌘⇧A | Toggle annotate mode | S-154 |
| ⌘, | Open settings | S-164 |
| not set | Browse skills; Pull requests; Agent setup; Meters; Voice input; Keep awake; New Claude session (chat UI); Resume Claude session…; Show Claude session as chat UI / terminal | S-155..163 |
| ⌘1–⌘9 (fixed) | Select tab n of the active group | S-165 |
| ⌘F (fixed) | Find in the editor or markdown preview | S-166 |
| ⌃C in a chat (fixed) | Stop the turn, clear the box, arm exit, exit | S-167 |
| ⌘C, Enter, ⌘⌫ / Delete, Esc in the tree (fixed) | Copy paths, rename, delete, clear selection | S-168 |
| ⌘⇧N (fixed, menu) | New window | S-169 |
| Right ⌥ hold or tap, Esc (fixed) | Voice start / stop, cancel | S-170 |
| Enter, Esc, ⌘↵ in a prompt | Submit, cancel, submit multi-line | S-171 |
| ⌘↵ in PR and Skills pickers | Open on GitHub; type `/name` | S-172 |
| ↑ ↓, Enter, Esc in pickers | Move, choose, close | S-101 |
| Enter, ⌘↵, Esc in the resume picker | Open as chat, open in a terminal, close | C-008 |
| Enter, Shift+Enter, Esc in the message box | Send, new line, stop the turn | C-097, C-099 |
| ↑ on first line, ↓ on last line | Earlier, later messages | C-102 |
| Shift+Tab in the message box | Cycle mode Manual > Accept edits > Plan > Auto | C-114 |
| ↑ ↓, Enter or Tab in "/" and "@" menus | Move, insert | C-103, C-105 |
| 1, 2, 3 on a request card; Enter, Esc in the reason field | Answer; send, go back | C-090, C-092, C-094 |
| Esc or ⌃C on the picture overlay | Close | C-034 |
| ⌘-click in a chat | Open address in browser, path in file manager | C-134 |
| F3, ⇧F3, Enter, ⇧Enter, Esc, ⌘⇧L, ⌘D in find | Next, previous, close, select all matches, next occurrence | E-057 |
| ⌘/, ⌥↑↓, ⇧⌥↑↓, ⌘⇧K, ⌘Enter, ⌘[ ⌘], Tab ⇧Tab, ⌘I, ⌃L, ⌘⇧\, ⌘U, ⌘Z ⌘⇧Z | Comment, move line, copy line, delete line, blank line, indent, select parent, select line, matching bracket, undo selection, undo/redo | E-059 |
| ↵, ⇧↵, Esc in find in preview | Next, previous, close | E-081 |
| ⌘↵ in the note prompt and rule editor | Add, save | E-116, P-150 |
| Settings ▸ Shortcuts | Rebind ("Press keys…", Esc cancels), "reset all"; default lists by group; nine actions "not set" | S-173, P-160..166 |
| Rule | All by keyboard; old shortcuts kept unless replaced on purpose | N-041 |

Fix: off macOS ⌃`, ⌃Tab, ⌃⇧Tab can never match; ⌘1–9, ⌘F, ⌘⇧N and tree keys are not rebindable; no conflict warning, no per-shortcut reset or clear; tooltips and hints show default macOS keys after rebinding; ⌘X kills a terminal; Enter in the tree renames; ⌘↵-only actions.

## 4. Menu commands
- Playdown (macOS): About, Services, Hide, Hide Others, Show All, Quit [S-005]
- File: New Window ⌘⇧N — Close Window [S-006]
- Edit (macOS): Undo, Redo — Cut, Copy, Paste, Select All [S-007]
- Window (macOS): Minimize — Close Window [S-008]
- File tree row: [Open in Browser] · [Reveal in Finder] · Copy Path · Copy Relative Path — Rename… · New File… · New Folder… — [Compare with Selected] · Select for Compare · [Diff vs HEAD] — Delete (red) [S-066..077]
- File tree multi-selection: "Copy {n} Paths" — "Delete {n} Items" (red) [S-078]; tree background and root header: no menu [S-079]
- Editor tab: Close, Close Others — Close All [S-091, E-022]
- Terminal ＋: New terminal ⌘T · New Claude session (chat UI) — New Claude session (terminal) · Resume Claude session… [S-243]
- Local terminal tab or pane header: Rename…, [Hide from split] — [Show as chat UI / Show as chat UI (when Claude is idle)] — Kill (red) [S-253]
- Chat tab or pane header: Rename…, [Hide from split] — Show as terminal / Show as terminal (when Claude is idle), [Copy session id] — Kill (red) [S-254, C-022]; server terminal tab: no menu [S-255]
- Keep awake cup: While agents are working, For 1 hour, For 2 hours, For 4 hours, Until I turn it off — Keep the screen on too — Off [S-234]
- Chat, web link: [Copy], Open in Browser, Copy Link [C-136]
- Chat, path: [Copy], Open in Playdown or Show in File Explorer, Reveal in Finder, Copy Path; missing path: Copy only [C-137]
- Chat, your message: link or path items, Fork session from here, Copy message; elsewhere the system menu [C-138]
- Composer mode pill: Manual, Accept edits, Plan, Auto, Bypass permissions [C-113]
- Composer model pill: models, "Earlier versions", effort slider, Ultracode switch [C-119, C-121, C-122]
- Terminal view: no custom menu [S-279]; menu widget: stays inside the window, closes on click outside; no Esc, arrow keys, icons, shortcuts or disabled items [S-080]

## 5. v1 open questions
- Launch: reopen windows, tabs and layout, or always the start page [S-011, E-014]
- `playdown <dir>` reacts in the focused window only; `playdown <file>` opens the file [S-012, S-013]
- Close Others / Close All: ask about unsaved tabs or keep them open with a notice; does an emptied group stay or close [S-093, E-012]
- Sidebar: stacked sections or one view at a time; Agent setup as its own tab or a Settings section [S-033, S-031, P-122]
- Drop or keep: character count, tab name in the title bar, one-click theme cycle, status-bar settings button, filled colour title bar [S-226, S-002, S-236, S-237, S-003]
- New default keys ⌘N (new chat) and ⌘⇧H (resume); does ⌘N start a chat or open the new-session menu [S-161, S-162]
- Tree keys (Enter opens, F2 renames, arrows, type-ahead); keep hidden gestures next to buttons: double-click connect, double-click HTML, ⌘-click on a history row [S-062, S-065, S-192, S-058, C-008]
- ⌘W: closes the window when no tab is open; on a session tab closes the tab while the session runs on [S-133, S-008]
- ⌘X stays "end session" and asks while working; an idle terminal with a long-running child needs engine data [S-150, S-256]
- Rebinding: may ⌘⇧N be rebound; forbid duplicate keys or allow "keep both" [S-173, P-160]
- No keyboard way to resize splits or the dock; no key for split down or side by side [E-010, E-071]
- History: full-text search and all folders need the engine to read transcripts; modal or tab page [C-004..006]
- New chat may pick its folder until the first message [C-003]
- PR check-out: paste the review prompt into the terminal or only copy it; worktree form option "start an agent terminal" [S-179, S-174]
- Servers: folder browser, remove recent hosts, Tailscale refresh, disconnect asks when terminals would end [S-046, S-192, S-194, S-199]
- Session Detail: actions (open, rename, end, copy session id) are not in the spec [N-021]
- Spec strings are Indonesian ("Tetap jalan di belakang", "Engine perlu di-restart", server CPU/RAM message): draw the UI copy in English? [N-008, N-014, N-027]
- Idle pause: hidden as the spec asks, or a quiet line; rewound branches: a line only or a switcher [C-151, N-031, C-049]
- Mermaid in chat replies: draw it, or code block with "Open as diagram" [C-038]
- Per-turn cost and limit/login banners depend on what the engine can report [C-046, C-126, C-127]
- Long history: "Load earlier messages" button or load on scroll [C-148, N-033]
- Stop for one background agent, workflow or command: the engine contract has no such operation [C-085, C-073]
- Requests: several at once with "1 of 3" and any-order answers; a line left when a request closes (which device answered needs the engine); visible line for unsupported requests [C-086, C-095, C-096]
- Draft kept with the session after its tab closes; picture viewer still closes on Ctrl+C? [C-109, C-034]
- Terminal: add output search, links, context menu, clear; keep the number prefix, "UI" chip, bottom-dock side list, bundled font [S-279, S-245, S-240, S-273]
- Toasts: durations, how many at once, Undo for Trash and move [S-025, S-212]
- Search: add case, whole word, regex, include, exclude, lasting results; replace in files stays out; one "Go to" overlay or three pickers [S-106, S-101]
- Git: read-only Changes list (no stage, commit); which diff tools; revert from the gutter [E-156, E-108, E-065]
- Opening or dropping a folder never replaces the open workspace: new workspace tab, new window, or ask [S-039, S-087]
- Tree: inline fields instead of prompts, show hidden folders greyed, git letters need engine status per file [S-041, S-053, S-057]
- Drop the unreachable JSON preview; JSON colours for `.jsonc` and `.json5` [E-083, E-034]
- View mode per file instead of per group; a task-list tick writes to the file [E-070, E-074]
- Notes: anchor to the quote, allow editing, keep notes after sending (marked sent), choose the target session [E-126, E-129, E-121]
- Voice: silent cancel or a notice, mic button in the message box, editor counts as a text field, remove model and engine [E-138, E-142, P-052, P-054]
- Updates: optional daily check versus "only on click" and no telemetry [P-017]
- Engine mode label ("Run Playdown as Engine" or plain words); where whole-computer graphs and the status-bar meters switch live; history length unspecified [N-003, N-026, P-028]
- Settings shape: tab page with sections and search, or a modal; one notification switch or four [P-001, P-002, P-025]
- Remote: keep or drop the one-time link; pairing goes on when its dialog is hidden; Telegram card with token field and test message [P-068, P-074, N-036]
- Accounts: one Claude Code row for login, status line and limits; Log in keeps Settings open; confirm before uninstall, disconnect, remove [P-046..050, P-043, P-030]
- Agent setup: restore from backups, rename a rule, words instead of signs in the table [P-148, P-151, P-131]
