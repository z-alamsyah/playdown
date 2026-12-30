# S1 decisions: Settings (General, Shortcuts, Engine) and Meters

Artboards: Settings-General, Settings-Shortcuts, Settings-Engine, Settings-Meters.

## Proposed drops (nothing was removed by me)

- None. Every owned feature is drawn, changed or kept as a rule.
- Candidates if the owner wants less: the theme button that cycles (P-103, replaced by a menu), the pid-only tooltip in Top processes (kept as a rule).

## Changed or new shortcuts

- New default: `⌘N` "New session" (parent's choice; shown in Settings-Shortcuts). Today "New Claude session" has no default.
- `⌘F` inside the Settings tab focuses "Search settings". It stays rebindable.
- Fixed keys, shown with a lock and a reason: `⌘1`–`⌘9`, `⌘⇧N`, `⌘Q` `⌘H` `⌘M`, `↵` `⌘⌫` `Esc` in lists, Right `⌥` for voice. Open choice: should `⌘⇧N` be rebindable instead.
- Sample custom keys on the artboard (`⌃G`, `F5`, Close all tabs cleared) are examples, not new defaults.

## Changes to today's behaviour

- Settings is a tab page with 12 sections and a search field, not a modal with four tabs (P-001, P-002). The last section is remembered.
- One notification switch becomes four, plus the macOS permission state (P-025).
- Shortcuts: groups, search, conflict warning with Replace / Keep both / Cancel, per-row Reset and Clear, "Reset all…" confirms (P-160, P-161).
- "Keep both" keeps today's rule (the first action in the list wins) and marks both rows. Open choice: forbid duplicates instead.
- Now ask first: Uninstall the command (P-012), Reset all shortcuts (P-161), Clear history (N-028), Restart to finish counts every window (P-021).
- Updates: progress bar with Cancel, "New in 1.3.0" list, an "up to date" line in the row (P-017 to P-019).
- Processes: "End" / "End process?" / "Force quit" / "Force quit?" as words (P-110, P-111).
- After "Log in to Claude Code", Meters refreshes by itself (P-117).
- Card part "Terminals" is named "Sessions on this account" (P-119).
- Agent counts move from the status bar to the title-bar chips (P-102).
- Keep awake is also a row in Settings › Engine and is remembered (P-092, N-037).

## Open choices for the owner

- "Check by itself once a day" for updates: drawn as an optional switch, off by default. The spec says no telemetry and today the app only checks on click. Drop the switch if any background request is unwanted.
- `playdown <path>` opening a file: the help text promises it, today only folders work. Drawn as "Opens a folder or a file".
- Engine mode is labelled "Keep Playdown running in the background". The spec name "Run Playdown as Engine" can be put back.
- "CPU and memory in the status bar" lives in Appearance. It could live in Engine next to the history row.
- Meters page: history ranges 1 hour / 24 hours / 7 days assume the engine keeps 7 days. The spec does not give the length.
- Chart colours (System `#388bfd`, Engine `#db6d28`, Desktop `#a371f7`, All agents `#1b9aaa`) were checked for the dark theme only. Dimmed and Light need their own steps.
- Gauge word for an unknown reading is "Not known" with "n/a".

## Not drawn, kept as rules

- Terminal output of `playdown --update` (P-015) and the "Copied" state of Copy command (P-022).
- "Reading…" on the Refresh button (P-113) and in the Sessions list (P-120).
- Zoom, JSON and annotate shortcut rows in Settings (P-164): same row pattern, drawn only on Main-Shortcuts.
- Remembered layout (P-167) has no screen of its own.
