# Chat kit notes

Source: playdown-mobile 1.2.1 (`lib/ui/chat`, `lib/features/composer`, `lib/features/session/ui`, `lib/ui/chrome`). Kit: `project/tokens.css`, `project/chat.css`, `src/chat-kit.html`.

## a. Where a picture and the code differ (the code was followed every time)

- **Mode control.** The 2x tablet shot (older Android build) shows a text pill "Ask". The code draws a 36 px round icon button (shield / pencil / list / sparkle; red shield for Bypass).
- **Workflow row.** T3.png and the tablet shot show it closed with no chevron. The code opens the card by default and always draws a chevron.
- **Time under your message.** Goldens use the static mock `UserTime` (18 high, 8 below). The live `TimeRow` is 26 high, 4 below, with a 36 x 26 copy button before the time.
- **Voice row.** P4e shows "Listening…" (row 26 high). The live composer shows the language pill there instead (row 36 high) whenever a language can be chosen. Both are in the kit.
- **Mode hint for Auto.** P4c (mock): "Runs what it judges lower-risk, rarely asks". The computer sends: "Runs what it judges lower-risk, blocks the rest, rarely asks".
- **"Latest" button.** Pictures suggest a shadow. The code clips it away, so the kit has none.
- **Question card.** No free-text field and no radio or check marks: single and multiple choice look the same (a picked option turns blue). Only the permission card has the "Reason, if No" field.
- **Diff lines.** The red and green bands are only as wide as the widest line (the block scrolls sideways), not the full box.
- Box heights measured against the goldens agree: tool row 37.5, table row 32.5, one-line bubble 39.75, composer 88, sheet rows 53 / 58, card buttons 36, round buttons 36. `chat_markdown.png` matches to within 1 px at every border.

## b. What the tablet form changes (numbers in px)

| Part | Phone | Tablet (used here) |
|---|---|---|
| Message list | full width, padding 6 16 | padding 12 0; column centred, max 740 (800 when no side panel is open), side padding 20 |
| List in a split panel | n/a | padding 12 16, no centred column (`.c-list.split`) |
| Your bubble | max 80% of the row | the same, of the 700 px column |
| Composer | full width, margin 0 12 12 | centred in 740, same margin: the box is 716 wide |
| Slash command list | above the composer, same width | the same: 716 wide, at most 232 high |
| Error box | margin 0 12 6 | centred in 740, same margin (716 wide) |
| Status line | padding 2 16 4 | centred in 740, same padding |
| Pinned message | 16 from the sides | inside the 740 column, 20 from its sides, at most 85% wide |
| Sheets (Add, Mode, Model, Project file, Background) | full width, from the bottom | still from the bottom, centred, at most 640 wide (Material 3 default), at most 80% of the height, top corners 28, over a 55% black scrim |
| Menus | 230 wide at the finger | the same: 230 wide at the press point, kept 8 from every edge |
| Confirm dialog | screen width minus 48 | 460 wide, centred, corners 28 |
| Picture viewer | full screen | full screen, 98% black |

Nothing becomes a popover or a side panel on a tablet: sheets stay bottom sheets and menus stay press-point menus.

## c. Every string the user sees

- **Status line:** "Starting Claude…", "Working…", "Waiting for your answer", "Updating…"; idle: "<folder> · <N> tokens · $<cost>". Short messages replace it for a moment: "At most 6 attachments.", "Too much to send at once.", "<name> is over <size>.", "<name> is empty.", "Could not read <name>", "Camera access is off: allow it in the phone settings.", "Photo access is off: allow it in the phone settings.", "Use the microphone on your keyboard to dictate.", "Voice stopped (<why>).", "Could not copy.", "Not connected.", "Forking…", "Not connected to the computer: fork once it is back.", "Update Playdown on the computer to fork from here.", "Couldn't fork from this message: what came before it may not be loaded on the computer.", "Couldn't open the link: <url>", "Not found on this computer: <path>", "<N> files are named <path>: use Search in Files", "Outside the folder that is open: <path>".
- **List:** "Today", "Yesterday", "Mon, 22 Dec"; "Thinking…", "Thought for <N>s", "Thought"; "Conversation compacted"; "Show <N> earlier step(s)", "Loading…"; "Latest"; empty chat: "Say something to Claude to begin.", "This chat is not saved on this device yet.", "Waiting for connection", "Loading…".
- **Under your message:** the time; "Uploading <N>%"; "Waiting for connection"; "Sends when Claude is done · Cancel"; "Not sent · Retry". Under a reply: "<time> · <duration> · $<cost> total".
- **Composer:** "Message Claude…"; button names Add, "Mode: <name>", Voice, Send, Stop, Cancel, Remove, "Open picture"; "Listening…"; languages Indonesia, English.
- **Cards:** "Allow <tool>?", "Yes", "No", "Reason, if No (optional)"; "Claude has a question", "Submit answers", "Skip"; "Ready to code? Claude's plan:", "Yes, auto-accept edits", "Yes, ask before each edit", "No, keep planning"; "View only: answer on the computer."
- **Workflow:** "starting…", "Starting agents…", "Phase <N> of <M>", "· next: <name>", "Show <N> earlier agent(s)", "<N> older agent(s) not shown", "Show all <N> steps", "Hide steps", "No steps recorded.", "Loading…", "Could not load the steps.", "Could not load the steps. Close the list and open it again.", "The oldest <N> steps are left out."; summary: "Started in the background" / "Completed" / "Not finished in this session", "<N> running", "<N> done", "<N> failed", "<N> tool uses", "<N> tokens".
- **Sheets:** "Add to message": Photos, Camera, Project file, Device file. "Mode", "For this session. Claude asks less as you go down." "Turn on Bypass permissions?", "Claude will run every command, even dangerous ones, without asking. The composer gets a red line while it is on.", Cancel, "Turn on". "Model", "Earlier versions", "Effort · <level>", "Auto", "(wait until Claude is idle)", "Ultracode on" / "Ultracode off", "Tap to turn off" / "Tap to turn on". "Project file", "From <folder>. Inserts @path into your message.", "Search files", "Loading…", "No files match.", "This folder has no files.", "This session has no project folder.", "Could not list this folder (<why>).", "Getting all file names… You can already open the folders.", "Only this folder is searched for now.", "Could not get new file names (<why>).", "Only part of this folder is listed: search to find deeper files.", "Try again". "Running in the background", "<N> active", "Between agents…", "command".
- **Background pill:** "<N> workflow(s) running (<N> agents) · <N> agent(s) running · <N> command(s)", "<N> command(s) in background".
- **Menus:** "Fork session from here", "Copy message", "Retry", "Delete", "Open in Browser", "Open Link", "Copy Link", "Open in Playdown", "Copy Path".
- **Picture viewer:** "Loading the full picture…", "Tap the picture to zoom", "Could not load the full picture.", "Not connected to the computer.", "Try again".
- **Sent by the computer at run time (not fixed in the app):** the mode list with its hints (Manual, Accept edits, Plan, Auto, Bypass permissions); the model list with its hints and "Pinned version"; effort levels (Low, Medium, High, Extra high, Max); tool names and details (Bash, Bash output, Stop shell, Read, Write, Edit, Edit notebook, Search, Find files, Fetch, Web search, Update todos "<N> items", Agent "<type> · <task>", Skill, Plan, Question, Workflow); the word at the right of a tool row (running, done, failed, stopped, no result, finished); the second Yes button ("Yes, allow all edits this session", "Yes, and don't ask again for <rules>", "Yes, and allow access to <folders>", "Yes, and don't ask again"); slash commands and their descriptions; workflow, phase and agent names; question headers, questions and options; error box text.

