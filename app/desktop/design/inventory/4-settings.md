# Inventory 4: Settings, Meters, Remote and pairing, Telegram, Agent setup, Quota, Updates, CLI, Keep awake, Voice, Notifications

Source: Playdown Tauri desktop v0.41.1 snapshot (`tauri-src`), read-only. Code was read, the app was not run. Items marked **(unsure)** are not proven by the code that was read.

**File names in the Source column**

| Name | Folder |
|---|---|
| Settings, MetersPanel, PairDevice, PairedDevices, StatusBar, Sidebar, PromptModal, TerminalView `.svelte` | `src/lib/components/` |
| settings, meters, pairing, keepAwake, appUpdate, voice, keymap, terminal, ui `.svelte.ts` | `src/lib/stores/` |
| AgentSetupPane, Matrix, RuleEditor, RepoInstall `.svelte`, store.svelte.ts | `src/lib/agentcfg/` |
| `*.rs` | `src-tauri/src/` (agentcfg files in `src-tauri/src/agentcfg/`) |
| App.svelte, app.css | `src/` |

Rows give the first line of the relevant block. The spec has its own requirement IDs (D-xx, E-xx, N-xx, K-xx); the N-001 style IDs in section 2 are this inventory's, not the spec's.

---

# Section 1: what exists in the Tauri app

## 1.1 Settings window (shell)

| ID | Feature | Where it lives / how reached | States and details | Source |
|---|---|---|---|---|
| P-001 | Settings modal | Cmd+, ; gear in status bar (title "Settings (⌘,)"); command palette "Open settings"; deep links from Meters | Title "Settings"; width min(560px, 92vw), max height 84vh; "×" (label "Close"); click on backdrop closes. No Esc-to-close in this component. App shortcuts are blocked while it is open | Settings.svelte:600-619; app.css:1441; StatusBar.svelte:184; App.svelte:325 |
| P-002 | Four tabs | Top of the modal | General (default), Terminal & agents, Remote, Shortcuts. The last tab is not remembered; a deep link can open "Terminal & agents" directly | Settings.svelte:161-171; App.svelte:43 |
| P-003 | Toast messages | Used by nearly every action below | One at a time, kinds error / ok, default 4 s (2-6 s set per call) | ui.svelte.ts:49 |
| P-004 | Prompt dialog (single text input) | Used by "Rename device" and others | Title, optional detail, input pre-filled and selected; Enter submits, Esc or backdrop cancels; multiline variant uses Cmd/Ctrl+Enter; an empty value does nothing | PromptModal.svelte:24-60 |

## 1.2 Settings: General

| ID | Feature | Where it lives / how reached | States and details | Source |
|---|---|---|---|---|
| P-005 | Theme | General, segmented control | Auto / 🌙 Dark / 🌗 Dimmed / ☀️ Light. Default Dark, Auto off | Settings.svelte:625-639; settings.svelte.ts:64-66 |
| P-006 | Auto theme schedule | Theme = Auto | Dark 18:00-06:00, Dimmed 06:01-10:00 and 15:01-17:59, Light 10:01-15:00. Help text "Follows the clock: … Right now: <theme>". Re-checked every 60 s and on window focus. It follows the clock, not the macOS appearance | settings.svelte.ts:262-275 |
| P-007 | Title bar color | General, five swatches | orange #ff3e00 (default), plain, skyblue #0ea5e9, darkred #991b1b, green #15803d. **Per window**. Also sets the highlight color. Tooltip is the raw key name | Settings.svelte:640-654; settings.svelte.ts:29-42 |
| P-008 | Sidebar position | General | Left (default) / Right | Settings.svelte:655 |
| P-009 | Zoom | General; also shortcuts, pinch, status bar | "−", "N%" (click resets), "+". Range 50-300 %, step 10 %; pinch step 5 % | Settings.svelte:662; tauri/zoom.ts:4-6; App.svelte:195 |
| P-010 | JSON: "Sort keys on format / minify" | General | On / Off, default Off | Settings.svelte:1310-1320 |

## 1.3 CLI (`playdown` command)

| ID | Feature | Where it lives / how reached | States and details | Source |
|---|---|---|---|---|
| P-011 | Install the command | General, "Command line" | Button "Install" / "Installing…". Text "Lets you run…". Tries /opt/homebrew/bin, /usr/local/bin, ~/.local/bin. Toast `Installed: run "playdown ." in any folder.` | Settings.svelte:139-156, 672-694; lib.rs:712-798 |
| P-012 | Installed state and uninstall | Same row | Badge "Installed", path shown ("At <path>: run playdown . in any folder from your terminal."). "Uninstall" / "Removing…", toast "The playdown command was removed.". No confirm | Settings.svelte:672-694 |
| P-013 | Install errors | Inline under the row | "No writable PATH dir (tried …)"; other systems: "The 'playdown' command installer is macOS/Linux only." Only scripts it wrote itself are recognised | lib.rs:712-798 |
| P-014 | `playdown [path]`, `playdown .` | Terminal | Opens the folder. If the app already runs, the main window is focused and opens it. Only folders work, although the help text says "(or file)" | main.rs:4-52; lib.rs:53, 805; App.svelte:86-95 |
| P-015 | `playdown --update` | Terminal | Prints "Updating Playdown to the latest release…", then "Update complete. If Playdown is already open, quit and reopen to finish." or "Update failed. Install manually from …". Windows: "Auto-update isn't supported on Windows yet." | main.rs:4-52 |
| P-016 | `--version` / `-v`, `--help` / `-h` | Terminal | Version and usage | main.rs:4-52 |

## 1.4 App updates

| ID | Feature | Where it lives / how reached | States and details | Source |
|---|---|---|---|---|
| P-017 | Version and check | General, "Updates" | "vX"; "Check for update" / "Checking…". Only on click ("Playdown asks GitHub only when you click."). No automatic check, no release notes | Settings.svelte:696-734; appUpdate.svelte.ts |
| P-018 | Up to date | After a check | Toast "Playdown is up to date (vX)." | appUpdate.svelte.ts:32 |
| P-019 | Update in place | macOS, app at /Applications/Playdown.app | " · vX available", "Update to vX" / "Updating…". Note "Downloads the new version from GitHub. Your terminals keep running; a restart finishes it." No progress bar, no cancel; limit 600 s; quitting stops it | Settings.svelte:696-734; app_update.rs |
| P-020 | Restart to finish | After install | " · vX installed", button "Restart to finish", note "Terminals and agents keep running until you restart." | Settings.svelte:696-734 |
| P-021 | Restart confirm | "Restart to finish" | Title "Restart into vX?", OK "Restart". Body "Every Playdown window closes and Playdown opens again." plus, when true, "N terminals in this window, with any agent running there, will be closed." and "Unsaved changes will be lost." Counts this window only | appUpdate.svelte.ts:53-65 |
| P-022 | Update by command | Linux | "Copy command" / "Copied" (`playdown --update`) | Settings.svelte:696-734 |
| P-023 | Update by download page | Other installs | "Open the download page" (GitHub release) | Settings.svelte:696-734 |
| P-024 | Update errors | Same row | "Could not check for an update: …", "Update failed: …", "No recent release has a build for this computer.", "The installer finished, but the app is still vX." | appUpdate.svelte.ts; app_update.rs |

