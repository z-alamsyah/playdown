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
