# B decisions (3 Sessions: list, new, history, worktrees, pull requests, servers, detail)

## Would drop
- Nothing. No row I own is marked removed.
- N-053 (SSH Servers view goes away at Engine 8) is the spec's own removal, for later. The view is drawn for today, with a "Later" box that says what replaces it.
- Three old behaviours are replaced, not dropped. Say if any must stay as it was:
  - S-192 / S-193 double-click to connect. Now a "Connect" button on the row; a click still fills the form.
  - C-008 Cmd-click on a history row to open in a terminal. Now a button "Open in terminal"; the key Cmd+Enter stays.
  - S-175 / S-176 toasts for worktree errors. Now text under the field, or a banner with a way out.

## Shortcuts
- New default, not assigned in the old app: **Cmd+N = New chat** (Sessions-New menu). The shared title bar shows Cmd+N on the "New session" button itself. One of the two has to win: either the button opens the menu and Cmd+N starts a chat, or Cmd+N opens the menu.
- New default, not assigned in the old app: **Cmd+Shift+H = Resume from history / open History**.
- New in the Sessions list: **F2 = Rename**, **Shift+F10 = row menu**, Enter = Open.
- History and Pull requests are tab pages now, so **Cmd+W closes them**; Esc and a click outside no longer do (they were modals).
- Kept: Cmd+T New terminal, Enter and Cmd+Enter in History and in Pull requests.
- S-188: Esc while connecting was unsure in the old code. Drawn as: Esc always cancels the connect.

## Things for you to decide
1. History is a tab page with search over message text and an "All folders" switch (old: a modal, this folder only, titles and last prompt only). Full-text search needs the engine to read transcripts.
2. A new chat can pick its folder (workspace, one of its worktrees, Browse…) until the first message. The old app always used the open folder.
3. Pull request check-out ends with "Paste it into the terminal", which types the copied review prompt into the new agent terminal. The old app only copied it.
4. Server folder: a "Browse…" folder browser once connected, next to the typed path.
5. Recent servers get a remove (×) button. History rows whose file is gone get "Remove from list".
6. Disconnect now asks whenever a terminal started from this window would end, not only for unsaved files, and lists what keeps running on the server.
7. Worktree form has a checkbox "Start an agent terminal there (claude)", on by default. The old command always started one.
8. Tailscale list gets "Refresh" and loads when the view opens (old: once, on first hover).
9. Session detail shows "Session ID" with Copy, and "Open chat / Rename… / End session…" buttons. The spec lists the fields but no actions on that screen.
10. N-027: the spec gives the server message in Indonesian. Drawn in English, as all UI copy is: "CPU and RAM are not available yet for sessions on a server."

## New actions (not in the old app)
- Sessions list: Open in split, Details, Fork…, Move up / Move down, drag to reorder, filter, "Search history for …".
- Sessions list chips: device name when a paired device drives the session, "No tab", "History not available".
- New session menu: "Check out a pull request…", "New local terminal" while a server is connected.
- Worktrees: Cancel while git runs; "Switch to it", "Copy path", "Reveal in Finder", "Show session", "Open terminal there".
- Pull requests: Refresh, Cancel a check-out, "Show terminal" for one already checked out, "Open install page", "Copy command", "Try again".
- Servers: "Try again" and Copy on failures, "Save and disconnect".

## Gaps in the shared files
- No shared Git sidebar piece (X-Git). I drew the Git view by hand on Sessions-Worktrees and Sessions-PRs; it may differ in detail from the Files owner's board.
- pd.css `.mh` clips when its text wraps to two lines.
- pd.css `.spec.ns` grows to the widest line of a long `.note`; it needs a fixed width.
- pd.css `.hl` inside muted text fails contrast; I set `.hl{color:var(--text)}` in Sessions-History.
- No class for an online / offline dot without a status meaning; I used small local styles in Sessions-Servers.
- No shared graph styles; the SVG rules for Session detail are local to that board (Meters will need the same).
- State-Notify.dc.html (cited for C-024 by contract) was not in the project folder when I finished.
- C-023 (chat in a split) has no board in my contract list; the split is on Main-Split, which I did not check.

## How it was checked
- Each board: `node tools/shot.mjs <Name>`, lint clean, then the PNG looked at. This is the local stand-in renderer, not the real canvas.