## 1.5 Settings: Terminal & agents

| ID | Feature | Where it lives / how reached | States and details | Source |
|---|---|---|---|---|
| P-025 | Notifications switch | "Notify when a background agent needs input / finishes" | On (default) / Off. Also controls the command notifications in 1.13 | Settings.svelte:741 |
| P-026 | Failed command marks | "Show failed commands (zsh; new terminals)" | On (default) / Off. New terminals only | Settings.svelte:748 |
| P-027 | Agent command | "Agent command (“New agent terminal”)" | Text, default `claude`; empty goes back to the default | Settings.svelte:755; settings.svelte.ts:419 |
| P-028 | Meters in status bar | "CPU and memory in the status bar" | Off (default) / On | Settings.svelte:766-779 |

## 1.6 Agent accounts and quota (quota-axi)

| ID | Feature | Where it lives / how reached | States and details | Source |
|---|---|---|---|---|
| P-029 | quota-axi install | Terminal & agents, "quota-axi" row; Meters "Connect in Settings" | "v0.1.74, about 5 MB from npm". "Install" / "Installing…" + "Stop". Notes "npm is installing quota-axi." and "Install puts quota-axi X in ~/.playdown/tools; nothing in it runs at install time." Toast "quota-axi X installed: connect the agents you use below." Limit 10 min | Settings.svelte:781-950, 252; quota.rs |
| P-030 | quota-axi installed / update / uninstall | Same row | Badge "Installed", "vX, in ~/.playdown/tools", "Update to X", "Uninstall" (**no confirm**): toast "quota-axi removed, with its cache and Keychain grants." | Settings.svelte:275, 781-950 |
| P-031 | Node.js missing | Same row, when Node is older than 22.19 or absent | "Install Node.js" (disabled without Homebrew) / "Installing Node.js…" + "Stop"; "Homebrew is installing Node.js: this takes a few minutes."; "quota-axi runs on Node.js 22.19 or newer (the newest found here is X)." and either "Install Node.js uses Homebrew." or "Install it from nodejs.org, then reopen Settings." Limit 20 min. Toast "Node.js X installed: now install quota-axi." | Settings.svelte:254, 781-950; quota.rs |
| P-032 | Stop an install | "Stop" button | Toast "Install stopped." | Settings.svelte:100, 258 |
| P-033 | Provider list | Below quota-axi | 19 providers: Claude Code, Codex, Cursor, GitHub Copilot, Grok, Kimi, Z.AI, Antigravity, Alibaba, OpenCode Go, Command Code, MiniMax, MiMo, DeepSeek, OpenRouter, ElevenLabs, Devin, Muse, Higgsfield. Loading "Looking for agent logins on this computer…". Sorted by state | Settings.svelte:781-950; quota.rs:45-65 |
| P-034 | Provider login state | Per row | "Login found" / "Login in the macOS Keychain" / "Login expired: the agent renews it when you next use it" / "Not set up on this computer" | Settings.svelte:781-950 |
| P-035 | Connect / Disconnect provider | Per row | Badge "Connected". Toasts "X connected: its plan limits show in Meters." / "X disconnected." No confirm | Settings.svelte:362 |
| P-036 | Allow Keychain access | Claude Code, Cursor, GitHub Copilot, Muse | "Allow Keychain access" → "Waiting for macOS…" (120 s). Results "Keychain access allowed: X's plan limits show in Meters." / "Keychain access was not given." An explanation paragraph is shown | Settings.svelte:377-383, 933-941 |
| P-037 | Show all / hide | End of the list | "Show all 19 providers" / "Hide the ones not set up" | Settings.svelte:781-950 |
| P-038 | Check again | End of the list | Re-reads logins | Settings.svelte:781-950 |
| P-039 | Privacy paragraph | End of the section | Text about what is read and sent | Settings.svelte:943 |
| P-040 | Add another account | Claude Code and Codex only | "Add another X account" / "Cancel", "· N found on this computer"; input placeholder "work", hint "work → ~/.claude-work, or a folder path"; Enter adds, Esc cancels, "Add" | Settings.svelte:880-930 |
| P-041 | Accounts found on this computer | Opened add row | "Found on this computer", each with "Add" | Settings.svelte:181, 880-930 |
| P-042 | Extra account row | Under its provider | Path plus "Login found" / "Login in the macOS Keychain" / "Login expired: log in again" / "No login yet" / "Checking…" | Settings.svelte:880-930 |
| P-043 | Log in to an extra account | "Log in" on the row | Opens a terminal with CLAUDE_CONFIG_DIR or CODEX_HOME set and closes Settings. Toast "Log in to X (tag) in the new terminal, then press Check again in Settings." | Settings.svelte:354 |
| P-044 | Remove an extra account | "Remove" | **No confirm**. Toast "… removed from Playdown. The folder and its login stay." | Settings.svelte:346 |
| P-045 | Account folder errors | Toast | "Use a short name (letters, digits, - or _) or a folder path."; "~/.claude is the default account: it is already there."; "Use a folder path without \"..\"."; "… without \":\" or quotes."; "… is a file, not a folder." At most 8 folders; the rest are dropped without a message | quota.rs:480, 533-592 |

## 1.7 Claude Code status line

| ID | Feature | Where it lives / how reached | States and details | Source |
|---|---|---|---|---|
| P-046 | Claude Code login state | Terminal & agents, "Claude Code" | "Checking Claude Code…"; "Claude Code was not found on this computer."; email · plan; "Logged in"; "Not logged in" | Settings.svelte:952-988 |
| P-047 | Connect / Disconnect status line | Same row | "Connect" / "Connecting…", "Disconnect" / "Disconnecting…". Edits ~/.claude/settings.json, backup settings.json.playdown-bak. Result toast | Settings.svelte:203-211; agent_setup.rs |
| P-048 | Log in | When not logged in | Opens a terminal; toast "Log in to X in the new terminal, then connect it here." | Settings.svelte:221 |
| P-049 | Check again | Same row | "Check again" / "Checking…" | Settings.svelte:952-988 |
| P-050 | Status line errors | Toast | "settings.json is not valid JSON (…); nothing was changed", "Claude Code is not logged in: log in first", "could not back up settings.json" | agent_setup.rs |

