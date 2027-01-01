# D decisions (5 Terminal, 8 System states)

Files: Term-Tabs, Term-Panes, Term-Drop, Term-Remote, State-Engine, State-Quit, State-Files, State-Notify. Rows: coverage/D.tsv (76).

## Would drop
- Nothing. No row I own is marked removed.
- S-279 stays as it is: no search in terminal output, no clickable links, no right-click menu inside the terminal, no clear command. None is drawn. Say if any should be added.
- Old behaviours replaced, not dropped. Say if any must stay as it was:
  - S-245 / S-263: the number before a session name ("2: zsh") is gone.
  - S-245: the "UI" chip is gone; a chat or terminal icon tells the kind.
  - S-269: Arrange was a button that cycles layouts; now a menu that names them.
  - S-240: the session list on the right of the bottom dock is gone; both docks use a tab strip.
  - S-273: JuliaMono 13 px is now the system mono font (SF Mono 12.5 px), since only system fonts are allowed.

## Shortcuts: changed or newly assigned
- Cmd+W: closes any tab, also a session's tab. The session keeps running (was: editor tabs only).
- Cmd+X with the terminal focused: kept for "End session" (was "Kill"), but now asks when the session is Working or Needs you.
- Cmd+N "New chat": new, shown in the empty dock (the parent's choice in the shared pieces).
- Esc: new, cancels a drag (Term-Drop) and closes the newest toast (State-Notify).
- Cmd+D: new, "Don't save" in the close-tab sheet (the macOS habit).
- Cmd+Enter: new, "In a new window" in the open-folder sheet.
- Shift+Enter: new line in the multi-line prompt; Enter confirms.
- Cmd+Z: Undo on the Trash and move toasts.
- Kept as they were: Cmd+T, Cmd+\, Cmd+Shift+\, Cmd+Opt+Left / Right, Cmd+Opt+J, Cmd+Opt+Up / Down, Cmd+J, Ctrl+`.
- Changed rule: app shortcuts are blocked while a dialog or sheet is open (S-203 let them through).

## Wording changes
- "Kill" is "End session". The cross on a tab is "Close tab".
- "Hide from split" is "Hide pane" (pane header) and "Show in a new pane" (tab menu).
- "Blocked" is "Needs you", "Done" is "Finished"; "Failed" and "Disconnected" are added, to match the phone.
- "Show as chat UI" is "Show as chat". "x1" is "exit 1".
- Notifications: "Agent needs input" is "Needs you", "Agent finished" is "Finished".
- Indonesian spec strings are drawn in English: "Tetap jalan di belakang" is "Keep running in the background", "Engine perlu di-restart" is "The engine needs a restart".

## New, not in the inventory
- Reorder tabs by drag (S-261 said not possible).
- "Restart" on an ended terminal (S-274) and "Try again" on a start failure (S-275).
- "Use automatic name" in the rename sheet (S-204 could not bring it back).
- Server terminals get the tab menu (S-255 had none).
- Undo on Trash and move toasts; a toast also for one item sent to Trash (S-212).
- Retry on failed upload and failed server-folder toasts; "Go to line" on invalid JSON.
- A click on a notification opens the session (S-224 had no handler).
- The remote-device cover names the device and its size (S-276).
- The "Closed 4 tabs. 2 with unsaved changes stay open" toast and the "Tab closed, still running" toast.
- The open-folder sheet: new workspace tab (default), new window, or in place of the open one.
- Compare tab "discount.ts (your changes)" for save conflicts, and "Save as…" on a failed save.

## Open choices
- State-Notify is 1440 x 1280, not 1200: four sheets and the prompt dialogs did not fit.
- Toast times (4 s, 8 s with a button, errors stay) and "at most 3 at once" are my proposal.
- "Don't tell me again" on the close-window sheet: on by default, so the notice shows once.
- The quit notice in Engine mode is a macOS notification; it could be dropped if it reads as noise.
- "End session" does not ask for Idle, Finished or Failed sessions. A terminal with a long-running program but no output counts as Idle today; the engine would need to report a running child process for the sheet 'End "pnpm dev"?' to be exact.
- State-Files says server files are checked on focus, before save and while in view; the interval is left to the engine.
