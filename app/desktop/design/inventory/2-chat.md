# Claude Code chat: feature inventory (Playdown Tauri desktop, v0.41.1)

Derived from code only; the app was not run. Paths without a folder are in `src/lib/claude-ui/`. `Panel` = `src/lib/components/TerminalPanel.svelte`; `tstore` = `src/lib/stores/terminal.svelte.ts`; `rs/` = `src-tauri/src/`.
"Unsure" marks what the code alone does not settle. The UI calls this surface "chat UI"; there is one view, `ClaudeView`, hosted as a session in the terminal panel. No quick reply chips, message search, transcript export, message editing in place, or thumbs up/down exist in the code read.

## 1. Opening, resuming, closing a chat

| ID | Feature | Where / how reached | States and details | Source |
|---|---|---|---|---|
| C-001 | New chat | ＋ in the terminal header > "New Claude session (chat UI)"; command palette "New Claude session (chat UI)" | Menu order: "New terminal  ⌘T", "New Claude session (chat UI)", "New Claude session (terminal)", "Resume Claude session…". Opens the terminal panel if closed. The `claude` process starts only with the first message (or earlier warm-up, see below). No default key; assignable in Settings | Panel:42-51; App.svelte:275; stores/keymap.svelte.ts:89,135; store.svelte.ts:56-78 |
| C-002 | New Claude session in a terminal instead | Same ＋ menu > "New Claude session (terminal)" | Runs the "Agent command" setting (default `claude`) | Panel:47; Settings.svelte:755-763 |
| C-003 | Which folder a chat runs in | Implicit | The window's open folder, else the home folder. No folder picker. If the window shows only a server folder: toast "Claude UI sessions run on this computer. Use a terminal for server folders." | store.svelte.ts:46-52 |
| C-004 | Resume picker | ＋ > "Resume Claude session…"; palette, same label (no default key) | Modal over the app. Placeholder "Resume a Claude session…". Sessions of the open folder only, newest first; back end lists at most 200, UI shows at most 100 | ClaudeHistoryPicker.svelte:26-50,81-109; rs/claude_history.rs:19,242-275 |
| C-005 | Resume picker: row content | In the picker | Title, chip "open" if already open as a chat here, relative age ("just now", "5m ago", "3h ago", "2d ago", else a date) and " · last prompt" when it differs from the title. Title order: user-set title > Claude's own title > first prompt > "Untitled session" | ClaudeHistoryPicker.svelte:95-97; tools.ts:156-163; rs/claude_history.rs:198-206 |
| C-006 | Resume picker: search | Type in the field | Fuzzy match on title + last prompt only, not on message text | ClaudeHistoryPicker.svelte:41-50 |
| C-007 | Resume picker: states | In the picker | "Loading…"; the error text; "No sessions match"; "No Claude sessions in this folder yet" | ClaudeHistoryPicker.svelte:100-106 |
| C-008 | Resume picker: keys | In the picker | ↑/↓ move, hover selects, Enter or click opens as chat, ⌘/Ctrl+Enter or ⌘/Ctrl+click opens in a terminal (`<agent command> --resume <id>`), Esc or backdrop closes. Footer: "↵ open in chat UI · ⌘↵ open in terminal · Esc close" | ClaudeHistoryPicker.svelte:56-78,108; store.svelte.ts:99-103 |
| C-009 | Resuming an already open session | Picker | Focuses the existing chat tab instead of opening a second one | store.svelte.ts:57-65 |
| C-010 | Reading a past conversation | Automatic after resume, switch or fork | "Loading conversation…" centered. Reads the last 6 MB of the transcript; if cut, "Earlier messages are not shown." at the top (no way to load more). Rewound branches are dropped. Failure (e.g. "Session transcript not found.") shows as a red line at the end of the chat | ClaudeView.svelte:197-201,265-267; session.svelte.ts:146-170; rs/claude_history.rs:18,566-591; model.svelte.ts:784-803 |
| C-011 | Empty chat | New chat with no turns | "New Claude session" / "in {folder}" / "Type a message below. Claude Code runs on this computer with your usual settings." | ClaudeView.svelte:202-208 |
| C-012 | Ended session placeholder | Row whose session object is missing | "This session has ended." | ClaudeView.svelte:282-284 |
| C-013 | Fork session from a message | Right-click one of your messages > "Fork session from here" | New tab titled "Fork: {name}" (max 60 chars) in the same folder, conversation up to the reply before that message, and the message text put back in the message box for editing. Forking the first message gives an empty chat with the text. Pictures are not carried over. Offered on normal messages only, not on slash-command lines | ClaudeView.svelte:36-53; store.svelte.ts:80-96; fork.ts:15-24 |
| C-014 | Fork refusals | Toast | "What came before this message is not loaded, so a fork would lose it. Fork from a later message." / "Send a message first: this session has nothing to fork yet." | store.svelte.ts:86-91 |
| C-015 | Exit Claude Code | `/exit` or `/quit` + Enter, or Ctrl+C twice on an empty box | Works mid-turn too. Ends the process; the same tab becomes a plain shell in the same folder. Toast (6 s) if resumable: "Claude Code closed. To go on with this chat, run claude --resume here." | Composer.svelte:178,190-219; store.svelte.ts:125-134 |
| C-016 | Close (kill) a chat | × on the tab; tab menu > "Kill" | No confirmation, also while working. Kills the process and everything it started. ⌘X/Ctrl+X closes a terminal, but not while you type in a chat | Panel:117,230-240; App.svelte:371-373; rs/claude_session.rs:70-126,478-487 |
| C-017 | Chats are not reopened after a restart | Unsure (no code found) | No code that saves or restores open chat tabs was found; the transcript stays in Claude Code's files and the resume picker | tstore (whole file) |

