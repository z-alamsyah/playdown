# A decisions (Main window: layout, start page, splits, dock, windows, menus, shortcuts)

## Would drop
- S-033 stacked sidebar sections (Files, Servers, Meters and Outline shown together). The rail now shows one view at a time. Not drawn; say if stacking must stay.
- S-031 / E-030 Agent setup as a rail item and as a tab of its own. It is a section of Settings, reached from the rail's Settings, the Playdown menu and the palette.
- S-226 character count in the status bar. The bar reads "64 words · 18 lines"; characters are not shown.
- S-002 / E-031 "Playdown — tab name" in the title bar. The name shows in the Window menu and the system window title.
- S-236 one-click theme cycle. The status bar opens a Theme menu.
- S-237 Settings button in the status bar. Settings is on the rail and in the Playdown menu.
- Nothing I own is marked removed.

## Shortcuts: new defaults
- New chat: ⌘N (had no key).
- Resume from history: ⌘⇧H (had no key).
- Files tree: ↑ ↓ move, → ← expand and collapse, F2 renames, letters jump to a name.

## Shortcuts: changed
- Files tree Enter opens the file or folder. It used to rename (now F2).
- ⌘W closes the tab; with no tab open it closes the window. Close Window has no key of its own, which ends the ⌘W clash between the menu and "Close tab".
- ⌃Tab, ⌃⇧Tab and ⌃` use the real Ctrl key on every platform. Off macOS these defaults could never match.
- ⌘⌥↓ / ⌘⌥↑ walk the Sessions list (all sessions), dock open or not. They used to switch terminal sessions only while the panel was open.
- ⌘X is "End session": still only with a terminal focused, and it asks first while the session is working.
- ⌃` shows or hides the dock; ⌘J moves focus between dock and editor, also when the group shows a preview, image or diff.
- ⌘⌥→ / ⌘⌥← now move keyboard focus into the group.
- ⌘P finds files, sessions and commands in one box. ⌘⇧P still opens the command list.
- App shortcuts are off while a dialog is open (⌘W used to close a tab behind the prompt).
- ⌘↵ in the Pull requests and Skills lists stays, and the same action is also a button on the row.
- Not set by default, as before: Meters, Keep awake, Voice input (Right ⌥ is fixed), Show as chat / as terminal, Skills, Pull requests, Agent setup.

## Open choices
- Launch (S-011, E-014): I drew "windows, workspace tabs and tab layout reopen; the start page shows only when no folder is open". The old app always began on the start page. Confirm.
- `playdown <dir>` (S-012) opens a workspace tab in the focused window only. `playdown <file>` (S-013) now opens the file as a tab. Confirm both.
- Close Others / Close All (S-093): they now ask about unsaved files instead of silently keeping those tabs open.
- Empty group (E-012): a group left empty by closing its last tab stays, with actions and "Close group"; one emptied by dragging its last tab out closes by itself.
- Window colour (S-003): 3 px stripe plus the workspace tab underline instead of a filled title bar. The colour is also set from the workspace tab menu.
- Menu names: "Session" and "Terminal" are separate menus; "Close Window" sits in File. Say if the Window menu should keep it too.
- No keyboard way to resize splits or the dock yet (E-010, N-041). Suggest "Even out groups" in the View menu; not drawn.
- Split down has a menu item and no default key.
- The Windows, Linux key column on Main-Shortcuts is a plan only (N-056).

## Gaps in shared files (not changed by me)
- pd.css, light theme: four contrast failures (primary on rail and status "on" items, primary inline code on raised surfaces, warn text on warn chips, white on the kbd inside a primary button). Main-Light carries local overrides: `--pri:#0860ca; --warn:#8a5d00; .light .btn.prim kbd{background:rgba(0,0,0,.2)}`.
- X-ChatPane: the context bar wraps below about 880 px wide. Local fix in Main-Split: `.cbar>span{white-space:nowrap;flex-shrink:0}`.
- X-EditorPane / `.ed`: line `<div>`s inside `white-space:pre` render a blank line between lines. Local fix: `.ed{white-space:normal}.ed>div{white-space:pre}`.
- X-StatusBar always reads "Theme: Auto (Dark)", the harbor-shop branch and discount.ts path, also on Main-Light and with other tabs in front. It needs props.
- X-Rail always shows the "1" badge on Sessions, also in the notes-site window on Main-Windows.
- tools/shot.mjs flags OUTSIDE-ARTBOARD for text inside `data-cut` viewports and for ellipsized text.