## 1.8 Voice input (beta)

| ID | Feature | Where it lives / how reached | States and details | Source |
|---|---|---|---|---|
| P-051 | Voice on / off | Terminal & agents, "Voice input (beta)" | "Hold right Option to talk" Off (default) / On; On is disabled until engine and model are there. Toast "Voice input is on: hold right Option to talk." Other systems: "macOS only for now." | Settings.svelte:85, 990-1083 |
| P-052 | whisper.cpp install | Same section | "Installed" + path / "Install" (Homebrew) / "Installing…" + "Stop". Without Homebrew: "Needs Homebrew: install it from brew.sh, then press Refresh below." Toast "whisper.cpp installed. Now download a model." No uninstall | Settings.svelte:990-1083; voice.rs |
| P-053 | Model choice | Same section | Select of files in ~/.playdown/models of at least 10 MB; placeholder "Choose…" | Settings.svelte:990-1083 |
| P-054 | Model download | Same section | "Download (574 MB)", "Get the recommended model (574 MB, more accurate).", progress "x / 574 MB" with bar and "Stop". Checksum verified. Toasts "Model downloaded and checked. Now install whisper.cpp.", "Download stopped." No delete | Settings.svelte:119, 990-1083; voice.rs |
| P-055 | Language | Same section | Auto (default) / Indonesian / English | Settings.svelte:990-1083 |
| P-056 | Refresh | Same section | Re-checks engine and models | Settings.svelte:990-1083 |
| P-057 | Push to talk and tap mode | Right Option; shortcut or palette "Voice input (hold to talk, or tap to start / stop)" | Starts after 150 ms hold; a tap under 250 ms toggles; max 120 s, then finishes by itself; clips under 0.4 s are ignored. Esc or losing window focus cancels; typing another key during a hold cancels | voice.svelte.ts:175-290 |
| P-058 | Voice pill | Status bar | Recording: dot, seconds, level. Then "Transcribing…" | StatusBar.svelte:110-119 |
| P-059 | Where text goes | After transcription | Into the focused field, else the active terminal. Enter is never sent | voice.svelte.ts |
| P-060 | Voice messages | Toast | "Microphone blocked: allow Playdown in System Settings > Privacy & Security > Microphone"; "No microphone found"; "Microphone not available in this window"; "The microphone did not start: try again"; "No speech heard"; "No speech recognized"; "Voice input failed: …"; "Voice input is off: Settings > Terminal > Voice input" | voice.svelte.ts:106, 231, 278-294 |

## 1.9 Remote access

| ID | Feature | Where it lives / how reached | States and details | Source |
|---|---|---|---|---|
| P-061 | Remote access switch | Remote tab, "Remote access (phone · Telegram · companions)" | Off (default) / On. Port 7423 by default | Settings.svelte:1087-1099; remote.rs |
| P-062 | Companion not installed | Same tab | "Install playdown-remote" / "Installing…"; "Downloads its latest release from GitHub (no sudo)."; "Or run it yourself: <command>" with "Copy" / "Copied"; "Check again" / "Checking…". Toast "playdown-remote is installed."; error "Install failed: …"; note "Installed vX → path" | Settings.svelte:509, 1100-1126 |
| P-063 | Start error | Red text | "playdown-remote did not start (port in use?)" | Settings.svelte:1097; remote.rs |
| P-064 | Companion stopped | When it exits | "The phone companion stopped (disconnected or exited), so its QR no longer works." "Start again" / "Starting…" | Settings.svelte:1127-1135 |
| P-065 | Companion version and update | When running | "vX" / "version unknown"; "Check for update"; "Update to vX" / "Updating…"; "Updating restarts the companion. Paired devices come back by themselves; the one-time link changes." Toasts "playdown-remote is up to date (vX).", "playdown-remote updated to vX. Scan the new QR on your phone." | Settings.svelte:529, 553, 1137-1160 |
| P-066 | HTTPS via Tailscale | "Devices" section | Off (default) / On. First time only: confirm "Turn on HTTPS?", OK "Turn on", warns that the name goes into the public certificate log | Settings.svelte:443-450, 1181-1190 |
| P-067 | HTTPS states | Same row | "Setting up the address…"; ready: URL + "Copy"; error + hint; turned off but still present: "The HTTPS address is still set up in Tailscale: …"; "This playdown-remote is too old to remove the address. Update it first." | Settings.svelte:1192-1212 |
| P-068 | One-time link and QR | Collapsible "One-time link and QR code (without pairing)" | Open by default only when nothing is paired. "Scan from your phone", tabs Tailscale / Wi-Fi, text QR, URL + "Copy". "Works from anywhere — both devices on Tailscale." / "Phone must be on the same Wi-Fi." "New link on every start." | Settings.svelte:1221-1252 |
| P-069 | Companion arguments | Collapsible "Advanced" | "Companion arguments (optional, e.g. --telegram …)", placeholder "--view-only". A change restarts the companion | Settings.svelte:1256-1270 |
| P-070 | Connected companions | Advanced, "Connected" | "refresh"; empty "Nothing attached to the bridge right now."; row "name vX · N devices · up … · pid N"; "Disconnect" (no confirm, the companion exits). Polled every 2 s | Settings.svelte:1273-1300 |
| P-071 | Bridge socket line | Advanced | "Bridge socket: … — protocol in BRIDGE_PROTOCOL.md" | Settings.svelte:1302 |
| P-072 | Telegram | **No UI of its own**; `--telegram <token>` typed in Companion arguments | Per the README the bot messages when an agent is blocked or finished and offers Enter / Esc / 1 / 2 / 3. Its code is in playdown-remote, which was not read **(unsure)** | Settings.svelte:1262; README |

## 1.10 Pairing and paired devices