## 2. The chat as a tab / pane (chat-specific parts)

| ID | Feature | Where / how reached | States and details | Source |
|---|---|---|---|---|
| C-018 | Tab badge | Terminal tab | Badge "UI", tooltip "Claude chat UI" | Panel:227 |
| C-019 | Tab status | Tab, split pane header, status bar counts | idle hollow dot; working spinner; blocked pulsing red dot (a request waits); done green dot (finished while not looked at). Working includes starting, background agents, and up to 3 s after an agent ends while Claude picks it up; a background command alone (dev server) does not count | Panel:204-212; session.svelte.ts:112-136; tstore:264-280; StatusBar.svelte:21-39; app.css:1778-1805 |
| C-020 | Tab title | Automatic | "Claude" at first, then the first line of the first prompt (60 chars, not for slash commands), then Claude Code's own title once written (asked for at 1.5, 4, 9, 15 s after a turn, again after later turns) | session.svelte.ts:249-252,389-412; rs/claude_history.rs:216-238 |
| C-021 | Rename | Double-click the tab, or tab menu > "Rename…" | Dialog "Rename terminal", placeholder "e.g. verifier". A given name wins over automatic titles; an empty name goes back to the automatic one | Panel:26-37,109,222; tstore:346-354 |
| C-022 | Tab context menu of a chat | Right-click tab or pane header | "Rename…"; "Hide from split" (only in a split); "Show as terminal" or "Show as terminal (when Claude is idle)"; "Copy session id" (only once it has one); "Kill" (red) | Panel:105-118 |
| C-023 | Chat in a split | Split button or drag a tab into the panel | A chat can be any pane, next to terminals or other chats; 22 px pane header with status and title, focused pane marked. Click anywhere in the chat makes it the active session | ClaudeView.svelte:166-175; Panel:138,362-388 |
| C-024 | System notifications | When the window is not focused or the chat not visible, if Settings > "Notify when a background agent needs input / finishes" is On (default) | "Agent needs input" when a request waits, "Agent finished" when done; body = tab title | tstore:275-279; Settings.svelte:741-747 |

## 3. Chat to terminal and back

| ID | Feature | Where / how reached | States and details | Source |
|---|---|---|---|---|
| C-025 | Show chat as terminal | Chat-bubble button in the panel header (lit while a chat is active, tooltip "Show this Claude session as a terminal"); tab menu; palette "Show the Claude session as chat UI / as terminal" | Stops the chat process, then runs `<agent command> --resume <id>` in the same tab and folder. Toasts when refused: "Send a message first: this session has nothing to continue yet." / "Claude or one of its agents is working. Wait until it ends (or stop it), then try again." An unsent fork cannot be moved (first toast) | Panel:284-296; store.svelte.ts:105-123,174-177; session.svelte.ts:119-121; App.svelte:277 |
| C-026 | Show terminal as chat | Same button (only shown when the active local terminal runs Claude Code, tooltip "Show this Claude session as chat UI"); tab menu "Show as chat UI" / "Show as chat UI (when Claude is idle)" | Toast "Switching to chat UI…" up to 15 s while the terminal's claude exits (forced after 5-10 s), then the conversation loads in the same tab. Keeps the terminal title. Double click is ignored | store.svelte.ts:136-172; Panel:53-103; rs/term_claude.rs:238-311 |
| C-027 | Switch failures | Toast | "No Claude Code session is running in this terminal." / "Claude is working. Wait until the turn ends (or stop it), then try again." / "The terminal was closed, but its Claude Code did not exit, so the chat was not started." | rs/term_claude.rs:53-54,250-255 |
| C-028 | Where switching is available | Implicit | Local terminals on macOS and Linux; not server terminals, not Windows. Relies on Claude Code's undocumented session record: if missing, the button is not shown | rs/term_claude.rs:1-20,512-520; Panel:84-85 |

## 4. Message list: turns and message rows

