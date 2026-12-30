# E1 decisions (Files tree, Go to overlay, Git view and diff, Outline)

## Would drop
- Nothing. No row I own is marked removed.
- S-058 double-click on a .html row no longer opens the browser; the row menu has "Open in browser". Say if double-click must stay too.
- S-111 the four "arrange panes" labels are one entry, "Arrange panes: grid (now one line)".
- S-113 "closes its terminals here" is not in the command label any more; the confirmation must say it.

## Shortcuts
- Changed: Enter in the tree opens the file (was: rename). Rename is F2 (new). S-062.
- New in the tree: ↑ ↓ move, → ← open / close a folder, a–z type to find a row. S-065.
- New: Esc cancels a drag (S-081); Esc and arrow keys work in every menu (S-080).
- Kept: ⌘⌫ delete, ⌘C copy path, ⌘-click, ⇧-click, Esc clears the selection, ⌘P, ⌘⇧P, ⌘⇧F, ⌘⇧O.
- Shown as the shared pieces have them, owner Main-Shortcuts: ⌘N New session, ⌘X End session, ⌘⌥↓ / ⌘⌥↑ next / previous session, ⌃` Toggle dock. The command list on Files-Search must follow that board if it differs.
- No key given to: Reveal active file in tree, Collapse all folders, Diff vs HEAD, next / previous change in a diff. Free to assign.

## Open choices
- One "Go to" overlay with three modes replaces three pickers; each old shortcut opens its own mode.
- Search gains Match case, Whole word, Regex, Include, Exclude and a Search sidebar view that keeps results. Replace in files is not added.
- The Git view is read-only: Changes list, folded Worktrees and Pull requests, footer "Read-only. Commit from a terminal." No stage, revert or commit.
- Diff tools added: previous / next change, count, inline view, ignore whitespace, swap sides, live update. A file not in HEAD opens as all added, not as an error.
- "Diff vs HEAD" is offered only for changed, tracked, local files.
- A folder dropped on a folder row asks: Copy into / Open as workspace. Dropped elsewhere it opens a new workspace tab. The open workspace is never replaced (S-039, S-087).
- New file, new folder and rename are inline fields in the tree, not prompt dialogs.
- Hidden folders (node_modules, .git…) are named under the tree and can be shown, greyed.
- A parent folder remembers which subfolders were open when it is collapsed.
- The tree shows git letters (M, A) and an unsaved dot. They need the engine's git status per file.
- Outline lists Markdown headings only (E-134); gains a filter and a "Here" mark; no collapsing.
- S-088 drop from Finder onto a server folder is not drawn on its own: only its upload block.
- Board heights raised: Files-Tree 1440x1360 (plan 1300), Files-Search 1440x1420 (plan 1100). canvas.json needs these sizes.

## Shared files
- pd.css has no `.md h3` rule; Files-Outline adds one in its own style block.
- `.hl` only passes contrast with the default text colour on dark; do not set a dark text colour on it.