| ID | Feature | Where it lives / how reached | States and details | Source |
|---|---|---|---|---|
| P-073 | Pair a device button | Remote tab, "Devices" | "Pair a device…". Old companion: "This playdown-remote cannot pair devices yet: update it above." | Settings.svelte:1168-1174 |
| P-074 | Pairing dialog | The button above | Title "Pair a device". "Opening pairing…"; after 5 s without answer "playdown-remote did not answer. Turn Remote access off and on, then try again." Esc, backdrop, "×" and "Done" close it, **and closing ends pairing** | PairDevice.svelte:39, 95-104, 213-216 |
| P-075 | Way 1: "In a browser" | Dialog segment | QR, 6-digit code ("482 913" style), URL + "Copy". "Scan it with the phone's camera, or open the address there and type the code. Tailscale must be on, on the phone too." HTTPS starting: "The HTTPS address is starting. The code shows here when it is up."; an HTTPS-off text also exists | PairDevice.svelte:144, 170-187 |
| P-076 | Way 2: "In the Playdown app" | Dialog segment | QR, code, list of addresses, each with badge "Tailscale, encrypted" or "Wi-Fi, not encrypted"; text about "Scan QR code" in the app | PairDevice.svelte:145-168 |
| P-077 | Pairing timer | Dialog footer | "Open for m:ss · more than one device can be paired" / "Closing…" | PairDevice.svelte:196 |
| P-078 | Approve a device | Dialog changes to "Let this device in?" | “name” (platform), large confirmation number, "Approve only if the device in your hand shows this same number.", encryption badge, Wi-Fi warning. "Deny" / "Approve" | PairDevice.svelte:104-139 |
| P-079 | Access on approval | Same view | "Do everything" (default) / "Look only" | PairDevice.svelte:128-129 |
| P-080 | Request outcomes | Dialog | "Paired <name>" lines; "… was turned away."; "Nobody answered … in time, so it was turned away."; "… stopped waiting."; "12 devices are paired already. Remove one, then pair again." | PairDevice.svelte:71-77, 190 |
| P-081 | Pairing closed | Dialog | "Pairing was closed." / "The codes expired." / "A wrong code was tried five times, so pairing was closed." / "playdown-remote stopped…"; "Open again", "Done" | PairDevice.svelte:60-65, 200-210 |
| P-082 | Paired list | Remote tab, "Paired" | Empty "No device is paired yet." Row: name; App or Browser · platform · HTTPS / Tailscale / Wi-Fi, not encrypted · "online now" / "just now" / "N min ago" / "N h ago" / "N d ago" / "never connected" | PairedDevices.svelte:22-37, 70-80 |
| P-083 | Change access | Row segment | "Everything" / "Look only"; applies at once. Only if the companion supports it | PairedDevices.svelte:59, 82-83 |
| P-084 | Rename device | Row "Rename" | Prompt "Rename device", placeholder "e.g. Work tablet", max 48 characters | PairedDevices.svelte:38-49 |
| P-085 | Remove device | Row "Remove" | Confirm "Remove device": “Remove “X”? It is cut off now and has to be paired again to come back.” | PairedDevices.svelte:51-57 |
| P-086 | Device list not saved | Warning above the list | "The device list could not be saved (…). A device you removed stays out while …" | PairedDevices.svelte:64-69 |

## 1.11 What a remote device causes on the desktop

| ID | Feature | Where it lives / how reached | States and details | Source |
|---|---|---|---|---|
| P-087 | Terminal in use elsewhere | Over the terminal | "In use on another device", button "Take back here" (details belong to the terminal inventory) | TerminalView.svelte:507-515 |
| P-088 | Changes made from a device | Terminal list and windows | A device can open, close, rename and interrupt tabs, open a folder as a new window, and start an agent login in a new terminal | terminal.svelte.ts:608-628; bridge.rs:1211-1371 |
| P-089 | Uploads from a device | No desktop UI | Max 8 MB each, stored in ~/.playdown/uploads; older than 3 days are removed on the next upload | bridge.rs:564-595 |
| P-090 | Plan limits on a device | No desktop UI | Devices can read the same quota data | limits.rs |

## 1.12 Keep awake (macOS)

| ID | Feature | Where it lives / how reached | States and details | Source |
|---|---|---|---|---|
| P-091 | Keep awake control | Cup icon in the status bar, macOS only | Labels: icon only, "Awake", "Awake · agents", "Agents", "Awake 1h 20m". Tooltip says closing the lid still puts the Mac to sleep. Not in Settings | StatusBar.svelte:160-176 |
| P-092 | Keep awake menu | Click on the cup | "While agents are working", "For 1 hour", "For 2 hours", "For 4 hours", "Until I turn it off", "Off"; tick on the current one. Default Off; not saved between runs; shared by all windows | StatusBar.svelte:160-176; keepAwake.svelte.ts |
| P-093 | While agents are working | Menu | Holds 5 more minutes after the last agent stops | keep_awake.rs |
| P-094 | Keep the screen on too | Menu toggle | Separate switch, combined with the modes above | StatusBar.svelte:160-176 |
| P-095 | Quick toggle | Palette or own shortcut "Keep awake on / off (macOS)" | Switches between Off and "Until I turn it off" | keepAwake.svelte.ts:62 |
| P-096 | Keep awake errors | Toast | "Keep awake failed: …", "macOS refused the keep-awake request" | keepAwake.svelte.ts:49; keep_awake.rs |

## 1.13 Notifications (native)

One switch controls all four (1.5). Body = tab name. Permission is asked on first use; a refusal is silent. No click action and no sound option in the code.

| ID | Feature | Where it lives / how reached | States and details | Source |
|---|---|---|---|---|
| P-097 | "Agent needs input" | macOS notification | Agent becomes blocked or rings the bell, when the window is unfocused or the tab is not visible | terminal.svelte.ts:277, 459 |
| P-098 | "Agent finished" | macOS notification | Working → done, same condition; one path (559) only when the window is unfocused | terminal.svelte.ts:278, 559 |
| P-099 | "Command failed (exit N)" | macOS notification | Command ran at least 10 s; exit 130 (Ctrl+C) is skipped | terminal.svelte.ts:511 |
| P-100 | "Command finished" | macOS notification | Command ran at least 10 s | terminal.svelte.ts:513 |

## 1.14 Status bar items in this area

| ID | Feature | Where it lives / how reached | States and details | Source |
|---|---|---|---|---|
| P-101 | CPU / RAM chip | Status bar, when enabled | "CPU x% · RAM a/b GB", plus "Busy" or "Critical"; tooltip; click opens Meters | StatusBar.svelte:121-131 |
| P-102 | Agent counts chip | Status bar | Working / blocked / done counts; click jumps to a blocked one first, then a done one | StatusBar.svelte:132 |
| P-103 | Theme button | Status bar | Cycles Dark → Dimmed → Light. Tooltip "Theme: x (auto)" / "Cycle theme". Leaves Auto without saying so | StatusBar.svelte:177; settings.svelte.ts:570 |
| P-104 | Zoom value | Status bar | Current percentage | StatusBar.svelte:120 |

## 1.15 Meters panel

