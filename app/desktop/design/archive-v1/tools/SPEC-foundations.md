# Spec: the three Foundations artboards

Work in `playdown-desktop/design/canvas`. Read `tools/BRIEF.md` (format, classes, icons, checking) and `project/pd.css` (every class and token) first; copy the file skeleton of `project/Main.dc.html`. Write `project/F-Tokens.dc.html`, `project/F-Status.dc.html`, `project/F-Components.dc.html`. Do not publish, do not edit pd.css, X-* files, canvas.json or other artboards. These are documentation boards: root `<div class="pd dark doc" style="width: 1440px; height: Hpx; padding: 32px; display: flex; flex-direction: column; gap: 20px">`. Captions use `.cap`; groups use `.spec`. No rationale text on the boards: names, values and specimens only. All copy below is exact.

Token values: read them from pd.css. Two values are being corrected in parallel, so print these regardless of what the file says today: light `--sc` = `#ebf3fc`, light `--warn` = `#8a5c00`. Swatches are filled with `background: var(--token)` inside a wrapper that carries the theme class, so they are always true; the hex is printed as text under each.

## F-Tokens.dc.html, 1440 x 1180
Header: `<h1 class="t-xl">Tokens</h1>` and one line `.mu`: "Playdown's own palette at desktop density. System fonts: SF Pro for text, SF Mono for code and the terminal."

Row 1, three equal columns (grid, gap 16). Each column is a panel `<div class="dark|dim|light" style="background: var(--bg); color: var(--text); border: 1px solid var(--border); border-radius: 10px; padding: 16px">` titled "Dark", "Dimmed", "Light" (`.t-l`). Inside each, in this order:
1. Caption "Surfaces": 7 swatches in a 7-column grid: bg, low, elev, high, highest, border, outline. A swatch = a 36 px tall box (`.sw`) + name (11 px, `--text`) + hex (mono 10.5 px, `--muted`).
2. Caption "Text": two sample lines, "Text 13 px: the quick brown fox" in `--text` and "Muted 13 px: the quick brown fox" in `--muted`, each followed by its contrast against `--bg` as "13.9 : 1" (compute the WCAG ratio with a script; one decimal).
3. Caption "Accent and status": 10 swatches in a 5-column grid: pri, pc, sc, ok, warn, danger, warn-c, danger-c, badge, bubble.
4. Caption "Diff and code": three 20 px strips filled with `--add-l`, `--del-l`, `--mod-l` labelled "added", "removed", "edited"; then one `.code` line: `const total = applyCode(cart, 'SPRING10'); // 10 percent` with `.k` on const, `.f` on applyCode, `.s` on the string, `.c` on the comment.
5. Caption "In use": one row with `<i class="st need"></i>`, a `.row.sel` reading "Discount codes at checkout", a `.btn.prim` "Allow once", a `.chip.fail` "exit 1".
Under the three panels one `.note` line: "Muted text is raised in Dimmed (#96a2af) and Light (#59636e) so 11 to 13 px labels keep 4.5 : 1. Faint (--faint) is for marks and lines only, never text."

Row 2, three `.spec` boxes side by side (widths 1.4fr 1fr 1fr):
- "Type" as a plain `<table class="tbl">` with columns Role (22%), Size and weight (26%), Sample (52%); rows: Title · 20 / 650 · "Session detail"; Section · 15 / 600 · "Engine"; Strong · 13 / 600 · "Needs you"; Body · 13 / 400 · "Closing a tab keeps the session running."; Small · 12 / 400 · "asked 2 min ago"; Caption · 11 / 400 · "Request 1 of 3"; Label · 11 / 600, caps, +5% · "WORKING"; Chat text · 13.5 / 400, line 1.5 · "The rule is in. I want to run the tests."; Code and terminal · SF Mono 12.5, line 1.6 · `pnpm test discount`; Rail label · 10.5 / 500 · "Sessions". Each sample is set in its real style. Below the table two mono lines with the stacks from pd.css (`--sans`, `--mono`).
- "Spacing and radius": spacing scale as 8 horizontal bars of width 2, 4, 6, 8, 12, 16, 24, 32 px (height 10, `--pri`), each labelled with its number; then radius samples: five 44 px squares with radius 4, 6, 8, 10, 12 labelled "4 keys, chips", "6 buttons, fields, rows", "8 cards, menus", "10 popovers, window", "12 sheets, message box".
- "Sizes" as a plain table (Part 60%, Size 40%): List row · 28; Two-line row · 44; Button · 28, small 24; Field · 28; Tab strip · 34; Context bar · 34; Title bar · 38 + 3 stripe; Status bar · 24; Rail · 58 wide; Sidebar · 268 (160 to half the window); Icon · 16 (12 to 24); Status mark · 14; Pointer target · at least 24.

