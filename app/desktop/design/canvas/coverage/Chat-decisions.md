# Chat boards: decisions and proposals

Boards: Chat-Rows, Chat-Tools, Chat-Requests, Chat-Composer, Chat-Desktop. The chat is the mobile app 1.2.1 in tablet form (column 740), drawn with `project/chat.css`.

## Layout
- Four boards are 2540 wide (three 780 columns); Chat-Desktop is 2612 (its last column is 852 for the 850 x 572 tablet panel).
- Sheets (Add to message, Mode, Model, Project file, Running in the background) stay bottom sheets inside the pane, 640 wide.
- Board-only classes carry the prefix `x-`. `chat.css` got guards at its end against desk.css classes of the same name (`.h`, `.sel`, `.rec`).

## Taken from the tablet where the desktop inventory differs
- Rows start closed; only Update todos and the workflow card start open (C-054).
- Thinking and Compacted lines do not unfold (C-040, C-041).
- No "Show more": output, diff and step boxes scroll inside; a cut turn says "Show N earlier steps" (C-057, N-032). Spec 6 asks for "Show more" on cut content: say if the scrolling box is enough.
- A request card is the last row of the chat, not a strip above the message box (C-086).
- A slash command is a bubble; the pinned message is one line; the bubble is at most 80% of a 740 column (C-036, C-052, C-029).
- The mode is an icon button, no word (C-112). The message box grows to 6 lines, not 240 px (C-097).
- The slash list has no "Loading commands…" and no "No commands" row (C-104).
- Short messages (attachment limits, path problems, fork and switch refusals) appear on the status line, not as toasts (C-014, C-027, C-135).
- Empty chat says "Say something to Claude to begin."; the folder is always in the status line (C-011). Main-New now shows the same line.

## Proposals (need a decision)
- "Add to message" still shows the tablet tiles Photos, Camera, Project file, Device file. Proposed for the desktop: Project file, File from this Mac, Screenshot; no Camera.
- Words that say "Tap" ("Tap the picture to zoom", "Tap to turn on") stay as on the tablet for now; proposed: "Click".
- "In use on another device" (Chat-Requests, Chat-Composer "View only"): the spec has this state for terminals only (D-06). Drawn for a chat with the tablet's view-only look; say if a chat can be held by another device at all.
- Skills, agents and commands: a palette mode opened by typing "/" in the palette, not a modal (C-139 to C-141, S-182).
- "@" in the message box opens the Project file sheet (C-105).
- Context: only a tooltip on the status line, "45.2k of 200k · 77% left" (C-145). The red figure from 80% is left out because it changes the resting look; a red tooltip figure is possible.
- Fork: a button beside copy when the pointer is on your message, and the right-click menu (C-013). Nothing shows at rest.
- Path menu: "Reveal in Finder" takes the place of the tablet's "Open in Browser" (C-137).
- Chat tab menu = the session menu of the sidebar; "Hide from split" and "Kill" become "Open to the Side", "Move to Dock" and "End Session" (C-022).
- No "UI" badge on a chat tab; status marks stay in the sidebar (C-018, C-019).

## Shortcuts
- Unchanged: Enter sends, Shift+Enter new line (the tablet with a keyboard does the opposite); Esc or Ctrl+C stops; Ctrl+C ladder; ↑ ↓ earlier messages; ⇧⇥ next mode; ⌘-click on a path or link.
- Shown once on the boards: "Stop  Esc" (tooltip, Chat-Desktop "Stop key"). The palette shows Open ↩ and Insert in message ⌘↩ for skills.
- New: Esc closes a sheet, the Bypass dialog and the picture viewer; a click outside does the same.
- Proposed: on a permission card key 2 answers the second Yes (today 2 does nothing); questions keep having no digit keys.
- Find in chat is not in the inventory and is not drawn.

## Open
- Whether the desktop ships Roboto and Roboto Mono (then text widths match the tablet exactly) or keeps the system font.
- Light theme: code, diff and step boxes stay near-black, as in the app; the diff header there has 2.7:1 contrast.
