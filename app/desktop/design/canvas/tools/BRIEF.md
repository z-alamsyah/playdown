# Playdown desktop, design v2: brief for everyone who draws a board

Version 1 was rejected: too much text, confusing, "AI-looking". Version 2 is a clean sheet. Read this whole file before drawing.

## The user's rules (they outrank everything)
1. Chat looks 100% like the mobile app. Use only the `c-` classes of `project/chat.css` and the markup of `src/chat-kit.html`. Never restyle chat.
2. Everything else is quiet and almost wordless. Text belongs in session content and file content.
3. No pill tabs, no badges in tabs, no big blue "New" button, no form-like pages.

## Hard rules, check every board
- One fact, one place: a status, branch, folder or count appears once per window.
- Main-window chrome (all text outside session content, file content and the names of sessions, files, folders): 12 words or fewer at rest. No shortcut is visible at rest: shortcuts live in tooltips, menus and the palette.
- Controls are icon buttons (`.ib`) with a tooltip (`aria-label` always). A text label only on the primary or dangerous button of a dialog, and in menus.
- No descriptions under options, no helper paragraphs, no banners, no "what this does" text. A settings row is a short name and a control. Real risk (data loss, dangerous mode, access from outside) may carry ONE short sentence (`.risk`).
- Status is a mark (shape + colour), the same everywhere, never a word beside it: `<<m-work>>` Working (blue open ring, turning), `<<m-need>>` Needs you (amber disc), `<<m-done>>` Finished (green check), `<<m-fail>>` Failed (red triangle), `<<m-off>>` Disconnected (dashed ring). Idle has no mark. The name is the mark's `aria-label` and tooltip.
- Secondary actions appear on hover AND in the right-click menu AND in the menu bar or palette. Nothing depends on hover alone.
- Groups are made by space and alignment: no boxes around groups, no divider lines between rows, no coloured or uppercase headings, no cards in cards, no gradients, no stat tiles, no blue text links used as buttons, no chips/pills as decoration. One accent colour (`--accent`), used for the active-tab mark, focus and the one primary button.
- Dialog: one title, at most one line under it, buttons. Empty state: one icon or one short line, and one action.
- Never use `--faint` for chrome text (fails 4.5:1); use `--muted` or `--text`. (Chat keeps the mobile colours.)
- English UI copy, sentence case, no emoji, fictional data only.

## How the window is arranged (concept A, decided)
- No title text, no status bar, no rail, no workspace tabs, no session header.
- ONE top row, 44 px: on the sidebar: traffic lights, hide-sidebar, three view icons (Sessions = chat glyph, Files = file glyph, Search = magnifier). On the main area: the first pane's tabs as plain text, a `+`, and at the far right the dock toggle. For a markdown or HTML file the preview toggle (eye / pencil) sits left of the dock toggle.
- Sidebar, 248 px, background `--low`, no border. Folders are plain group labels (`.grp`, 11.5 px, muted): the same groups in all three views. Sessions view: under each folder its sessions (`.row`: kind glyph chat or term, name, mark at the right). Files view: under each folder its tree (`.tr`). Search view: field + results grouped by file. Worktrees are sub-groups with a branch glyph; a server folder is a group with a server glyph.
- Sidebar foot (40 px, icons only): Open folder at the left; Meters, Keep awake, Settings at the right. Other marks appear there only while they are true: a device is connected (`devices`), the engine is not reachable (`cloudoff`), voice is recording.
- Tabs (`.strip` > `.tab`): plain text on the background. Active tab = text colour + weight 600. The focused pane's active tab also has a 2 px accent line under it. Close `×` only on hover (also ⌘W, middle click, menu). An unsaved file shows a dot (`.unsaved`) after its name. No icons, no badges in tabs. Status marks stay in the sidebar; only when the sidebar is hidden they move in front of the tab name.
- `+` after the last tab starts a chat at once, in the folder of the active tab: an empty chat with the mobile composer focused. In the dock `+` starts a terminal at once. Right-click or long-press on `+` gives the other kinds (New chat, New terminal, New agent terminal, Resume…, New worktree…, Pull request…). Hovering a folder label in the sidebar shows a `+` for that folder.
- Splits: every pane has its own tab strip (`.strip.sm`, 36 px, when it is not in the top row). Panes are divided by one 1 px line. Split by dragging a tab to a pane edge, by the tab menu, View menu, or the split icon that shows at the right of a strip on hover.
- Dock: one extra pane group at the bottom or right, shown/hidden with the top-right icon. New terminals open there.
- A session is not a tab: closing a tab leaves the session running in the sidebar. "End session" stops it and asks first while it is working.
- Chat pane: only the mobile chat (centred column, 740 max). Desktop extras appear on hover or in menus: copy and fork beside the time of your message, copy beside a reply's time line, drop outline while dragging files.
- Editor pane: under the tabs a jump bar (`.jump`): path segments, then the symbol (click = outline), and line:column at the right (click = go to line). Then the file.
- Settings is its own window (⌘,). Meters, History and Agent setup are tab pages in the main window.
- The words live in the menu bar (Playdown, File, Edit, View, Go, Session, Window, Help), context menus and the palette (⌘P files, sessions, commands).

