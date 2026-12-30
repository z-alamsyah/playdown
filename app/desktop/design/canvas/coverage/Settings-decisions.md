# Settings, Remote, Meters, Agent setup: decisions and proposals

## Layout
- Settings board is 3320 x 2000 (four windows per row), not 2500 x 1900: the state rows did not fit otherwise.
- Meters and Agent setup boards are 1440 wide: the window fills the top, pieces sit on the page colour below.
- Board-only classes carry the prefix `x-`, because desk.css grew rules with the same names (`.rec`, `.det`, `.empty`, `.note`, `.strip`).

## Proposals (not in the spec)
- A dot on the Settings gear while an update waits; tooltip "2.1.0 available". The app checks once a day.
- "Meters in the sidebar": the Meters icon becomes two small rings (CPU, memory); numbers in the tooltip.
- What a paired device does is said once in a toast ("Pixel phone opened tide-api"); a devices mark in the sidebar foot while one is connected.
- Pair dialog: Done closes the dialog, pairing stays open until the timer ends; a request opens the approve dialog anywhere.
- Voice: Remove for whisper.cpp and for the model; no Refresh button.
- Accounts: Log in keeps Settings open; the row shows the working mark and Cancel.
- Notifications: three switches; "command finished" follows "A session finishes" (no fourth switch).
- Engine: Clear usage history asks first; Start at login is only active with Keep running after quit.
- Engine running = the green check mark, stopped = the dashed ring (the five session marks are reused, with their own tooltips).
- Agent setup: blocked change and unsaved-file guard are toasts, not dialogs; a rule's title can be edited; the legend is replaced by cell tooltips.
- Top processes is always open; Quit is a word button on hover, Force quit sits in the confirm.
- Account badges: nine words become four marks.

## Shortcuts
- No default key changed. Settings stays ⌘,. New: Esc and ⌘W close the Settings window.
- Shortcuts section: a clash shows "⌘B is used by Show sidebar." with Replace; nothing is taken silently. New per action: reset, clear.
- Names used in the list: Show sidebar (⌘B), Show preview (⌘E), Show dock (⌃`).

## Open
- Restore screen for the 50 agent-setup backups (P-148).
- "Command line tool: Remove" has no confirm; say if it should.
- Whether the Auto theme should follow macOS appearance instead of the clock (P-006).
- Update check on its own (daily) versus only on click (P-017).