| ID | Feature | Where / how reached | States and details | Source |
|---|---|---|---|---|
| C-029 | Your message | List | Right-aligned tinted bubble, max 85% width, plain text (markdown not rendered). Everything else is flush left, column max 860 px | ClaudeView.svelte:224-244; claude-ui.css:95,127-139 |
| C-030 | Copy your message | Icon under each of your messages; also right-click > "Copy message" | Tooltip "Copy message", becomes a check and "Copied" for 1.5 s. Not shown for an image-only message | ClaudeView.svelte:51,246; CopyButton.svelte:7-26 |
| C-031 | Message time | Under your message | Clock in system format; hover gives the full date and time with seconds | ClaudeView.svelte:247; tools.ts:300-304 |
| C-032 | Day dividers | Between turns | "Today", "Yesterday", or e.g. "Mon, 5 Jan" (year if not this year). The first message gets one only if it is not from today | ClaudeView.svelte:211-212; tools.ts:308-320 |
| C-033 | Pictures on a message | Above the message text | 72×72 thumbnails (max 8 kept), tooltip "Open full size"; more, or not readable, shown as chip "🖼 N" | ClaudeView.svelte:225-234; model.svelte.ts:83,628-633 |
| C-034 | Full-size picture | Click a thumbnail | Dark overlay over the window; click, Esc or Ctrl+C closes. No zoom, save or next/previous | ClaudeView.svelte:176-181,128,287-294 |
| C-035 | File chips on a message | Above the message text | For files a phone attached (saved under `playdown-uploads`): icon + name; click opens the file manager at the file, tooltip "Show in folder: {path}". The "Attached file:" line is hidden from the text | ClaudeView.svelte:235-240; tools.ts:261-270 |
| C-036 | Slash command line | List | A command you ran shows as a quiet line, not a bubble; no time, copy or fork | ClaudeView.svelte:220-221; model.svelte.ts:406-415,634-638 |
| C-037 | Command answered by Claude Code itself | List | Divider "Switched to {model}", "Effort: High", "Ultracode on"/"Ultracode off" (hover for the full text); any other quick reply (under 1 s, text only) shows as command line + muted note | ClaudeView.svelte:210-218; tools.ts:180-199 |
| C-038 | Reply text | List | Markdown: headings, lists, tables, quotes, task lists, code with syntax highlighting (loaded late), links. Raw HTML off. Bare domains such as CLAUDE.md are not linked | Rows.svelte:13-14; Markdown.svelte:14-19; src/lib/markdown/render.ts:33-53 |
| C-039 | Reply streaming | While Claude writes | Text grows live with a ▍ cursor after the last block | Rows.svelte:14; claude-ui.css:219-223; model.svelte.ts:499-521 |
| C-040 | Thinking | Collapsed row | "Thinking…" while streaming, then "Thought" or "Thought for 12s"; click to unfold the text (scrolls at 320 px), which can be empty | Rows.svelte:15-21 |
| C-041 | Compacted conversation | Collapsed row | "Conversation compacted"; unfolds to the summary when there is one. No "compacting…" progress state | Rows.svelte:24-28; model.svelte.ts:435-438,582-588 |
| C-042 | Notices | Muted line in the list | Levels info (ⓘ, faint), warn (amber), error (⚠, red). Sources: Claude Code's informational lines, permission denied (warn), API retry (warn), API error (error), local command output ("(no output)" if empty) | Rows.svelte:22-23; claude-ui.css:246-269; model.svelte.ts:471-487,589-593 |
| C-043 | Stopped turn | Notice | "Stopped." | model.svelte.ts:622-626,663-664 |
| C-044 | Failed turn | Red notice | "Stopped: turn limit reached.", the error text(s), or "The turn ended with an error." | model.svelte.ts:660-668 |
| C-045 | Background task ended | One quiet line with a green/red dot | "Agent “x” finished / failed / stopped", "Command “x” finished / Exit code N", "Workflow “x” completed / failed / stopped / killed", "Task …". Once per task | Rows.svelte:29-35; workflow.ts:219-246; model.svelte.ts:253-269 |
| C-046 | Turn footer | Under a finished turn | "09:15 · 42s · $0.31 total" (end time, duration, the session's running cost total); hover gives the full date. Parts that are unknown are left out | ClaudeView.svelte:252-259 |
| C-047 | Working indicator | End of the list | Spinner + "Working…" while a turn runs and nothing waits for you. No elapsed time or token count | ClaudeView.svelte:262-264 |
| C-048 | Claude continues by itself | List | When a background agent reports back, Claude starts a turn with no message of yours above it | model.svelte.ts:181-196,440 |
| C-049 | Rewound branches | History | Only the current branch is shown; no UI to see or switch branches | model.svelte.ts:781-803 |

## 5. Scrolling and orientation

| ID | Feature | Where / how reached | States and details | Source |
|---|---|---|---|---|
| C-050 | Follow new output | Automatic | Sticks to the bottom; only scrolling up releases it; within 40 px of the end, or sending a message, follows again | ClaudeView.svelte:54-82,129-137 |
| C-051 | "Latest" button | Floating pill, bottom center, when not following | Down arrow + "Latest", tooltip "Jump to the latest message and follow new output". No count of new messages | ClaudeView.svelte:189-194 |
| C-052 | Pinned message | Top of the list | Your latest message scrolled out of view stays pinned (2 lines max), pushed out by the next one. Click scrolls to it, tooltip "Go to this message". Reads "🖼 Picture" or "Attached files" without text | ClaudeView.svelte:84-123,184-188 |

## 6. Tool cards

| ID | Feature | Where / how reached | States and details | Source |
|---|---|---|---|---|
| C-053 | Card anatomy | List | Header button: state, bold verb, mono detail (one line, cut), notes, chevron. State: spinner running, ● green done, ✕ red error (red border), ○ stopped or no result. Click folds/unfolds | ToolCard.svelte:70-99; claude-ui.css:272-365 |
| C-054 | Open by default | Automatic | Edit, MultiEdit, Write, TodoWrite, ExitPlanMode, AskUserQuestion when top level; all others, and everything inside an agent, start folded | ToolCard.svelte:12-14 |
| C-055 | Verbs | Header | Bash, Bash output, Stop shell, Read, Write, Edit, Edit notebook, Search, Find files, Fetch, Web search, Update todos, Agent, Skill, Plan, Question, Workflow; other tools by their own name | tools.ts:25-45 |
| C-056 | Input while streaming | Open card | Raw partial JSON until the input is complete | ToolCard.svelte:103-104 |
| C-057 | Long output | Any text output | First 14 lines, then "Show N more lines" (one way, cannot fold back); the box scrolls at 480 px | ToolCard.svelte:43-48,62-68 |
| C-058 | Bash | Card | Detail: description or command. Body: `$ command`, then stdout + stderr (red if failed). No separate exit code | ToolCard.svelte:35-41,105-107; tools.ts:58-60 |
| C-059 | Edit / MultiEdit | Card | Diff with +/- gutter and @@ hunk lines (no line numbers, no word diff, no syntax colors); before the result: old then new text. First 60 lines, then "Show N more lines". Error text below if it failed | ToolCard.svelte:108-118; tools.ts:105-136 |
| C-060 | Write | Card | File path line, then the content as added lines (a real diff when Claude Code sends one) | ToolCard.svelte:109; tools.ts:134 |
| C-061 | Read | Card | Path, "N lines" note in the header; body only shows the path and "from line N" (file content is not shown), or the error | ToolCard.svelte:92-94,150-153 |
| C-062 | Update todos | Card | "N items"; list with ✓ completed (struck through), ▸ in progress (bold, active wording), ○ pending | ToolCard.svelte:59,119-124 |
| C-063 | Search / Find files / Web search / Fetch | Card | Detail: pattern "in path" / pattern / query / url. Body: output only | tools.ts:70-81; ToolCard.svelte:154-159 |
| C-064 | Plan (ExitPlanMode) | Card | The plan as markdown and the first line of the outcome | ToolCard.svelte:142-144 |
| C-065 | Question (AskUserQuestion) | Card | Question texts and the raw answer text; options not listed | ToolCard.svelte:145-149 |
| C-066 | MCP tools | Card | Verb = tool name with spaces, detail = server name. Body: input as JSON + output | tools.ts:51-54; ToolCard.svelte:154-159 |
| C-067 | Any other tool | Card (Skill, Edit notebook, Bash output, Stop shell, unknown tools) | Detail: skill name, notebook path, or the first text input. Body: input as JSON + output | tools.ts:89-96; ToolCard.svelte:154-159 |
| C-068 | Pictures in tool results | Inside output | Shown as the text "[image]" | protocol.ts:105-115 |
| C-069 | Hidden tool | - | ToolSearch calls are never shown | tools.ts:20-23 |
| C-070 | Background status chip | Header of a non-agent card started in the background | The raw status word from Claude Code (e.g. started, progress, completed) | ToolCard.svelte:91; model.svelte.ts:456-457 |

## 7. Subagents

| ID | Feature | Where / how reached | States and details | Source |
|---|---|---|---|---|
| C-071 | Agent card | List | Verb "Agent", detail "type · description". While running and folded, a second line shows its current step ("Read: src/app.ts" or "Starting…") and the header a running clock | ToolCard.svelte:21-24,85-99; tools.ts:272-282 |
| C-072 | Agent card open | Click | Folded "Prompt" (markdown); the agent's own rows nested with a left rule (tools, text, nested agents); then its report as markdown (scrolls) | ToolCard.svelte:125-141 |
| C-073 | Background agent states | Header chip | "running", "done", "failed", "stopped", "no result"; duration; after the end "12.3k tokens · 8 tool calls · 1m 5s". Body text "Working in the background. Its report appears here when it finishes." / "This transcript has no report from the agent." | ToolCard.svelte:18-32,87-91,136-141; tools.ts:284-296 |
| C-074 | Agent's work from history | Open a finished agent card | "Loading the agent's work…", then read from its transcript; nothing shown if not found | ToolCard.svelte:54-57,131-133; session.svelte.ts:458-479 |

## 8. Workflows

| ID | Feature | Where / how reached | States and details | Source |
|---|---|---|---|---|
| C-075 | Workflow card | List (Workflow tool) | Open by default. Header: state dot or spinner, "Workflow", "name · task id" or "starting…", "N agents · 12m · 212k tokens"; tooltip = script path. A Workflow call that failed without a run shows as a normal tool card | WorkflowCard.svelte:84-93; Rows.svelte:36-39 |
| C-076 | What it does now | Under the header, while running | "{phase or agent}: {newest step}", refreshed every 3 s | WorkflowCard.svelte:28-31,96-98; session.svelte.ts:481-518 |
| C-077 | Phases | One line, click to unfold | "Phase 2 of 5 · Title · next: Title" or "5 phases". Unfolded: chips joined by →, ✓ done, ● now, ✕ failed, ■ stopped, plain to-do, dimmed skipped | WorkflowCard.svelte:100-119; workflow.ts:186-210 |
| C-078 | Agent rows | In the card | Label, type chip, current step or "Done: …" / "Failed: …" / "Stopped", and "48 tools · 212k tok · 13m". Over 4 agents only the last 3 show, with "Show N earlier agents" | WorkflowCard.svelte:25-26,121-136; workflow.ts:212-259 |
| C-079 | Agent row unfolded | Click; opens itself when at most 2 agents run | Outcome, newest steps (current one marked); "Starting…" or "No steps recorded." | WorkflowCard.svelte:44-50,137-145 |
| C-080 | All steps of an agent | "Show all N steps" / "Hide steps" | Numbered scrolling list, scrolled to the end. "Loading…", "Could not read the steps.", "No steps recorded.", "The oldest steps are left out." (limit 1000) | WorkflowCard.svelte:52-59,146-156; rs/claude_history.rs:653,860-873 |
| C-081 | Workflow footer | Bottom of the card | "Started in the background" / "Completed" / "Failed" / "Stopped" / "Not finished in this session", task id while running, "2 running · 3 done · 1 failed", "N tool uses" | WorkflowCard.svelte:61-73,166-172 |
| C-082 | Starting state | Card | "Starting agents…" | WorkflowCard.svelte:162-164 |
| C-083 | Workflow in a resumed chat | Automatic | Rebuilt from the run's files | WorkflowCard.svelte:34-37; session.svelte.ts:531-539 |

## 9. Background bar above the message box

| ID | Feature | Where / how reached | States and details | Source |
|---|---|---|---|---|
| C-084 | Running bar | Only when something runs in the background | "1 workflow running (3 agents) · 2 agents running · 1 command" ("1 command in background" if alone), names or the single agent's current step, and time since the oldest start. Spinner and accent color for agents/workflows; green dot and quiet style for commands only | AgentsPill.svelte:14-42,96-102 |
| C-085 | Running list | Click the bar | Popover: each workflow ("N active") with its live agents or "Between agents…", each agent (step, time), each command ("command", time). A click scrolls to its card. Closes by itself when nothing runs. Not closed by Esc or an outside click. No stop action | AgentsPill.svelte:44-51,60-95 |

## 10. Requests from Claude (card above the message box)

| ID | Feature | Where / how reached | States and details | Source |
|---|---|---|---|---|
| C-086 | Request card, general | Above the message box; "Working…" is hidden meanwhile | One at a time, first in, first shown (no count of others). The message box stays usable and keeps its draft. Takes focus only if you were already in this chat; digits work only with focus in the card and after 0.5 s | ClaudeView.svelte:272-281; PermissionCard.svelte:12-20,82-103 |
| C-087 | Permission: command | Card | "Allow Bash?", `$ full command`, description | PermissionCard.svelte:138-141 |
| C-088 | Permission: file change | Card | "Allow Edit src/app.ts?" with a diff, 40 lines then "… N more lines" (not expandable) | PermissionCard.svelte:142-148 |
| C-089 | Permission: MCP or other tool | Card | "Allow {tool} {server}?"; MCP and tools without a detail show the input as JSON; Claude Code's description if given | PermissionCard.svelte:149-152 |
| C-090 | Permission: answers | Buttons or keys | [1] "Yes"; [click] remembered rule, click only; [3], or [2] if there is no rule, "No, tell Claude what to do instead" | PermissionCard.svelte:96-101,153-157 |
| C-091 | Remembered rule wording | Second button, only if Claude Code suggests one | "Yes, allow all edits this session" / "Yes, and don't ask again for Bash(npm test:*)" / "Yes, and allow access to {folders}" / "Yes, and don't ask again" | tools.ts:165-178 |
| C-092 | Say no with a reason | After "No" | Field "What should Claude do instead? (optional)", "Enter to send · Esc to go back". Shift+Enter new line. Pressing the No button again also sends | PermissionCard.svelte:74-80,159-175 |
| C-093 | Question | Card | "Claude has a question" / "Claude has N questions". Per question: header chip, text, options (label + description), "Other…" field; one or several choices. "Submit answers" (disabled until all are answered), "Dismiss". No digit keys | PermissionCard.svelte:32-65,108-128 |
| C-094 | Plan approval | Card | "Ready to code? Here is Claude's plan:" + markdown (scrolls). [1] "Yes, and auto-accept edits", [2] "Yes, and ask before each edit", [3] "No, keep planning" (then the reason field). 1 and 2 also change the mode | PermissionCard.svelte:91-95,129-136 |
| C-095 | Request withdrawn | Automatic | The card goes when you stop the turn, the process ends, or a phone answers it | session.svelte.ts:274-282,437-441; remote.ts:583-610 |
| C-096 | Unsupported requests | - | Other control requests are refused silently, nothing shown | session.svelte.ts:434; protocol.ts:97-103 |

## 11. Message box

| ID | Feature | Where / how reached | States and details | Source |
|---|---|---|---|---|
| C-097 | Text field | Bottom of the chat | Grows to 240 px. Enter sends, Shift+Enter new line, IME safe. Placeholders: "Ask Claude… ( / commands, @ files, ↑ earlier messages, Shift+Enter new line)", "Claude is working… (Esc to stop)", "Press Ctrl+C again to exit Claude Code" (+ " and stop what runs in the background") | Composer.svelte:221,247-266,324-335 |
| C-098 | Send button | ↑, right | Tooltip "Send (Enter)"; disabled when empty | Composer.svelte:354 |
| C-099 | Stop | ■ button ("Stop (Esc)") in place of Send; Esc in the message box; Ctrl+C | Interrupts the turn and refuses waiting requests | Composer.svelte:256-259,351-353; session.svelte.ts:274-282 |
| C-100 | Writing while Claude works | Message box | You can type, but Enter does nothing and nothing is queued (queueing: see UNMERGED) | Composer.svelte:179 |
| C-101 | Ctrl+C as in a terminal | Anywhere in the terminal panel when a chat is active | 1. stops the turn; 2. clears the box (↑ brings the text back); 3. on an empty box arms exit for 2 s; 4. again exits. Off macOS, selected text is copied instead | App.svelte:327-335; Composer.svelte:190-221 |
| C-102 | Earlier messages | ↑ on the first line, ↓ on the last | Steps through messages sent in this chat plus drafts you cleared; ↓ returns to your draft. Editing one makes it a new draft. /model and /effort are skipped, repeats count once | Composer.svelte:41-110; tools.ts:201-212 |
| C-103 | Slash menu | "/" at the start or after a space | Claude Code's own commands (skills included if it lists them) plus /exit "Exit Claude Code"; fuzzy, 50 max; label + argument hint or description. ↑/↓, Enter or Tab or click inserts with a space (does not run). In the middle of a message Enter sends unless a row was chosen with the arrows | Composer.svelte:112-174,230-246,302-311 |
| C-104 | Slash menu states | "/" | Starts the process to get the list: "Loading commands…" or "No commands". No match: no menu at all | Composer.svelte:155-158,312-314 |
| C-105 | File menu | "@" | Files of the window's open folder, fuzzy, 50 max; inserts "@path ". No match: nothing | Composer.svelte:133-143 |
| C-106 | Paste pictures | ⌘V/Ctrl+V | Chip "🖼 name" with × ("Remove image"). Several allowed; no thumbnail; no size or type check. Pictures only are enough to send | Composer.svelte:268-281,316-322 |
| C-107 | Attach files or drop them on the chat | Not available in v0.41.1 | No attach button; a file dropped on the chat opens as an editor tab, and a dropped folder replaces the window's open folder (see UNMERGED) | App.svelte:121-145; Composer.svelte:337-356 |
| C-108 | Text sent from elsewhere | Voice input, annotation "send to terminal", Skills picker | Inserted at the cursor of the active chat, never sent | ClaudeView.svelte:148-155; stores/voice.svelte.ts:306; AnnotationPanel.svelte:37; SkillsPicker.svelte:76 |
| C-109 | Draft kept | Automatic | While a request card is up and while another tab is shown. Lost when the tab closes or moves to a terminal | ClaudeView.svelte:279-280,157-162 |
| C-110 | Focus | Tab click, ⌘J, new chat, after answering a request | The message box takes the keyboard | ClaudeView.svelte:139-143 |
| C-111 | Warm-up | Opening the model menu or typing "/" | Starts `claude` without sending anything (no cost); tried once per chat | session.svelte.ts:172-180; Composer.svelte:292-296 |

## 12. Permission mode

| ID | Feature | Where / how reached | States and details | Source |
|---|---|---|---|---|
| C-112 | Mode pill | Left under the message box | Shows the current mode; tooltip "Permission mode (Shift+Tab to switch)"; red in Bypass, and the whole box gets a red border | Composer.svelte:299,338-346; claude-ui.css:1050-1058 |
| C-113 | Mode menu | Click the pill | Head "Mode", "Shift Tab to switch". Manual "Asks before edits and most commands"; Accept edits "Edits and deletes project files without asking"; Plan "Explores and presents a plan before editing"; Auto "Runs what it judges lower-risk, blocks the rest, rarely asks"; Bypass permissions (red) "Runs even dangerous commands without asking". Icon each, ✓ on the current; can be changed mid-turn | ModeMenu.svelte:46-74; protocol.ts:122-133 |
| C-114 | Shift+Tab | In the message box | Manual > Accept edits > Plan > Auto > Manual. Bypass is never in the cycle; from Bypass it goes to Manual | Composer.svelte:224-228; protocol.ts:117-120 |
| C-115 | Bypass confirmation | Pick Bypass | "Bypass permissions?" + "Claude will run commands and edit files without asking you first, for the rest of this session. It can delete files or change things outside this folder. Use it only for work you trust. Plan and Manual mode are one click away." [Cancel] (focused) [Bypass permissions] | ModeMenu.svelte:8-19,33-45 |
| C-116 | Mode refused | Red line at the end of the chat | "Could not switch mode: {reason}"; the old mode comes back | session.svelte.ts:284-297 |
| C-117 | Mode changed by Claude | Pill | Follows the mode Claude Code reports when a session starts | model.svelte.ts:429-433 |

## 13. Model, effort, Ultracode

| ID | Feature | Where / how reached | States and details | Source |
|---|---|---|---|---|
| C-118 | Model pill | Next to the mode pill | "Opus 5.5 · high · ultracode" or "Default model"; tooltip "Model and effort" | Composer.svelte:283-297,347 |
| C-119 | Model list | Click the pill | Claude Code's own list (name, description, price if it says so). Until it arrives: Default (recommended), Opus 5.5, Fable 5.2, Sonnet 5.5, Haiku 5.5. Then "Earlier versions": Opus 4.8, Sonnet 4.6, Haiku 4.5 ("Pinned version"). ✓ on the current | ModelMenu.svelte:41-59; tools.ts:214-259 |
| C-120 | Changing the model | Pick one (closes the menu) | Allowed mid-turn. Idle: sent as /model, shows the divider "Switched to …". Before the first message: only the pill changes | session.svelte.ts:299-309 |
| C-121 | Effort slider | In the model menu | 5 stops: Low, Medium, High, Extra high, Max; "Model default" when not set; "Auto" resets. Disabled while working: "Available when Claude is not working." Sent as /effort, which starts the process and adds a divider | ModelMenu.svelte:61-87; tools.ts:230-236; session.svelte.ts:311-315 |
| C-122 | Ultracode switch | In the model menu, only if Claude Code's /effort offers it | "Ultracode  dynamic workflows on every task"; disabled while working | ModelMenu.svelte:11-13,89-104 |
| C-123 | Typed /model and /effort | Message box | Keep the pill in step | session.svelte.ts:266-272 |

## 14. Usage, limits, login, process problems

| ID | Feature | Where / how reached | States and details | Source |
|---|---|---|---|---|
| C-124 | Tokens in context | Right under the message box | "45.2k tokens", tooltip "Tokens in context". The context window size is known after a turn but only phones get a percentage | Composer.svelte:349; model.svelte.ts:141-151; usage.ts:1-7; remote.ts:263-267 |
| C-125 | Cost | Same place | "$0.31", tooltip "Cost of this run" (running total of the process) | Composer.svelte:350; model.svelte.ts:650 |
| C-126 | Rate limits / plan limits | No own UI in the chat | No code for them here: a limit appears only as whatever text or error notice Claude Code sends. Plan limits are in Meters (other area) | model.svelte.ts:417-425,480-484 |
| C-127 | Not logged in | No own UI in the chat | No login button or detection; whatever Claude Code answers is shown as text. "Log in" is in Settings and Meters (other area). What /login does in a chat: unsure | session.svelte.ts:437-454; Settings.svelte:972-973 |
| C-128 | Claude Code not found | Red notice | "Claude Code was not found. Check that `claude` starts in a terminal, then send your message again (↑ brings it back)." | session.svelte.ts:445-450 |
| C-129 | Process ended | Red notice | "Claude Code stopped (exit N)." + last 6 lines of its error output. The next message starts it again and resumes | session.svelte.ts:451-453,209 |
| C-130 | Could not start or send | Red line / notice | "Could not send: …", "Claude Code stopped before it was ready.", "Folder not found: …", "Could not start Claude Code: …", "Could not reach Claude Code: …" | session.svelte.ts:221,257-263; rs/claude_session.rs:313,364,471 |

## 15. Links and paths in the chat

| ID | Feature | Where / how reached | States and details | Source |
|---|---|---|---|---|
| C-131 | Web links | Click | Opens the browser; failure toast "Couldn't open the link: …". A link never navigates the window | links.ts:131-133,219-235 |
| C-132 | Paths look like links | Automatic, 250 ms after text settles | Inline code that is an existing path is accent-colored, tooltip "Click to open it here, ⌘-click to show in the file manager" (Ctrl off macOS); first 60 per text block. Claude is told to write full paths | links.ts:113-126; Markdown.svelte:21-32; rs/claude_session.rs:172-195 |
| C-133 | Click a path | Marked path or markdown link | Opens text files and images in the editor, at the line for `file:12` or `#L12`, and shows the file in the explorer; folders and other files are only shown in the explorer | links.ts:143-193 |
| C-134 | ⌘/Ctrl-click | Any word, link, code or selection, also in tool cards | Web address opens the browser; an existing path opens the file manager at it | links.ts:74-93,135-141,221-233 |
| C-135 | Path problems | Toast | "Not found on this computer: …", "Couldn't open …", "Not shown in the file explorer yet: that folder is not loaded", "Outside the folder open in the file explorer" | links.ts:140,156,161-170 |
| C-136 | Right-click a web link | Menu | "Copy" (if text is selected), "Open in Browser", "Copy Link" | links.ts:196-202,242-257 |
| C-137 | Right-click a path | Menu | "Copy" (if selected), "Open in Playdown" or "Show in File Explorer", "Reveal in Finder" (Windows "Reveal in File Explorer", Linux "Open Containing Folder"), "Copy Path". A path that does not exist: only "Copy" | links.ts:203-209,254; src/lib/reveal.ts:8-12 |
| C-138 | Right-click elsewhere | Menu | On your message: link/path items first, then "Fork session from here", "Copy message". Elsewhere the system menu | links.ts:244-257; ClaudeView.svelte:43-53 |

## 16. Skills picker

| ID | Feature | Where / how reached | States and details | Source |
|---|---|---|---|---|
| C-139 | Browse skills, agents & commands | Palette, same label (no default key) | Modal, placeholder "Search skills, agents and commands…". Row: kind (skill / agent / command), name, description, scope (project / user / plugin name); tooltip = path. Order: project, user, plugins. Fuzzy, name matches first, 100 shown | SkillsPicker.svelte:40-55,98-133; App.svelte:269; rs/skills.rs:153-222 |
| C-140 | Skills picker: actions | Keys or click | Enter or click opens the file in the editor (skill tab named "{skill}/SKILL.md"); ⌘/Ctrl+Enter types `/name ` in the active chat or terminal without running it (plugin items as `plugin:name`; not for agents). Esc closes. Footer "↵ open file · ⌘↵ type /name in the terminal (skills and commands)" | SkillsPicker.svelte:30-95,135-137 |
| C-141 | Skills picker: states | In the picker | "Looking…", "No skills found in ~/.claude/skills or this project", "Nothing matches" | SkillsPicker.svelte:125-133 |

## 17. Phone actions that show up in the desktop chat

| ID | Feature | Where / how reached | States and details | Source |
|---|---|---|---|---|
| C-142 | Phone drives the same chat | Paired phone | Its messages, photos and files appear here; it can answer requests, stop, change mode (Bypass included), model, effort, Ultracode, and open, resume or fork chats, which open a tab here. Nothing on the desktop marks what came from a phone | remote.ts:410-448,538-657 |

## 18. UNMERGED: only on branches, not in v0.41.1

`feat/desktop-chat-parity` = 1 commit (0093f05). `feat/slim-chat` = that commit + 956445b. Both compared with origin/main e9fc314 (= v0.41.1). Line numbers below are from `feat/slim-chat`.

| ID | Feature | Where / how reached | States and details | Source |
|---|---|---|---|---|
| C-143 | UNMERGED: queue one message (both branches) | Enter or ↑ while Claude works | Strip above the box: "Sends when Claude is done", the text (or "Attachments"), "Cancel" (tooltip "Put it back in the box"). One at a time; more text stays in the box. Sent when the turn ends; a stop, failed turn or exit puts it back. Send ("Send when Claude is done (Enter)") shows next to Stop. Placeholder "Claude is working… (Enter to send after this, Esc to stop)" | Composer.svelte:180-215,366-372,389,418-420; session.svelte.ts:332-342,465-469 |
| C-144 | UNMERGED: copy a reply (both) | Icon in the turn footer | "Copy reply": all text of the turn's reply as markdown; not while it is being written | ClaudeView.svelte:311-324 |
| C-145 | UNMERGED: context percentage (both) | Under the message box | "45.2k tokens · 23%", tooltip "Context: 45.2k of 200k tokens"; red from 80%. Only after the first turn, and not right after a model switch | Composer.svelte:327-331,413 |
| C-146 | UNMERGED: attach files (both) | ＋ pill, tooltip "Attach files (or drop them on the chat)"; system file dialog | PNG, JPEG, GIF, WebP up to 5 MB go as pictures; anything else as a chip "📄 name" and named by its path in the message. × "Remove file". Sent files show as chips on the message | Composer.svelte:217-236,374-382,399; tools.ts (withFiles, splitAttached) |
| C-147 | UNMERGED: drop files on a chat (both) | Drag from the file manager | Dashed accent outline on the chat under the pointer; the files are attached instead of opened | App.svelte:108-118; ClaudeView.svelte:220-221 |
| C-148 | UNMERGED: long chats drawn in part (slim-chat) | Automatic | Newest ~80 rows are drawn, more as you scroll up; "Scroll up for the earlier steps." when a turn is cut; jumps from the pinned message and the running list still work | ClaudeView.svelte:78-111,264-280; window.ts |
| C-149 | UNMERGED: hidden chats keep place and open cards (slim-chat) | Automatic | Hidden chats have no rows on the page; scroll position, folded cards and draft are kept | ClaudeView.svelte:195-198,251; kept.svelte.ts |
| C-150 | UNMERGED: calmer streaming (slim-chat) | Automatic | Streaming text drawn at most about 12 times a second | StreamText.svelte |
| C-151 | UNMERGED: unused chats free their process (slim-chat) | Automatic after 30 min unused | Nothing changes on screen; the next message resumes with the same model, effort and mode. Not while anything runs or waits, nor with a schedule, watch, worktree, session-only rule, /add-dir, /mcp or Ultracode | idle.ts; session.svelte.ts:261-303 |
| C-152 | UNMERGED: effort kept on restart (slim-chat) | Automatic | The effort level is passed when the process starts | session.svelte.ts:228; rs/claude_session.rs (--effort) |

## UX problems seen in the current UI

Each follows from the code cited; none was observed in a running app.

1. **Enter while Claude works is ignored without a word.** You can type, but nothing is sent or queued (Composer.svelte:179).
2. **Warm-up looks like work.** Typing "/" or opening the model menu starts the process, so the box says "Claude is working… (Esc to stop)", Send turns into Stop, the tab spins and Enter is ignored until it is ready. Stop does nothing in that state (Composer.svelte:39,156-158,328; session.svelte.ts:275).
3. **Dropping a file on the chat opens it as a tab**, dropping a folder even replaces the window's open folder, and there is no attach button (App.svelte:121-145).
4. **Several waiting requests look like one.** Only the first shows, with no count (ClaudeView.svelte:273-276).
5. **Single and multiple choice look the same**, and typing in "Other…" on a single-choice question sends the picked option and the text together (PermissionCard.svelte:38-50,115-121). A single choice cannot be cleared, and Enter in "Other…" does not submit.
6. **Digit keys are uneven.** With a remembered rule, 1 and 3 work, 2 does nothing; questions have no keys (PermissionCard.svelte:90-101,155).
7. **"No" has no visible send button.** It opens a field; you send with Enter or by pressing No again (PermissionCard.svelte:74-80,159-175).
8. **A large diff cannot be reviewed before allowing it.** The request card stops at 40 lines with no way to expand (PermissionCard.svelte:144-147).
9. **Replies and code blocks cannot be copied with a click**; only your own messages can (ClaudeView.svelte:246; markdown/render.ts:37-47).
10. **Fork is hidden** behind a right-click on your own message, with no visible hint (ClaudeView.svelte:43-53).
11. **Token count without a scale.** The desktop knows the context window but shows only "45.2k tokens" (Composer.svelte:349; model.svelte.ts:144-147).
12. **Cost under each turn is the session total**, next to that turn's own duration (ClaudeView.svelte:253-257; model.svelte.ts:649-650).
13. **No rate-limit or login state in the chat**, although Settings and Meters have a Log in button (section 14).
14. **Background work cannot be stopped from the bar, the agent card or the workflow card** (AgentsPill.svelte; ToolCard.svelte; WorkflowCard.svelte).
15. **Tools cut off by a stop can look successful.** Unfinished calls are marked done without an error, which draws a green dot (model.svelte.ts:396-397; ToolCard.svelte:72-82).
16. **Error lines at the end of the chat stay**, e.g. "Could not switch mode", until the process starts again (session.svelte.ts:195,294; ClaudeView.svelte:265).
17. **Mermaid diagrams show as run-together source text**: the chat never draws them (markdown/render.ts:77-79; only PreviewPane.svelte:220-229 runs mermaid). Task-list checkboxes in replies are clickable but do nothing (render.ts:50).
18. **"@" lists files of the window's folder, not the chat's.** They can differ after a fork or a switch from a terminal, so the inserted path may be wrong (Composer.svelte:136; store.svelte.ts:94,168).
19. **Resume is narrow.** One folder, 100 of at most 200 sessions, search in titles and last prompts only. Phones already get full-text search, first prompt, message count and git branch from the same back end (ClaudeHistoryPicker.svelte:41-50; rs/claude_history.rs:277-282,439-562).
20. **Long history is cut at 6 MB** with no way to load the rest (ClaudeView.svelte:199-201).
21. **Killing a working chat needs no confirmation** (Panel:117,230-240), while switching it to a terminal is refused.
22. **After `/clear` the old messages probably stay on screen**: nothing in the model empties the list (unsure, depends on what Claude Code sends; model.svelte.ts:427-434).
23. **A resumed chat starts with mode "Manual" and no effort level**, whatever the session used before (session.svelte.ts:54,212; model.svelte.ts:130-136).
24. **Three features have no key by default**: new chat, resume, switch view (stores/keymap.svelte.ts:135-137). The menus and footers print ⌘ on Linux and Windows too (Panel:45; ClaudeHistoryPicker.svelte:108).
25. **The "Agent command" setting is ignored by the chat**, which always runs `claude`; switching the same session to a terminal does use it (rs/claude_session.rs:247-294; store.svelte.ts:122).
26. **The same numbers are written differently**: "12.3k tokens" and "1m 5s" on agent cards, "12k tokens" and "1m" on workflow cards; turns over an hour read "75m 3s" (tools.ts:145-154; workflow.ts:248-267).
27. **"No match" in the slash and file menus shows nothing**, which looks the same as the menu being broken (Composer.svelte:302-314).
28. **The folder is shown only in the empty state.** Once there is a message, nothing in the chat says where it runs (ClaudeView.svelte:202-208).


Rows: 152 (142 in v0.41.1, 10 unmerged).