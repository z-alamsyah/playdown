# Spec: `design/COVERAGE.md` and its check

Paths: inventories `playdown-desktop/design/inventory/{1-shell,2-chat,3-editor,4-settings}.md` (read only); coverage rows `playdown-desktop/design/canvas/coverage/<key>.tsv` (9 files: A B C1 C2 D E1 E2 S1 S2; 4 tab-separated fields: ID, status, artboard file(s), spot/rule/change) and `<key>-decisions.md` (9 files); artboards `playdown-desktop/design/canvas/project/*.dc.html`. Output: `playdown-desktop/design/COVERAGE.md`. Do not edit inventories, the spec in `docs/`, artboards (except the one case in step 1), or publish.

## 1. Corrections to the rows first (decided)
- Close Others / Close All (S-093, E-020, E-021 in `A.tsv`): the decided behaviour is the one drawn on State-Quit: "Closed 4 tabs. 2 with unsaved changes stay open." toast with "Review…"; nothing is asked and nothing is lost. Rewrite the three rows' last field to say that (status stays `changed`; say what changed against the old app, read the inventory row). Then look at `project/Main-Menus.dc.html`: if any visible copy there says these commands ask about unsaved files, change that copy to "Tabs with unsaved changes stay open" (smallest edit; then `node tools/shot.mjs Main-Menus` from `design/canvas` must print clean).
- C-023 (`B.tsv`): check that `project/Main-Split.dc.html` really shows a chat in one pane of a split. If yes, set the row to `drawn`, files `Main-Split.dc.html, Sessions-List.dc.html`, spot = where. If not, leave it and report.
- The title-bar button is now "New chat ⌘N" with a caret for other kinds (X-TitleBar). Where a row's text says the title bar has "New session ⌘N", change the words to "New chat ⌘N (caret: other kinds)". Do not change statuses.

## 2. `canvas/tools/build_coverage.py` (writes COVERAGE.md; re-runnable)
- Feature names: every inventory table row that starts `| X-NNN |` (X in S C E P N): feature = the second cell, plus " (" + a shortened third cell + ")" only when two IDs would otherwise have the same feature name. Escape `|`.
- Rows: all nine TSVs. "Where it lives" = the artboard names without `.dc.html`, then ": " and the last field. `-` when no artboard.
- Document structure:
  1. `# Playdown desktop design: coverage of the feature inventory`, two lines saying what this is, the canvas folder, and that the script built it (date).
  2. `## Counts`: a table status x area (S, C, E, P, N, total) and the grand total.
  3. `## Needs the user's decision`: the content of `canvas/coverage/decisions-merged.md` (step 3), included verbatim.
  4. `## Artboards`: by canvas page (read `canvas/tools/manifest.json`), name, size from the file's `$preview`, title. Mark files in the manifest that do not exist as "not written yet".
  5. One section per area in the order S, C, E, P, N: `## S: Shell (279)` etc. with a table `| ID | Feature | Where it lives | Status |`, rows sorted by ID. Exactly one row per ID.
- Status words exactly `drawn`, `behaviour`, `changed`, `removed`.

## 3. `canvas/coverage/decisions-merged.md` (you write this by hand, from the nine decisions files; the script includes it)
Short, no duplicates, plain words; every item cites its IDs. Three parts:
- `### Would drop (kept in the design until you decide)`: one bullet per item: what, where it is today, why dropping is proposed. Nothing in this list is removed in the design.
- `### Open choices`: one bullet per question, written so it can be answered yes or no, each ending with "Drawn now: …" (what the design shows today).
- `### Changed and new shortcuts`: one table `| Action | Old app | Now | Why |` holding EVERY shortcut that is new, moved, removed or behaves differently, from all nine files and from rows in the TSVs whose text mentions a changed key. Merge duplicates. Decided values to use when files disagree: ⌘N = New chat; ⌘⇧H = History; ⌘W closes the front tab of any kind (the window only when no tab is left; Close Window has no key of its own); ⌘X = End session when a terminal has focus (asks when working); ⌃Tab, ⌃⇧Tab and ⌃` use the real Control key on every platform; app shortcuts do nothing while a dialog is open; ⌘D = Don't save in the save sheet; Esc cancels a drag and closes the newest toast; ⌘Z undoes Trash and move from their toasts; in the Files tree Enter opens, F2 renames, arrows move; the picture viewer no longer closes on ⌃C.
- If two decisions files contradict each other and no decided value above settles it, list it under Open choices and say both sides.

## 4. `canvas/tools/check_coverage.py` (exit code 1 on any failure; prints a summary)
Checks, each printed as PASS/FAIL with the offending items:
1. Inventory IDs found = 813 (S 279, C 152, E 156, P 169, N 57).
2. Every inventory ID appears as a table row in COVERAGE.md exactly once; no row has an ID that is not in the inventory.
3. Every status is one of the four words.
4. Every artboard name used in a "Where it lives" cell exists as `project/<name>.dc.html`.
5. Every `drawn` and `changed` row names at least one artboard; every `removed` row cites a spec chapter (a chapter number such as "4.3" or the word "spec").
6. No unresolved text: no `TODO`, `TBD`, `{{`, `[[` in COVERAGE.md.
Then a WARN-only report written to `/tmp/playdown/drawn-spotcheck.txt`: for every `drawn` row, take each quoted phrase in its text ('…', "…", “…”; 3 characters or more) and look for it, case-insensitive and with whitespace collapsed, in the visible text of the named artboards including the pieces they import with `<dc-import name="…">` (strip tags, `<style>`, `<script>`, `<svg>`; unescape entities). List rows where NONE of the quoted phrases is found: ID, artboard, phrases. Rows without quoted phrases are counted but not listed. Print the three counts (checked and found, checked and not found, no phrase to check).

## 5. Run and report
Run the build, then the check, until checks 1 to 6 pass. Do not "fix" a failing check by changing an inventory or deleting a row. For each row in the spot-check list, open the artboard and decide: (a) the feature is visible under other words: rewrite the row's spot text to quote what is really there; (b) it is not visible on that artboard but is on another: point the row there; (c) it is not visible anywhere: do NOT edit the artboard; list it in your report. Rebuild and re-check after edits.

Report (under 180 words): the check's summary lines, the counts by status, the spot-check numbers, every row of kind (c), what you changed in step 1, and the paths of the files you wrote.