| ID | Feature | Where it lives / how reached | States and details | Source |
|---|---|---|---|---|
| P-105 | Meters view | Sidebar icon "Meters: CPU, memory, agent tokens and plan limits"; palette "Show / hide Meters in the sidebar"; status chip | Reads only while visible: system 2 s, agents 5 s, processes 3 s, quota 3 min | Sidebar.svelte; meters.svelte.ts |
| P-106 | CPU gauge | "Computer" | 270° ring, percent, "N cores". Normal / Busy (≥70 %) / Critical (≥90 %), smoothed over 10 s; "n/a" when unknown | MetersPanel.svelte:293-304, 347-356; meters/format.ts |
| P-107 | Memory gauge | "Computer" | "a/b GB". State from macOS memory pressure, elsewhere ≥85 / ≥95 %. Note "Memory state is macOS's own pressure reading: a full RAM is normal on a Mac." | MetersPanel.svelte:347-373 |
| P-108 | CPU sparkline | "CPU, last 2 min" | Hover shows "x% · Ns ago" or "now". The only history in the app | MetersPanel.svelte:358-371 |
| P-109 | Top processes | Fold "Top processes" | Folded by default, remembered. Sort CPU (default) / RAM, remembered. 10 rows: name, app, CPU (one core = 100 %, may be more), memory; tooltip has the pid. "Reading…", "macOS only for now." | MetersPanel.svelte:376-435; procs.rs |
| P-110 | End a process | "✕" on a row | "✕" → "Kill?" (falls back after 3 s) → SIGTERM, toast "Asked X to quit." Playdown itself has no button. Note "Only your own processes. ✕ asks once more before it ends one." | MetersPanel.svelte:60, 404-435 |
| P-111 | Force quit a process | Same button, if still alive after 2.5 s | "Force" → "Force?" → SIGKILL, toast "Force quit X." | MetersPanel.svelte:425-428 |
| P-112 | Process errors | Toast | "the process has already ended, or is not yours", "that process cannot be ended from here" | procs.rs:269-285 |
| P-113 | Accounts header | "Accounts" | "Refresh" / "Reading…"; "Manage" opens Settings at Terminal & agents | MetersPanel.svelte:439-444 |
| P-114 | Accounts empty / loading | "Accounts" | "Checking your agents…"; "No account connected. Connect your agents in Settings to see their plan limits here." + "Connect in Settings" | MetersPanel.svelte:447-452 |
| P-115 | Account card | Per account | Name, folder tag for an extra account, email · plan, badge with note: Live / Waiting / Reading / Stale / Setup / Keychain / Busy / Log in / Unavailable | MetersPanel.svelte:197-233, 459-468 |
| P-116 | Limit bars | Account card | "5-hour", "Weekly" and others: "x% left" or "x% used", bar with a marker for time left; "resets in …" / "reset time n/a"; spend "$a of $b"; outlook "may run out" / "on track" | MetersPanel.svelte:171, 314-340 |
| P-117 | Card actions | When the badge asks for it | "Log in to X" (toast "Log in to X in the new terminal, then press Refresh in Meters."), "Open Settings" | MetersPanel.svelte:240, 470 |
| P-118 | Card footer | Account card | "updated Ns ago"; credits "$x left" / "unlimited"; "from the status line, … ago" | MetersPanel.svelte:475-482 |
| P-119 | Terminals on the account | Card part "Terminals" | Per terminal: name, model, context bar and "context a / b", cost $ marked "Estimate" | MetersPanel.svelte:485-500 |
| P-120 | Sessions list | "Sessions", "Claude Code, last 6 h" | "Reading…"; "No other Claude Code session for the open folder or local terminals."; grouped by folder: model, last activity, Context, New in / out, Cache read, Cost estimate. Dimmed after 10 min idle. Max 4 files per folder, 16 folders | MetersPanel.svelte:506-530; agent_usage.rs:21-23 |
| P-121 | Limit reached in a session | Session row | "Weekly limit reached" (or another window) · "resets in …" | MetersPanel.svelte:531 |

## 1.16 Agent setup (beta): shell

| ID | Feature | Where it lives / how reached | States and details | Source |
|---|---|---|---|---|
| P-122 | Agent setup tab | Sidebar icon; palette "Agent setup: skills, rules and subagents (beta)" | Opens as an editor tab, "Agent setup" with a "beta" mark. "Not available on Windows yet." | Sidebar.svelte:113; AgentSetupPane.svelte |
| P-123 | Scope | Header segment | "Global" (default, tooltip "Your own files, used in every project") / "Project: name" (disabled without a folder) | AgentSetupPane.svelte:52-64 |
| P-124 | Refresh | Header | "Refresh" / "Reading…" | AgentSetupPane.svelte:66 |
| P-125 | Read error | Band | "Couldn't read the agent files: …" | AgentSetupPane.svelte:76 |
| P-126 | Kinds | Segments with counts | Skills / Rules / Subagents. Subagents are read-only | AgentSetupPane.svelte:14-20, 85 |
| P-127 | Empty lists | Per kind | "No skills in the folders these agents read."; 'No rules found. A rule is a "## " section in an agent's instruction file.'; "No subagents in the folders these agents read." | AgentSetupPane.svelte:14-20 |
| P-128 | Show all agents | Checkbox, only when some agents are absent | Off by default; tooltip "Agents whose config folder and command were not found here" | AgentSetupPane.svelte:95-98 |
| P-129 | Notes and one-click fix | List above the table | Traps and limits as text; one note has the button "Add the line @AGENTS.md…" | AgentSetupPane.svelte:116-130; mod.rs:230-239 |
| P-130 | Also read by the agents | List | Other files the agents read; "Open", "Reveal in Finder" | AgentSetupPane.svelte:135-146 |
| P-131 | Legend | Bottom | "● reads it  ○ does not  ≠ reads a copy with different content  ? not known" | AgentSetupPane.svelte |

## 1.17 Agent setup: matrix and rows

| ID | Feature | Where it lives / how reached | States and details | Source |
|---|---|---|---|---|
| P-132 | Matrix | Table: item × agent | Columns Claude Code, Codex, OpenCode, Copilot CLI, Antigravity. Header tooltip "Config folder: …"; lock icon when rules are locked (e.g. Codex AGENTS.override.md) | Matrix.svelte:263; mod.rs:49-75 |
| P-133 | Cell click | ● or ○ | Adds or removes the item for that agent through the change flow (1.18). ≠ opens the row instead; read-only cells are not buttons | Matrix.svelte:149-162 |
| P-134 | Row details | Click on the name | Places with path (and line for rules); tags "link to…", "link to a folder that is gone", "different content" / "different text"; "Open", "Reveal in Finder"; body preview; source "Installed with the skills CLI from…" / "Installed here from…" | Matrix.svelte:134, 187-205 |
| P-135 | Compare copies | Row details, differing copy | "Compare with the main copy" / "Compare with the main text" opens a diff | Matrix.svelte:198 |
| P-136 | Keep one copy | Row details, differing copies | "Keep this one" / "Keep this text" | Matrix.svelte:199 |
| P-137 | Edit a rule | Rule row | "Edit…", tooltip "Change the text for every agent that has this rule" | Matrix.svelte:210 |
| P-138 | Give a rule to all | Rule row | "Give to all agents shown…" | Matrix.svelte:217 |
| P-139 | Delete | Rule or skill row | "Delete…"; skills go to the Trash | Matrix.svelte:223, 239 |
| P-140 | Update a skill | Skill installed from a repository | "Update from its repository…" fetches again and shows what changed | Matrix.svelte:233 |
| P-141 | Adopt a managed skill | Skill of a plugin or claude.ai | "Copy to the shared folder…", tooltip "The other agents read the shared folder" | Matrix.svelte:244 |
| P-142 | Managed group | Skills list | "Managed by Claude Code (N)", folded; tags: plugin name, "claude.ai", "shown only" | Matrix.svelte:282 |