Row 3, one `.spec` "Window colour (per window)": five samples side by side, each a 220 px wide mini title bar (`.stripe` with inline background + a 26 px `.tbar`-like strip with `.lights` and a `.wtab.on` named harbor-shop whose underline uses the same colour): "Orange #ff3e00 (default)", "Plain (uses the accent)", "Sky blue #0ea5e9", "Dark red #991b1b", "Green #15803d".

## F-Status.dc.html, 1440 x 900
Header `<h1 class="t-xl">Status: one mark and one word everywhere</h1>`.

Left column (58%): `.spec` "Vocabulary" as a plain `<table class="tbl">`: columns Mark (8%), Word (13%), Means (43%), Goes away when (36%). The Mark cell holds the real mark (`<i class="st …"></i>`); the Word cell uses the matching `.sw-*` colour class and bold. Rows, exact copy:
- work · Working · "A turn, a command or a background agent is running." · "The turn or command ends."
- need · Needs you · "A permission request, a question or a plan waits for your answer." · "You answer, here or on a paired device."
- done · Finished · "Ended well since you last looked at it." · "You open the session and click or type in it, or pick Mark as seen."
- fail · Failed · "A turn ended with an error, Claude Code stopped, or a long command exited with an error." · "You open it and click or type, or it runs again."
- idle · Idle · "Nothing is running and nothing is new." · "Work starts."
- off · Disconnected · "Playdown cannot reach the engine or the server. The last content stays on screen." · "It reconnects by itself."
Under the table two `.note` lines: "If several apply: Needs you, then Failed, Working, Finished, Idle. Disconnected covers all of them." and "Shape differs for every mark, so the status reads without colour. The word is shown wherever there is room, and always in tooltips and for screen readers."

Then `.spec` "The marks in each theme": three strips with classes dark, dim, light (own `background: var(--bg)`, padding 10, radius 8), each showing the six marks with their words in one row.

Right column (42%): `.spec` "Where it appears", each with a `.cap`:
- "Sessions list": three `.row`s as in X-Sessions (a `.row.two.sel` Needs you row, a Working row, a Failed row with the `exit 1` chip).
- "Tab": a `.tabs` strip with three tabs: need + chat icon + "Discount codes at checkout" (`cur`), work + "Fix flaky cart test", fail + term icon + "PR #214 review" + chip `exit 1`.
- "Title bar and workspace tab": the chips `<button class="chip need">1 needs you</button>`, `<span class="chip">2 working</span>` with marks, and a `.wtab.on` harbor-shop with `<span class="badge">1</span>`.
- "Tool card": four `.tool` headers one under another: done "Read" src/checkout/discount.ts; work "Bash" pnpm test discount · "12s"; fail (`.tool.err`) "Bash" pnpm lint · chip `exit 2`; idle ring "Edit" src/cart/cart.ts · word "Stopped".
- "Notifications (macOS)": three small cards (`.card`, padding 8 10): "Needs you" / "Discount codes at checkout · Allow Bash: pnpm test discount"; "Finished" / "Rollout notes"; "Command failed (exit 1)" / "PR #214 review".
- "Words that are no longer used": one `.note` line: "blocked, needs input, done, agent finished, x1, Kill."

Bottom, full width: `.spec` "Icons (24 grid, 1.7 stroke, drawn at 16)": every icon in `tools/icons.json`, in file order, as a wrapping flex of cells 96 px wide: the icon at 20 px (`[[name:20]]`) and its name under it (11 px, `--muted`).