## Sample data (fictional)
Folders: harbor-shop (~/code/harbor-shop, branch feat/discount-codes), tide-api, notes-site. Sessions in harbor-shop: "Discount codes at checkout" (chat, needs you: Bash `pnpm test discount`), "Fix flaky cart test" (chat, working), "pnpm dev" (terminal, working), "Rollout notes" (chat, finished), "PR 214 review" (terminal, failed, exit 1), "zsh" (terminal, idle). tide-api: "Rate limit headers" (chat, working). Files: src/checkout/discount.ts, discount.test.ts, totals.ts, src/cart/cart.test.ts, docs/prd-checkout.md, docs/checkout-flow.png, README.md, package.json. Worktrees: fix/cart-test, pr-214. Server: dev@buildbox; tailnet machines buildbox, studio-mini, lab-linux. Devices: "Pixel phone", "Studio tablet". Account: sam@example.com, plan Max. Models (from the engine): Opus 5.5, Fable 5.2, Sonnet 5.5, Haiku 5.5. Modes: Manual, Accept edits, Plan, Auto, Bypass permissions (dangerous).

## Files and build
- Sources: `design/canvas/src/boards/<Name>.html` (one board), `src/parts/<name>.html` (shared pieces), `src/desk.css` (desktop chrome; ask before adding rules, or put board-only rules in the board's `<style>`), `project/tokens.css` and `project/chat.css` (mobile values: never edit).
- A board file starts with `<!-- board w=1440 h=900 title="Short name" [radius=12] [interactive] -->`, may hold one `<style>…</style>` (board-only CSS) and one `<script type="logic">…</script>` (methods of `class Component extends DCLogic`, default `renderVals() { return {}; }`), then exactly one root element.
- Full window: `<div class="pd dark win" style="width: 1440px; height: 900px"> <aside class="sb"><<sbtop view="sessions">><<sessions sel="s1">><<sbfoot>></aside> <main class="main"> … </main></div>` with `radius=12` in the header. Themes: `dark`, `dim`, `light` on the root.
- Board of pieces (menus, dialogs, states): `<div class="pd dark board" style="width: Wpx; height: Hpx">` holding `<div class="piece"><div class="cap">Name of the state</div> …the piece at true size… </div>`. A caption is a name, at most 5 words, never an explanation. Put a piece that is part of a window inside `<div class="frame" style="width:…;height:…">`.
- Reference boards (menus, shortcuts, foundations) use `<div class="pd dark ref">`; these may hold words.
- Parts: `<<name a="1">>`; block parts `<<name>>…<</name>>`. Marks: `<<m-work>> <<m-need>> <<m-done>> <<m-fail>> <<m-off>>`. Sidebar: `<<sbtop view="sessions|files|search">>`, `<<sessions sel="s1..s7" new="New chat">>`, `<<tree sel="discount|test|prd|pkg">>`, `<<sbfoot awake="on" on="meters|settings" extra="…">>`. Code with line numbers and colours: `<<code lang="ts|json|md" start="1" cur="12" g="10:ga,12:gm,13:gd" row="5:add,6:del" find="text">>raw lines<</code>>` inside `<div class="code">`.
- Icons: `[[name]]` (20 px) or `[[name:16]]`, Material glyphs, names in `tools/icons.json` (same set as the mobile app: chat term pc folder file search plus gear close check down right more mic up stop edit shield spark list copy history branch diff comment …). Chrome icon buttons use 18 px, rows 16 px.
- Real elements: `<button>`, `<a href>`, `<input>` + `<label>`; `aria-label` on every icon-only button. Close every element, quote every attribute. `{{holes}}` only for values from `renderVals()`; all copy is literal markup. Escape `&lt; &gt; &amp;` in text. Tables: plain `<table>` with one `<thead>` row.
- Build: `python3 tools/build.py [Name …]` (from `design/canvas`) writes `project/<Name>.dc.html` and `project/canvas.json`. Render and lint: `node tools/shot.mjs <Name>` saves `scratchpad/shots/<Name>.png` and prints HOLE, CLIPPED, OUTSIDE-ARTBOARD, CONTRAST, ROOT SIZE lines. Fix until clean (chat's own `--faint` time texts are a known exception), then LOOK at the PNG: overlap, clipping, uneven spacing, and count the chrome words.
- Mark a scroll viewport that is cut on purpose with `data-cut="1"`.

## Coverage
Every inventory ID (list: `tools/ids.tsv`, details: `tools/feature-brief.md`) must be findable. For each ID your board covers, add a line to `design/canvas/coverage/<Board>.tsv`: `ID<TAB>status<TAB>board<TAB>spot or rule`. status = `drawn` (visible on that board: name the spot), `behaviour` (nothing to draw: the rule), `changed` (what and why, where drawn), `removed` (only when the spec says so, with chapter). A feature reached through a menu, tooltip or palette counts as drawn only on a board where that menu, tooltip or palette entry is visible. Drop nothing yourself: write proposals and every changed or new shortcut to `design/canvas/coverage/<Board>-decisions.md`.