## 1.18 Agent setup: change flow

| ID | Feature | Where it lives / how reached | States and details | Source |
|---|---|---|---|---|
| P-143 | Plan and confirm | Every change | Simple changes run at once. Others: dialog "Agent setup" with question, steps, "Read by afterwards", "No longer read by", "No agent reads it afterwards.", warnings. OK is "Continue", "Move to Trash", "Delete" or "Remove" | store.svelte.ts:169-219; rule_ops.rs:60-84 |
| P-144 | Blocked change | Same flow | Message dialog with the reason | store.svelte.ts:214; skill_ops.rs:211-428; rule_ops.rs:212-659 |
| P-145 | Unsaved file guard | Same flow | "Save or close X first: it has changes that are not saved." | store.svelte.ts:169-219 |
| P-146 | Files changed meanwhile | Same flow | "The files changed in the meantime, so nothing was done. The table is up to date again." | store.svelte.ts:169-219 |
| P-147 | Result | Toast | "Done. Some agents only notice in a new session." / "Saved. Agents read rule files when a session starts."; failure "… failed: … N of M steps were already done." | store.svelte.ts:145, 215 |
| P-148 | Backups | No UI | Last 50 in ~/.playdown/backups/agentcfg; no restore screen | ops.rs:8 |
| P-149 | Size limits | Notes and warnings | Codex 32 KiB, Antigravity 24,000 bytes of instructions | rules.rs:529-549 |

## 1.19 Agent setup: rule editor

| ID | Feature | Where it lives / how reached | States and details | Source |
|---|---|---|---|---|
| P-150 | Add a rule | "Add a rule…" in Rules | Title "Add a rule". Title field (placeholder "For example: Commit messages", max 120), text (placeholder "What the agent should do, in plain words or Markdown.", max 64 KB), "For" checkboxes per agent (locked ones have a reason tooltip). "Cancel", "Add rule…" / "Saving…"; Cmd+Enter saves; error inline | AgentSetupPane.svelte:106; RuleEditor.svelte:48-113 |
| P-151 | Edit a rule | "Edit…" on a row | `Edit the rule "X"`, "Save…". The title cannot be changed | RuleEditor.svelte:53-73 |
| P-152 | Discard guard | Esc, "Close", "Cancel" with changes | Confirm "Discard what you typed?", OK "Discard" | RuleEditor.svelte:32-48 |

## 1.20 Agent setup: install skills from a repository

| ID | Feature | Where it lives / how reached | States and details | Source |
|---|---|---|---|---|
| P-153 | Fetch a repository | "Install from a repository…" in Skills | Input "owner/repo, or the address of a git repository"; also #branch and /tree/ links. "Fetch" / "Cancel"; "git is fetching a copy…" | AgentSetupPane.svelte:101; RepoInstall.svelte:94-109 |
| P-154 | Trust warning | Band | "Skills are instructions and scripts … Playdown does not scan them." | RepoInstall.svelte |
| P-155 | Choose skills | List | Checkbox each, ticked when there is only one. Tags "cannot be installed" (name, more than 2,000 files, more than 20 MB), "installed, same content", "installed, N files differ" | RepoInstall.svelte:128; repo.rs |
| P-156 | Read before install | Expand a skill | SKILL.md as plain text (cut at 20,000 characters); files with size and tags "script", "a link, not copied", "changed", "new"; "Open", "View changes"; "And N more files."; "Not in this version any more: …" | RepoInstall.svelte:135-175; repo.rs:744-779 |
| P-157 | Replace installed copies | Checkbox, required when a copy exists | "Replace the installed copy" / "copies"; "The old folder goes to the Trash." | RepoInstall.svelte:185 |
| P-158 | Install | Bottom button | "Install" / "Install N skills" / "Installing…"; "Close" is disabled meanwhile. Toast "Installed a, b." | RepoInstall.svelte:84, 200 |
| P-159 | Fetch errors | Inline | "git was not found on this computer."; "No skill was found there: no folder with a SKILL.md."; larger than 1 GB; longer than 2 min; "Another fetch or install is still running."; password in the address | repo.rs |

## 1.21 Settings: Shortcuts