## F-Components.dc.html, 1440 x 1500
Header `<h1 class="t-xl">Core components and their states</h1>`. Then a 3-column grid of `.spec` boxes (gap 16). Each specimen has a 11 px `.mu` state label next to or under it. Boxes and contents:
1. "Buttons": `.btn` "Cancel" (default); `.btn.prim` "Allow once" + `<kbd>1</kbd>`; `.btn.dng` "End session"; `.btn.ghost` "Open file"; `.btn.sm` "Details"; `.btn.dis` "Save" labelled "disabled"; `.btn.foc` "Cancel" labelled "keyboard focus"; `.btn` with icon "[[split:14]] Split right" + `<kbd class="q">⌘\</kbd>`; icon buttons `.ib` (default), `.ib.hov` (hover), `.ib.on` (on), each with `aria-label`; a `.lnk` "Show more".
2. "Fields": `.inp` with placeholder "Filter sessions"; `.inp` filled "feat/discount-codes"; `.inp.foc` "fix/login" labelled "focus"; `.inp.err` "fix login" with the message under it in `.dangerc` 11 px: "Invalid branch name"; a search field with `[[search:14]]`, placeholder "Go to file, session or command" and `<kbd>⌘P</kbd>`; a `.inp.ta` text area with placeholder "What should change here?".
3. "Choices": `.seg` Edit | Preview | Side by side (Preview on); `.seg.sm` 1 hour | 24 hours | 7 days (1 hour on); switch off and on (`.swt`, `.swt.on`) labelled "Keep the screen on too"; checkbox off and on labelled "Show this folder in Files"; radio off and on labelled "Do everything" / "Look only"; `.bar` at 23% (default), 72% (`.w`), 94% (`.d`) labelled "Context 23%", "5-hour limit 72% used", "Weekly limit 94% used".
4. "Chips, badges, keys": `.chip` "Draft"; `.chip.pri` "Chat"; `.chip.need` "Needs you"; `.chip.done` "checks ok"; `.chip.fail` "exit 1"; `.badge` 1; `.badge.pri` "UI" is NOT used: show `.badge.q` 3 instead; keys `<kbd>⌘N</kbd>` `<kbd>⌃`</kbd>` `<kbd>⇧Tab</kbd>` `<kbd>1</kbd>`.
5. "List rows": `.gh` header "Working 2"; `.row` default; `.row.hov` labelled hover with a trailing `.btn.sm` "End…"; `.row.sel` selected; `.row.foc` keyboard focus; `.row.two` with second line; tree rows `.row`, `.row.d1`, `.row.d2` (folder, folder, file with a `.meta warnc b` "M").
6. "Tabs": a `.tabs` strip: `.tab` "README.md"; `.tab.on` "totals.ts" labelled "front tab of a group"; `.tab.cur` "discount.ts" with the unsaved `.dot` and `.x`, labelled "front tab of the focused group"; a session tab with a `work` mark. Under it a `.cbar` sample: breadcrumb "src › checkout › discount.ts", chip warn "Unsaved", `.btn.sm` "Find ⌘F", `.btn.sm.prim` "Save ⌘S". Under it workspace tabs: `.wtab.on` harbor-shop feat/discount-codes badge 1, `.wtab` tide-api main.
7. "Menu": one `.menu` (width 250): `.mh` "Session"; `.mi` "Rename…" `<kbd class="q">F2</kbd>`; `.mi.on` "Show as terminal"; `.mi` "[[check:14]] Follow new output" (ticked item); `.mi.dis` "Fork from here" with hint "Send a message first"; `.msep`; `.mi.dng` "End session…" `<kbd class="q">⌘X</kbd>`. Labels beside it: highlighted, disabled, destructive.
8. "Popover and tooltip": a `.pop` (width 250) titled "Zoom" with `.btn.sm` "−", "100%", `.btn.sm` "+", `.btn.sm.ghost` "Reset" and the note "50 to 300%"; a `.tip` "Close tab. The session keeps running." `<kbd>⌘W</kbd>`.
9. "Sheet": a `.sheet` (width 400): `<h2 class="t-l">End “Fix flaky cart test”?</h2>`, text "It is working. Ending it stops Claude and everything it started.", `.acts`: `.btn` "Cancel", `.btn.dng` "End session".
10. "Toast": three `.toast`s: `[[check:14]]` "Saved discount.ts"; "Moved 3 items to Trash" + `.btn.sm` "Undo"; `[[warn:14]]` in `.dangerc` "Couldn't save totals.ts: no permission" + `.btn.sm` "Try again".
11. "Banners": `.banner` "[[info]] Reloaded from disk at 14:03" + `.lnk` "Undo"; `.banner.warn` "[[warn]] Changed on disk by Claude" + `.btn.sm` "Compare" `.btn.sm` "Reload" `.btn.sm` "Keep mine"; `.banner.dng` "[[plug]] Not connected · reconnecting".
12. "Chat pieces": a `.ub` "Run the discount tests again"; a `.tool` header (done, "Read", path, "84 lines"); a `.req` with `.rh` "Claude wants to run a command" and the three answer buttons "Allow once 1", "Always allow pnpm test:* 2", "Deny and say why… 3"; a `.composer` (idle) with pills "Attach", "Manual", "Opus 5.5 · High", the context text "Context 45.2k of 200k · 23%", mic `.ib` and `.send`; a `.pill.dng` "[[warn:14]] Bypass permissions · Dangerous".
13. "Rail and status bar": rail items `.ri` "Files", `.ri.on` "Sessions" with `.badge` 1; status items `.si` "[[git:14]] feat/discount-codes", `.si.on` "[[cup:14]] Awake · agents".
14. "Table": a `.tbl` with columns Action (50%), Key (25%), Source (25%) and rows: New chat · ⌘N · Default; Toggle dock · ⌃` · Default; Voice input · not set · (empty cell with `<br>`).
Boxes 9 and 12 span two columns if needed. No box may be left visibly empty; adjust H if content needs more room and set `$preview` to match.

## Check
`python3 tools/expand.py project/F-*.dc.html`, then `node tools/shot.mjs F-Tokens F-Status F-Components` until every line says `clean`; Read each PNG and fix overlap, clipped text, empty areas and uneven spacing. Report (under 100 words): final sizes and anything you could not do as written.
