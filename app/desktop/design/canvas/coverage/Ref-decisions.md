# Menus and Shortcuts: decisions and proposals

## Changed or new shortcuts (decided)
- ⌘N New chat (was not set).
- ⇧⌘H Resume a session, opens History (was not set).
- ⌥⌘I Session details (new).
- Split down: new command, no default key.
- ⇧⌘F opens the Search view in the sidebar (same key, new place).
- ⌘P is one palette for files, sessions and commands; `>` commands, `@` symbols, `:` line. ⇧⌘P opens it on commands (same keys).
- ⇧⌘O opens the outline list from the jump bar (same key, new place).
- Files tree: Return opens (was rename), F2 renames, arrow keys move and fold, typing jumps.
- ⌘X ends a session only while a terminal has focus and asks first while it works (same key, now asks).
- ⌘W on the last tab keeps the window. Close Window has no default key.
- ⌘1 to ⌘9, ⌘F, ⇧⌘N and the tree keys can be rebound. A taken key names its owner and asks before it is replaced.
- Tooltips and menus always show the current key.
- Everything else keeps its old key.

## New keys taken from other boards
- Return on a session row renames it (Sessions, Chat-Desktop: "Rename ↩").
- Esc, arrow keys and Return work in every menu (fix for S-080).
- Esc cancels a drag (Layout-Drag). Esc closes a chat sheet (Chat-decisions). Esc or ⌘W closes Settings (Settings-decisions).

## Proposals
- ⌘F also finds in terminal output: Edit > Find acts on the focused pane; the terminal menu shows "Find… ⌘F".
- F2 should rename a session row too, so Return never means rename in one list and open in the other. Drawn as Return until decided.
- Edit gets two submenus, Lines and Selection, as the menu home of the old editing keys (comment, move, copy, delete line, indent, select line, expand selection, matches, bracket).
- View gets Make Pane Larger, Make Pane Smaller (keyboard resize, no default key), Unsplit ⇧⌘\ and Diff Against HEAD.
- File gets Reveal in Files, Reveal in Finder, Copy Path for the active tab.
- Go gets "Tab 1 to 9" and "Next Pane in Dock ⌥⌘J" (the old "switch terminal pane").
- A session tab's menu = tab group (Close, Close Others, Close All, Split, Move) + session group (Rename, Show as Chat, Details, Copy Session ID, End Session).
- Server group menu also holds Show in Files and Close Folder (both are palette commands on Files-Palette).
- Worktree group menu starts with New Chat, New Terminal, New Agent Terminal, like a folder.
- System keys shown as macOS gives them: ⌘Q, ⌘H, ⌥⌘H, ⌘M. Enter Full Screen shows no key.
- Window menu follows macOS order: Bring All to Front, then the windows.

## Not placed here
- P-160 to P-166 (rebind list, reset, default key lists) were already placed by Settings.tsv, so Ref.tsv leaves them out to keep each ID once. The full key lists are on Ref-Shortcuts.
- Chat menus (message, reply, link, path) are not redrawn: Ref-Menus points to "Chat on the desktop".
