# Spec: corrections to the shared files

Work in `playdown-desktop/design/canvas`. Read `tools/BRIEF.md` first. Do not publish. Do not change any design beyond what is listed. After every step run the check at the end.

## 1. `project/pd.css`

1. Tool verb colour clash. `.v` is also the syntax "variable" colour, so `.th .v` (the bold verb on tool cards) turns orange. Change the rule `.th .v{font-weight:600}` to `.th .v{font-weight:600;color:var(--text)}`.
2. Light theme contrast. In the `.light{…}` block set `--sc:#ebf3fc` (was `#dfeaf8`) and `--warn:#8a5c00` (was `#9a6700`).
3. Keyboard hint inside a primary button. Replace the rule `.btn.prim kbd{…}` with `.btn.prim kbd{background:transparent;border-color:transparent;color:var(--on-pri);padding:0;min-width:0}`.
4. Helper colours must win over component colours. At the very END of the file add again: `.mu{color:var(--muted)}.pri{color:var(--pri)}.okc{color:var(--ok)}.warnc{color:var(--warn)}.dangerc{color:var(--danger)}`.
5. Search highlight keeps readable text: change `.hl{…}` to `.hl{background:rgba(210,153,34,.40);border-radius:2px;color:var(--text)}`.
6. Markdown level 3 heading: add `.md h3{font-size:15px;font-weight:650;margin:14px 0 6px}` after the `.md h2` rule.
7. Editor written as one `<div>` per line: add `.ed.lines{white-space:normal}.ed.lines>div{white-space:pre}` after the `.ed .cur` rule.
8. Sheets may be wider: no change to `.sheet`; inline `width` already overrides it.

## 2. `project/X-EditorPane.dc.html`
On the element `class="ed grow mh0 hid"` add the class `lines` (so the blank line between code lines goes away).

## 3. `project/X-TitleBar.dc.html`
⌘N is "New chat". Replace the single button `New session ⌘N` with a split button: `<button class="btn prim sm">[[plus:14]]New chat<kbd>⌘N</kbd></button>` followed by `<button class="btn prim sm" aria-label="Other kinds of session" style="padding: 0 5px; margin-left: -6px">[[down:14]]</button>`. Run `python3 tools/expand.py project/X-TitleBar.dc.html`.

## 4. `project/X-StatusBar.dc.html`: show file facts only when a file tab is in front
New string props, all optional: `file` (path; empty = no file in front), `unsaved` ("yes" shows the Unsaved item), `pos` (e.g. "Ln 12, Col 5"), `counts` (e.g. "64 words · 18 lines"), `theme` (default "Auto (Dark)"). Defaults in `renderVals()`: `file: ''`, `unsaved: ''`, `pos: ''`, `counts: ''`, `theme: 'Auto (Dark)'`. Expose booleans `hasFile`, `isUnsaved`, `hasPos`, `hasCounts` and wrap the four items in `<sc-if value="{{ hasFile }}" hint-placeholder-val="{{ false }}">…</sc-if>` etc. The path item reads `{{file}}`, the theme item reads `Theme: {{theme}}`. Declare the props in `data-props` with `"editor":"text"`. Everything else in the bar stays.

Then set the props on every artboard that imports `X-StatusBar` (find them with `grep -l 'name="X-StatusBar"' project/*.dc.html`):

| Artboard | Props to add on its `<dc-import name="X-StatusBar" …>` |
|---|---|
| Main-DockBottom, Term-Drop, Term-Panes, Term-Remote | `file="src/checkout/discount.ts" unsaved="yes" pos="Ln 12, Col 5" counts="64 words · 18 lines"` |
| Editor-Text | `file` = the path its own breadcrumb shows, `unsaved="yes"` only if its context bar shows the Unsaved chip, `pos="Ln 12, Col 5"`, `counts` matching what its own status area says (else "64 words · 18 lines") |
| Editor-Preview, Editor-Annotate, Files-Outline | `file="docs/prd-checkout.md" pos="Ln 15, Col 1" counts="140 words · 35 lines"` (no `unsaved`) |
| Files-Git | `file="src/checkout/discount.ts"` only |
| Main-Light, Chat-Light | `theme="Light"` and no file props |
| every other importer (Main, Main-Collapsed, Main-DockRight, Main-Split, Chat-Skills, Sessions-*, Settings-*) | no file props (the front tab is a chat, a page or a session) |

If an artboard draws its OWN status bar markup instead of importing the piece, leave it.

## 5. `tools/support.js` lint (local preview tool only)
- Skip the contrast check for text inside `.dis`, `[disabled]` or `[aria-disabled="true"]` (disabled controls are exempt).
- Do not report OUTSIDE-ARTBOARD or CLIPPED for text that sits inside an element with `data-cut` or class `ell`.
- `tools/shot.mjs`: when Chrome times out, retry that artboard once before reporting a failure.

## 6. Check
Run `node tools/shot.mjs` over EVERY artboard in `project/` (pass all names; run them in groups of about 10). Every line must end in `clean`, except findings that existed only because of the items fixed above. For any artboard that now reports a new finding caused by these edits, fix it in that artboard with the smallest change (do not restyle). Then build review sheets: for each canvas page prefix (`Main`, `Sessions`, `Chat`, `Term`, `Files`, `Editor`, `Settings`, `State`, `X`) make one PNG `scratchpad/shots/sheet-<prefix>.png` that shows that group's screenshots side by side at half size with the file name above each (write a small HTML page with `<img>` tags and screenshot it with headless Chrome, or use `sips`; put the helper in `tools/sheets.mjs`). The scratchpad path is `/tmp/playdown`.

## Report (under 120 words)
What changed, the lint result per artboard that is not clean (with the reason), and the paths of the review sheets.