| ID | Feature | Where it lives / how reached | States and details | Source |
|---|---|---|---|---|
| P-160 | Rebind | Shortcuts tab | 41 actions, one flat list. Button shows the keys, "not set" or "Press keys…". "Click a shortcut, then press the new combo. Esc cancels." No conflict check, no way to clear one | Settings.svelte:589, 1324-1345 |
| P-161 | Reset all | Link "reset all" | At once, no confirm. A per-action reset exists in the store but not in the UI | Settings.svelte:1328 |
| P-162 | Defaults: files and search | List | Open folder ⌘O; Quick open ⌘P; Search in files ⌘⇧F; Command palette ⌘⇧P; Save ⌘S; Go to line ⌘G; Open settings ⌘, | keymap.svelte.ts:52-138 |
| P-163 | Defaults: view and tabs | List | Edit / preview ⌘E; Sidebar ⌘B; Outline ⌘⇧O; Close tab ⌘W; Close others ⌘⌥W; Close all ⌘⇧W; Split right ⌘\; Next / previous tab ⌃Tab / ⌃⇧Tab; Next / previous group ⌘⌥→ / ⌘⌥← | keymap.svelte.ts:52-138 |
| P-164 | Defaults: zoom, JSON, annotate | List | Zoom ⌘= / ⌘- / ⌘0; Format JSON ⌥⇧F; Minify ⌘⇧M; Annotate ⌘⇧A | keymap.svelte.ts:52-138 |
| P-165 | Defaults: terminal | List | Toggle ⌃`; New ⌘T; Next / previous ⌘⌥↓ / ⌘⌥↑; Close ⌘X (only with the terminal focused); Focus terminal / editor ⌘J; Switch pane ⌘⌥J; Unsplit ⌘⇧\ | keymap.svelte.ts:52-138 |
| P-166 | Actions without a default | List, shown "not set" | Browse skills, Pull requests, Agent setup, Meters, Voice input, Keep awake, New Claude session, Resume Claude session, Show Claude as chat / terminal | keymap.svelte.ts:83-91 |

## 1.22 Remembered without a setting, and quitting

| ID | Feature | Where it lives / how reached | States and details | Source |
|---|---|---|---|---|
| P-167 | Remembered layout | Saved as you use the app | Sidebar shown, width 250, open views and folds; terminal dock bottom (default) or right, height 240, width 480, split direction; annotation panel 280; last 8 folders; process list fold and sort; HTTPS warning seen | settings.svelte.ts:64-141 |
| P-168 | Close a window | Window close button | No question. Its terminals and chats end; adopted server sessions keep running | lib.rs:852-872 |
| P-169 | Quit | Cmd+Q | No question found (no close or quit guard in `src`, no exit guard in `lib.rs`). Companion, chats, voice, quota, update and server sessions are stopped | lib.rs:998-1022 |

---

# Section 2: new or removed in the two specs

References: **D** = `SPEC-playdown-desktop.md`, **E** = `SPEC-playdown-engine.md`. K chapters are the shared contract. "Stage" is the desktop stage (D R4) where the spec gives one. The specs define behaviour, few exact labels; quoted labels are in the spec, some in Indonesian.

## 2.1 Engine: start, status, modes

| ID | Feature | Where it would live | States and details | Reference |
|---|---|---|---|---|
| N-001 | Engine starts by itself | App start | On failure: the reason and a retry button. Stage 1 | D 4.1, 4.2; D-27; K7 |
| N-002 | Engine status | Settings (stage 1) | Running or stopped, version, memory, number of sessions, "Stop" | D 3.3 D-28; K6.2 |
| N-003 | Engine mode | Settings, "Run Playdown as Engine" | Off by default. On: engine, sessions and remote keep running after the desktop quits | E 8.1; D-28 |
| N-004 | "Start at login" | Settings, with Engine mode | Off by default | E 8.1; E-46 |
| N-005 | Turning Engine mode off | Settings or menu bar | Asks first when something is working and the desktop is closed | E 8.2 |
| N-006 | Menu bar icon | macOS menu bar, Engine mode only | Separate program `playdown-menubar`, short menu with "Stop engine"; gone when the engine stops | E 8.1, 12.2 |
| N-007 | Engine is busy when stopping | "Stop" | `force` is needed when sessions are working, so the UI needs a confirm (implied by the contract) | K6.2 `engine_stop` |

## 2.2 Quit and close

| ID | Feature | Where it would live | States and details | Reference |
|---|---|---|---|---|
| N-008 | Quit confirmation | Cmd+Q or last window, default mode, something working | Stop / Cancel / "Tetap jalan di belakang" (keep running, turns Engine mode on). The engine returns the busy session IDs, so they can be listed | D 4.3; K6.2 `engine_quit` |
| N-009 | Unsaved files at quit | Before the question above | Asked first | D 4.3; D-14 |
| N-010 | Close one window | Window close button | Sessions **keep running**. Today they end | D 4.3; E 8.2 |
| N-011 | Quit in Engine mode | Cmd+Q | Desktop closes, engine stays, no question about running work | D 4.3 |

## 2.3 Connection and failure states

| ID | Feature | Where it would live | States and details | Reference |
|---|---|---|---|---|
| N-012 | Disconnected state | Whole window | Last content stays visible and is marked not connected; reconnects by itself | D 4.2 |
| N-013 | Engine crashed | Whole window | Restarted; offers to resume chats; names the terminals that were lost | D 4.2; E 8.2, 10.8 |
| N-014 | "Engine perlu di-restart" | Dialog or band | Engine too different in version: number of sessions that will stop, and the button. Never forced | D 4.2; K6 |
| N-015 | Older engine | Any feature | Features the engine does not announce are hidden, not disabled | D 4.2; K6 |
| N-016 | Folder access refused | When opening a workspace | Names the folder, button to System Settings. All workspaces are checked again when Engine mode is turned on | D 4.2; E 8.4 |
| N-017 | Disk full | Notice | CPU/RAM recording stops, sessions go on | E 10.8 |
| N-018 | "riwayat tidak tersedia" | Session mark | Claude Code deleted the conversation file | E 10.8 |
| N-019 | Engine data damaged or too new | Message | Damaged: started again empty, devices must be paired again. Newer format: refused with a clear message | E 10.8 |
| N-020 | Browser and phone access unavailable | Pairing and Remote | No Tailscale: a reason instead of a QR. The port closes when Tailscale goes off and opens when it returns | E 4.3 |

## 2.4 Session Detail and graphs

| ID | Feature | Where it would live | States and details | Reference |
|---|---|---|---|---|
| N-021 | Session Detail screen | One screen per session, stage 3 | Name, folder, branch, kind, opened at; status and since when; model, mode, context, tokens, cost. Parts without data are hidden | E 10.6; D-29 |
| N-022 | Current use, split | Session Detail | CPU and RAM separately for `claude` and its tools | E 10.6 |
| N-023 | Top 5 processes of the session | Session Detail | Read only while the screen is open | E 10.6 |
| N-024 | CPU / RAM graphs | Session Detail | 1 hour (5 s points), 24 hours (1 min), 7 days (10 min); average and peak | E 3.6, 10.5; K6.1 |
| N-025 | Gaps in graphs | Graphs | Mac asleep, engine off or session closed: a gap, not zero and not a joining line | E 3.6, 10.5 |
| N-026 | Whole-computer graphs | Meters or status (place not specified) | Series: system, engine, desktop, all agents | E 3.6; K6.1 `usage_history` |
| N-027 | SSH session message | Session Detail | "CPU dan RAM belum tersedia untuk sesi di server" | E 10.6 |
| N-028 | "Hapus riwayat CPU/RAM" | Settings | Clears recorded history | E 10.9 |

## 2.5 Sessions and chat

| ID | Feature | Where it would live | States and details | Reference |
|---|---|---|---|---|
| N-029 | Sessions survive an engine restart | Session list | List, tab names and open folders return; chats can be resumed, terminal content cannot | E-47 |
| N-030 | Workspaces separate from windows | Window and session list | Today one window = one folder | E-20 |
| N-031 | Idle Claude stopped | Chat | Stopped when idle, resumed on the next message; not during a turn, a waiting permission or a background task. The spec asks for no visible state | E-17 |
| N-032 | "Show more" on cut content | Chat rows | Cut content always says so; full text on request | D-04; D 6; K4.5, K6.1 |
| N-033 | Older turns loaded on demand | Chat scroll | Only turns near the screen are kept | D-02; E 10.7 |
| N-034 | Dangerous modes always marked | Mode and permission menus | Options come from the engine, not a fixed list | D 6 |

## 2.6 Settings, updates, first start

| ID | Feature | Where it would live | States and details | Reference |
|---|---|---|---|---|
| N-035 | Two owners of settings | Settings | Engine: remote, HTTPS, Telegram, agent command, shell integration, account folders, meter providers, keep awake, Engine mode, folders. Desktop: theme, zoom, title bar color, shortcuts, layout, voice, JSON order. Engine settings can change while the screen is open | D 7; E 10.10; K6.2 `settings` |
| N-036 | Telegram as a real setting | Settings, Remote | Today only a companion argument | E 10.10; E-55 |
| N-037 | Keep awake is remembered | Keep awake | Listed among the saved engine settings; today it is not saved | E 10.10; E-40 |
| N-038 | First start copies the old app | First start | Theme, layout, shortcuts, annotations; engine settings; paired devices. Old files stay. Session list starts empty | D 7; E 10.11 |
| N-039 | Engine update waits | Updates | Until no sessions are open, or the user agrees; terminals stop, chats resume | E 8.5 |
| N-040 | Claude Code check | Settings or first start | Installed, version, login state; a version that was not tested still works, with a small note | E-54; E 6.5 |
| N-041 | Everything by keyboard | Whole app | Tauri shortcuts kept unless replaced on purpose | D 8 N-22 |
| N-042 | Engine commands | Terminal | `start`, `stop`, `status`, `logs`, `pair`, `devices`, `update`, `--version`. Permission answers and `stop` coming from inside a Playdown session are refused | E 4.4, 9 |

## 2.7 Later: other computers (Server Group, stage 5)

| ID | Feature | Where it would live | States and details | Reference |
|---|---|---|---|---|
| N-043 | Computers page | Settings ▸ Computers | Roles Standalone (default), Master, Member | E 12.3, 12.8 |
| N-044 | Add computer via SSH | Settings ▸ Computers | Pick a server; Playdown installs the engine and joins it | E 12.8 |
| N-045 | Invite and join | "Join a group"; `group invite` / `group join` | One-time invite, 10 min; the Master shows the name for approval. Warns first that paired devices lose access when a computer becomes a Member | E 12.3, 12.8, 12.9 |
| N-046 | Computer states | Computer list | Offline with last seen; "perlu update" | E 12.7, 12.10 |
| N-047 | Rights per computer | Settings ▸ Computers | Member may see other computers: off by default. A Member can set itself "Look only". Remove or leave | E 12.5, 12.9 |
| N-048 | Sessions grouped by computer | Session list | Desktop on the Master sees all; on a Member only its own | E 12.5 |

## 2.8 Removed or changed on purpose

| ID | Feature | Where it is today | What happens | Reference |
|---|---|---|---|---|
| N-049 | Wi-Fi / LAN access removed | P rows: one-time link, pairing dialog, paired list | No Wi-Fi tab, address, badge or warning; no setting to allow it. Devices that know only a Wi-Fi address must pair again | E 4.3, 10.11, 12.9 |
| N-050 | Browser without Tailscale removed | One-time link | Tailscale is always required | E 4.3, R8.2 |
| N-051 | playdown-remote as a separate program removed | Install, start again, version, update, arguments, "or run it yourself" | Part of the engine; no child process | E-31, R3 |
| N-052 | Third-party companions removed | Advanced: "Connected", "Bridge socket" | `bridge.sock` goes away | E R3 |
| N-053 | SSH servers panel removed later | Servers panel | At Engine 8, replaced by other computers | E-35, 12.13 |
| N-054 | No chat cache on disk in the desktop | Not visible | Engine is on the same computer | D 7 |
| N-055 | Notifications only while the desktop is open | macOS notifications | With the desktop closed, only phone or Telegram | D-23; E R7 |
| N-056 | Linux and Windows stay on Tauri for now | Whole app | Until desktop stages 6 and 7 | D R4, R7 |
| N-057 | Open: which Tauri features are dropped | Whole app | To be decided after Desktop 0. Stage 4 allows "removed on purpose and written down" | D R7 #2, R4 |

---

# UX problems seen in the current UI

**Finding things**
1. "Terminal & agents" holds notifications, terminal, meters, 19 providers, extra accounts, status line and voice in one long scroll, in a 560 px modal (Settings.svelte:741-1083).
2. No search in Settings or in the 41 shortcuts, the last tab is forgotten, and Esc does not close the window.
3. Telegram, a headline of the Remote switch, exists only as an argument inside "Advanced"; the token sits in a plain text field (Settings.svelte:1262).
4. Keep awake is only in the status bar; Settings never mentions it, and the choice is lost at restart.
5. Voice error points to "Settings > Terminal", but the tab is called "Terminal & agents" (voice.svelte.ts:106).

**Too much to read**

6. Setup sections explain themselves in long muted paragraphs (Keychain, privacy, HTTPS, quota-axi) where a state and one action would do.
7. Two mechanisms show Claude limits (quota-axi and the status line), each with its own Connect, Log in and Check again.
8. Two ways to connect a phone (pairing and one-time link) sit side by side with four kinds of address.

**Unsafe or surprising**

9. No confirm: uninstall quota-axi (also deletes Keychain grants), remove account, disconnect companion, "reset all" shortcuts.
10. Closing a window or quitting ends running agents without a question.
11. The restart confirm says every window closes but counts terminals in this window only (appUpdate.svelte.ts:54-59).
12. The status bar theme button leaves Auto without saying so.
13. Shortcuts: no conflict warning, no clear, no reset for one action.
14. Closing the pairing dialog ends pairing, and requests can only be answered while it is open.
15. After a companion update the toast says to scan a new QR, while the text says paired devices return by themselves (Settings.svelte:553, 1159).
16. More than 8 account folders are dropped without a message (quota.rs:480).

**Dead ends**

17. Log in closes Settings, and the user must come back and press "Check again".
18. No way to remove the voice model (574 MB), whisper.cpp or playdown-remote.
19. Agent setup keeps 50 backups but has no restore; a rule cannot be renamed.
20. App update has no progress, cancel or release notes, and there is never a hint that a new version exists.
21. One switch covers four notification types; a refused permission is not shown; clicking a notification is not handled in the code.
22. `playdown --help` promises files, but only folders open (lib.rs:53).

**Look and access**

23. Matrix states are small signs (● ○ ≠ ?) with the legend at the bottom and explanations in tooltips.
24. The kill button is a "✕", which elsewhere means close.
25. Emoji in the theme buttons, raw names ("skyblue") as swatch tooltips, lower-case links ("reset all", "refresh"), and a QR drawn as text.
