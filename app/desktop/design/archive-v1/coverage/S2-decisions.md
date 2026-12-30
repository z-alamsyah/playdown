# S2 decisions (7 Settings: accounts, remote and devices, pairing, agent setup, voice)

## Would drop
- **One-time link without pairing** (P-068, Settings-Remote). It is a second way to connect next to pairing, and it changes each time the engine starts. Drawn because the spec keeps it; I would drop it and keep pairing only.
- Removed by the spec, so not drawn: the separate remote program (P-062, P-064, P-065, P-069, N-051), third-party companions and the bridge socket (P-070, P-071, N-052), every Wi-Fi way in (N-049, N-050).
- Old messages that only made sense with the separate program are gone: "too old to remove the address" (P-067), "cannot pair devices yet" (P-073), "only if the companion supports it" (P-083).

## Changed on purpose (say if any must stay as it was)
- **One Claude Code row** (P-046 to P-050). Login, status line and limits reader were three places. Now one row with one state and one action. "Check again" is one button for the whole page.
- **Log in keeps Settings open** (P-043, P-048). The terminal opens beside Settings and the row updates by itself. No "press Check again" step.
- **Every destructive action asks first** and is a word with "…": Disconnect, Remove account, Uninstall the limits reader, Remove device, Remove model, Remove speech engine (P-030, P-035, P-044 had no confirm).
- **Account errors sit under the field**, not in toasts (P-045). The 8 account limit is shown before it is hit ("2 of 8 accounts").
- **Pairing goes on when the sheet is hidden** (P-074). Before, any close ended pairing by surprise. Now a banner stays, and "Stop pairing" is the only thing that ends it.
- **Agent setup is a Settings section** (P-122), not a tab of its own.
- **The table uses words** (P-131 to P-133): "Reads it", "Does not", "Different copy", "Not known", "Locked". The key is above the table. The config folder is under each agent name, not in a tooltip.
- **Long text is behind a disclosure**: "What is read and sent", "About Keychain access", "Learn more".
- **Name**: "Limits reader (quota-axi)" and "Speech engine (whisper.cpp)". The plain name first, the program name in brackets.
- **Telegram** is a card with its own switch, token field and "Send test message" (N-036).
- **Uploads and plan limits on a device** (P-089, P-090) had no desktop UI. Now one line each under "What a paired device can do here".

## New things the engine or app must offer
- Restore a backup of agent files: "Backups…" list and "Restore…" on a failed change (P-147, P-148).
- Rename a rule (P-151).
- Remove the voice model and the speech engine (P-052, P-054); "Install failed" and "no disk space" states.
- Account row updates itself when the login in the terminal finishes (P-043).
- Telegram: store the token, send a test message, report "refused" and "no chat yet" (N-036).
- Microphone access state on the Voice page, with "Open System Settings".
- A "Try it" box on the Voice page that takes the text instead of a session.
- An extra voice key next to right Option ("Set key…"), with a clash warning.

## Shortcuts
- No default shortcut is added or changed here. F5 in the voice key sample is only an example of a user's choice.

## Notes for the owner of the shared files
- Settings-AgentSetup is about 23 KB before icons, above the 16 KB aim: the area has 38 rows and nine state boxes.
- `node tools/shot.mjs` can fail with "Google Chrome ETIMEDOUT" when several run at once. A second run works.
- "Hide the ones not set up" (P-037), "Reading…" (P-124), "Closing…" (P-077) and the link tags (P-134) are rules in the coverage notes, not drawn states.
