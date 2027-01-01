# C1 decisions (Chat rows, tool cards, states, light)

## Would drop
- C-135 toast "Not shown in the file explorer yet: that folder is not loaded". Files should load the folder when a path is revealed, so the toast has no case left. Not drawn; say if it must stay.
- C-070 raw status word on background cards. Replaced by "In background · running / completed". The raw word is not shown any more.
- C-033 picture count chip with an emoji. Replaced by "+3 more".
- Nothing else. No row I own is marked removed.

## Shortcuts
- None changed, none added. Esc still stops the turn and closes the picture viewer.
- The picture viewer no longer closes on Ctrl+C (C-034): Esc, the Close button or a click outside close it. Say if Ctrl+C must stay.

## New actions (not in the old app)
- Failed turn: "Try again". Process ended: "Restart and resume", "Copy error". Could not send: "Retry", "Dismiss".
- Claude Code not found: "Check again", "Open Settings". Not logged in: "Log in", "Check again". Plan limit: "Open Meters".
- Picture viewer: previous / next, "Actual size", "Save".
- Tool cards: "Copy command", "Copy output", "Copy input", "Open file", "Open diff", "Collapse" after "Show more".
- Code blocks in replies: language label and "Copy code". Turn footer: "Copy reply".
- Latest pill: count of new messages.

## Open choices
- Idle pause (C-151, N-031): drawn as no visible state, as spec E-17 asks. A quiet line "Paused while idle" would explain the short wait on the next message. Keep hidden?
- Rewound branches (C-049): one line says an earlier branch is not shown. No branch switcher is drawn. Add one later, or keep the line only?
- Mermaid in chat replies (C-038, known problem 17): not drawn. Choice: draw the diagram in the reply, or keep a code block with "Open as diagram".
- Cost (C-046, C-125): footer shows "this turn" and "session". If the engine cannot give a per-turn cost, show the session total only.
- Limits and login (C-126, C-127): the banners need the engine to detect these two cases. If it cannot, they fall back to the plain red notice.
- Long history (C-148, N-033): "Load earlier messages" is a button; loading on scroll alone is the other choice. The button also makes "Fork refused: earlier messages are not loaded" easy to fix ("Load them").
- Cut limits shown as numbers (200,000 characters, 16,000 characters, 14 and 60 lines) are sample values; the engine sets the real ones.
- Answered Question card (C-065) lists question and picked answer. Options that were not picked are not listed.

## Sizes that differ from the manifest
- Chat-Rows 1440x1290, Chat-Tools 1440x1480, Chat-States 1440x1230, Chat-Light 1440x900.

## Gaps in shared files
- pd.css `.v` (syntax colour) also hits the tool verb `.th .v`, so verbs turn orange. My boards add `.th .v{color:var(--text)}`; Main and X-ChatPane still show it.
- Light theme contrast, all in shared pieces (lint on Chat-Light): `--pri` on `--sc` 4.27 (rail "Sessions", status bar on states), `--warn` on `--warn-c` 4.42 ("1 needs you" chip), `.btn.prim kbd` 3.53.
- `.mi.dis` uses `--faint`: 3.77 on the menu surface.
- `.sysline` sets a colour that beats the `.warnc` / `.dangerc` helpers.
- One-letter classes `.v .n .k .s .f .c` are easy to hit by accident.
- X-StatusBar always shows "src/checkout/discount.ts · Unsaved", also on a chat window.
