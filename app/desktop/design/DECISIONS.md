# Playdown desktop, design v2: decisions

Version 1 was rejected (too much text, confusing, AI-looking tabs and New session). Version 2 starts from a clean sheet. The v1 files are kept in `design/archive-v1/`.

## Workspaces, tabs, new session: four concepts, one chosen

All four are drawn on the artboard "Concepts" (page Main).

| | Idea | Verdict |
|---|---|---|
| A | Folders are plain group labels in the sidebar. Tabs are plain text on the window background. `+` starts a chat at once. | **Chosen** |
| B | One folder at a time, chosen from a switcher in the title bar | Rejected: hides the other folders' sessions, so "needs you" in another folder is missed; one more control with a name in it |
| C | Three columns (folders, sessions, content), no tabs | Rejected: breaks D-05 (tabs, splits, drag); wastes width on small screens |
| D | No sidebar: every session is a tab | Rejected: more than eight sessions do not fit; the status marks crowd the tab row, which is what v1 was faulted for |

Why A:
- It removes whole parts instead of restyling them: no workspace tabs, no title text, no status bar, no session header, no "New session" button, no new-session form.
- Every fact has one place. Folder name: the group label. Session status: the mark at the right of its row. File path: the jump bar. Nothing is repeated in a tab, a header or a bar.
- A tab is only a name. The active tab is heavier; the focused pane's active tab has a 2 px accent line. No pill, no rounded top, no icon, no badge. Close shows on hover.
- "New session" is not a place. `+` makes an empty chat in the current folder with the mobile composer focused; the folder is read from the mobile status line. The other kinds (terminal, agent terminal, resume, worktree, pull request) are in the `+` right-click menu, the File menu and the palette. In the dock `+` makes a terminal.
- D-05 is kept whole: tabs, splits, drag between panes, dock at the bottom or right.

## Other decisions

- **Chat is the mobile app.** Tablet form, column 740, the mobile CSS values taken from the 1.2.1 code. Choosers (Add, Mode, Model, Project file) stay bottom sheets inside the chat pane, as on a tablet. Desktop additions (fork and copy on hover, right-click menus, drop outline, queue, context percent in a tooltip) do not change the resting look.
- **Status is a mark, never a word.** Working: blue open ring, turning. Needs you: amber disc. Finished: green check. Failed: red triangle. Disconnected: dashed ring. Idle: nothing. Shapes differ, so colour is not needed to tell them apart. The name is in the tooltip and the accessibility label.
- **Marks live in the sidebar.** They move in front of the tab name only when the sidebar is hidden.
- **Sidebar foot holds four icons**: Open folder, Meters, Keep awake, Settings. A fifth appears only while it is true (a device is connected, the engine is unreachable, an engine update is ready).
- **No status bar.** Its contents moved: line and column to the jump bar, voice to a floating pill, meters to the Meters page and a tooltip, keep awake to the foot icon, theme to Settings, session counts dropped (the list shows them).
- **Window colour** tints only the active-tab line. The default is plain (accent blue), not orange.
- **Settings is its own window.** Meters, History and Agent setup are tab pages. Session details are a popover with the 1 h / 24 h / 7 d graph.
- **Editor**: a jump bar under the tabs (path, symbol, line:column). Outline and Go to line open from it.
- **Search** is a sidebar view with lasting results and case, word, regex options. Quick open, commands, symbols and go-to-line share one palette (⌘P; `>` commands, `@` symbols, `:` line).
- **Notes** (annotate): numbered marks, a panel at the right, a chosen target session, notes kept as "sent" with Undo.
- **Dialogs**: a title, at most one line, buttons. Quit while sessions work offers Cancel, Keep Running, Stop and Quit (spec 4.3).
- **Dimmed theme**: the mobile grey reaches only 3.5:1 on the sidebar, so desktop chrome uses a lighter grey there. Chat keeps the mobile value.
- **Voice, toasts, tooltips** are the only floating text outside menus and dialogs.

## Where the words went

Menu bar (Playdown, File, Edit, View, Go, Session, Window, Help), right-click menus, tooltips and the palette. All of them are drawn on the artboards "Menus" and "Shortcuts".