## d. Gestures

- **Tap a tool row that has a body:** opens or closes it (chevron right / down). Rows with no body do nothing.
- **Tap a workflow header, the phase line, an agent, "Show all steps", "Show N earlier agents":** opens or closes that part.
- **Tap a picture thumbnail or a picture chip:** opens the viewer. In the viewer: tap the picture zooms to 2.5x and back, pinch up to 6x, drag to move, tap the black area or the ✕ closes.
- **Hold your own bubble:** menu at the finger (Fork session from here, Copy message; an unsent one: Retry, Copy message, Delete). Slash-command bubbles have no menu.
- **Hold Claude's reply:** menu (Copy message). On a link it adds Open in Browser and Copy Link; on a file path Open in Playdown, Open in Browser, Copy Path.
- **Tap a link or a file path in a reply:** opens the browser, or the file in the workspace.
- **Tap the copy button:** copies the message; the icon is a tick for 1.5 s.
- **Tap the pinned message:** scrolls to it. **Tap "Latest":** jumps to the bottom. **Scroll to the top:** loads older turns (spinner row).
- **Tap a background pill:** opens "Running in the background"; a row there scrolls to its card.
- **Composer:** + opens "Add to message"; the mode button opens Mode; the model pill opens Model; mic starts voice (✕ cancels and drops the words, ■ stops and keeps them, Send sends); ✕ on a chip removes it; Shift+Enter on a real keyboard sends, Enter is a new line; typing "/" at the start lists commands, tap one to insert it; tap outside closes the keyboard.
- **Sheets:** tap the scrim or drag down to close; tap a row to choose; tap or drag the effort slider; "Auto" clears the level.
- **Phone only:** a sideways swipe on the chat goes to the previous or next session. Not on a tablet.

## e. Not translated exactly, and why

- **Font.** The app uses Roboto and Roboto Mono; the kit uses the system fonts. Glyph widths differ, so text wraps at different points. Lines with no set height are 1 px taller here at 11.5, 13 and 14 px.
- **Line heights are fixed px values**, rounded the way Flutter rounds each line (13.5 x 1.4 = 19). Text at another size needs the value worked out again.
- **Spinners.** Material's spinner changes its arc length as it turns; the kit's is a three-quarter ring turning at a steady speed.
- **Status marks** are inline SVG in the kit page (12 frames, 120 ms each, as in the app). The CSS only colours and animates them.
- **Marks made of characters** (✓ ▸ ○ ● ✕ ■ →) come from whichever font has them, so their shape differs slightly.
- **Message field** is a `<textarea>` with `rows`; it does not grow by itself (the app grows from 1 to 6 lines).
- **Ink ripples** on press are left out. The line that moves while a list is fetched (`PdFetchLine`) and the offline bar are app chrome, not in this kit.
- **Sheet and viewer sizes.** The 80% height limit depends on the window; the kit gives sheets their content height and the viewer a 520 px minimum so the page can show them.
- **Sample pictures** are a drawn placeholder.
- **Contrast, carried over from the app unchanged:** code, diff and step boxes stay near-black in the light theme, where the diff header (blue) reaches only 2.7:1. `--faint` text is 2.5 to 3.0:1 in dim and light. The white icon on the Send button is 2.5:1 in dark and 2.9:1 in dim.
