# Playdown desktop canvas: shared brief for everyone drawing artboards

## Information architecture (decided)
- Window: 3 px colour stripe (per-window colour, replaces the filled orange bar: white text on it failed contrast) + unified title bar: traffic lights, sidebar toggle, WORKSPACE TABS (one folder each, branch, attention badge), "Open folder ⌘O", "Go to file, session or command ⌘P", attention chips ("1 needs you" jumps to the next one, repeated clicks walk through all), "New session ⌘N".
- Rail (58 px, icon + label): Sessions, Files, Search, Git, Outline, Meters, Servers = sidebar views (one at a time). Bottom: Settings (opens as a tab page). A rail item is hidden when the engine lacks its capability.
- Sidebar (268 px): the Sessions view is the canonical list of everything running: grouped Needs you / Working / Finished / Failed / Idle, then Other workspaces. Sessions live in the engine: a session is not a tab.
- Main area: EVERYTHING IS A TAB in pane groups: chat, terminal, file, diff, Session detail, Settings, Meters. Groups split right/down, tabs drag between groups and can be reordered. Under the tab strip each tab has a 34 px context bar with labelled actions.
- Dock: one extra pane group, bottom or right, shown/hidden with ⌃`. New terminals open in the dock (setting: or main area); chats open in the main area. Any tab can be dragged between dock and main.
- Status bar (24 px): engine state, branch, file path + Unsaved, Ln/Col, counts, zoom, CPU/RAM, keep awake, theme (a menu, never a silent cycle), dock toggle.
- "Close tab" (×, ⌘W) hides a session's tab: the session keeps running and stays in Sessions. "End session" stops it (row hover button, tab/context menu, ⌘X with terminal focus) and asks first when it is working. Closing a window never ends sessions (spec 4.3).
- Settings is a full tab page with left nav and search; Agent setup is a Settings section.

## One status vocabulary (mark + word, never colour alone)
Working `<i class="st work">` blue spinner · Needs you `st need` amber disc "!" · Finished `st done` green disc check · Failed `st fail` red triangle "!" · Idle `st idle` hollow ring · Disconnected `st off` dashed ring with slash. Words exactly: Working, Needs you, Finished, Failed, Idle, Disconnected. Text colours `.sw-need .sw-work .sw-done .sw-fail`. Exit code chip: `<span class="chip fail">exit 1</span>`. Never "blocked", "done", "x1".

## Rules that fix the listed UX problems (apply everywhere)
- Never lose work: closing an unsaved tab asks (Save / Don't save / Cancel); quit and window close review unsaved files first; local files get the same changed-on-disk check as server files; notes survive "Send" (marked Sent, with Undo); ending a working session asks.
- Every feature has a visible, labelled entry: no feature only in palette, hover, right-click, double-click or a modifier key. Context menus repeat visible actions. Destructive actions are words ("End", "Delete"), never a bare ×.
- Shortcut hints are shown as `<kbd>` and come from the live keymap.
- Model, permission mode, effort lists come from the engine: caption them "From Claude Code". Dangerous modes carry [[warn]] + the word "Dangerous" + danger colour.
- Cut content always says so and offers "Show more"/"Load earlier".
- Empty, loading, error states say the real reason and offer the next step.
- Numbers are written one way: "12.3k tokens", "1m 5s", "1h 15m", "$0.31".
- No emoji, no logos of other companies, English UI copy, plain short words.

## Demo data (fictional, use these)
Workspace harbor-shop at ~/code/harbor-shop, branch feat/discount-codes; other workspaces tide-api, notes-site. Sessions: "Discount codes at checkout" (chat, Needs you: Allow Bash pnpm test discount), "Fix flaky cart test" (chat, Working), "pnpm dev" (terminal, Working), "Rollout notes" (chat, Finished 14:02), "PR #214 review" (terminal, Failed, exit 1), "zsh" (terminal, Idle). Files: src/checkout/discount.ts, discount.test.ts, totals.ts, src/cart/cart.test.ts, docs/prd-checkout.md, README.md, package.json. Server: dev@buildbox; tailnet machines buildbox, studio-mini, lab-linux. Devices: "Pixel phone", "Studio tablet". Account: sam@example.com, plan Max. Models from the engine: Opus 5.5, Fable 5.2, Sonnet 5.5, Haiku 5.5. Modes: Manual, Accept edits, Plan, Auto, Bypass permissions.

## Files and format
- Write artboards flat in `playdown-desktop/design/canvas/project/<Name>.dc.html`. Copy the skeleton of `Main.dc.html` exactly (head: support.js line, then `<link rel="stylesheet" href="pd.css">`; helmet with `body{margin:0}`; `<x-dc>`; the `<script type="text/x-dc" data-dc-script data-props='{"$preview":{"width":W,"height":H}}'>` block with `class Component extends DCLogic`).
- Style with the classes in `project/pd.css` and inline `style="…"`. Do NOT edit pd.css or any `X-*.dc.html`. Artboard-only rules may go in `<helmet><style>` (keep it short). Report gaps in the shared files in your final message.
- Icons: write `[[name]]` or `[[name:14]]` (sizes 12 14 18 20 24), names in `tools/icons.json`, then run `python3 tools/expand.py project/<Name>.dc.html` (in place, idempotent).
- Shared pieces via `<dc-import name="X-TitleBar" w="1440" hint-size="1440px,41px"></dc-import>` (never self-closed). Pieces and props: X-TitleBar (w), X-Rail (on = sessions|files|search|git|outline|meters|servers|settings|none, h), X-Sessions (sel = s1..s6|none, h), X-Files (sel = discount|test|prd|none, h), X-StatusBar (w), X-ChatPane (w,h), X-EditorPane (w,h), X-Dock (w,h). All take pixel sizes; pass them. A full window is `<div class="pd dark" style="width: 1440px; height: 900px"><div class="win">title bar · `.body`(rail, side, `.main`) · status bar</div></div>`; body height is 835.
- Two kinds of artboard: (1) full window, 1440x900; (2) state board: `<div class="pd dark doc" style="width: 1440px; height: Hpx; padding: 32px; …">` holding `.spec` boxes, each with a short `.cap` caption (the state's name only, no rationale) and the UI fragment at true size. Menus, popovers, sheets and toasts go on state boards so many are visible at once.
- Theme: root class `dark`, `dim` or `light`.
- Real elements: `<button>`, `<a href>`, `<input>` + `<label>`; `aria-label` on icon-only buttons. Static artboards: no handlers.
- Data tables (shortcut lists, the agent matrix, comparisons) are plain `<table class="tbl">`: one `<thead>` row, `<th scope="col">`, row header `<th scope="row">`, no colspan/rowspan, widths in % on the first row's cells only, no sc-for around rows.
- `{{holes}}` only for values from `renderVals()`; copy is literal markup. `&lt; &gt; &amp;` in text.
- Mark intentional scroll viewports (content cut by design) with `data-cut="1"`.

## Check every artboard you write
`node tools/shot.mjs <Name> [<Name2> …]` (from `design/canvas`) renders in headless Chrome with a local stand-in runtime, saves `scratchpad/shots/<Name>.png`, and prints lint lines: HOLE, CLIPPED, OUTSIDE-ARTBOARD, CONTRAST (<4.5:1), ROOT SIZE. Fix until clean, then Read the PNG and look: overlap, empty areas, cramped or uneven spacing, bad wraps. Muted text on `--highest` surfaces fails contrast in dim: use `--text` there.

## Coverage (hard requirement)
For every inventory ID you own, add one line to `design/canvas/coverage/<your-key>.tsv`:
`ID<TAB>status<TAB>artboard file(s)<TAB>spot, rule or change`
- status = `drawn` (visible on that artboard: name the spot), `behaviour` (nothing to draw: state the rule; still name the artboard where the nearest UI is, or `-`), `changed` (say what and why, and where it is drawn), `removed` (only when the spec removes it: cite the chapter, e.g. "E 4.3").
- Never write `drawn` unless you can point at it on the artboard. A feature that lives only in a menu or shortcut needs that menu or shortcut list drawn.
- Do not drop anything yourself. Put what you would drop, every changed or newly assigned shortcut, and other open choices in `design/canvas/coverage/<your-key>-decisions.md` (short bullets).
- You may point to another owner's artboard only for what the "contract" list in your task says it shows.
