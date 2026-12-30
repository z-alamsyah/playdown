# C2 decisions: requests, agents, message box, skills browser

Artboards: Chat-Requests, Chat-Agents, Chat-Composer, Chat-Skills. Nothing is proposed for removal.

## Needs a yes or no

- **Stop per background item.** The running list and the agent and workflow cards have a "Stop" button for each agent, workflow and command. The engine contract does not list an operation that stops one background item. If the engine cannot do it, the button is hidden and only the turn's Stop remains.
- **Request closed lines.** A request that goes away without your answer now leaves one quiet line in the chat (withdrawn, answered on a phone, Claude Code ended). The line "Answered on Pixel phone" needs the engine to say which device answered.
- **Unsupported requests.** Still declined, but with a visible line instead of silence.
- **Draft kept after the tab closes.** The draft is stored with the session, not with the tab.
- **Several requests.** The card shows "Request 1 of 3" with Previous and Next. You can answer them in any order. Previous and Next have no shortcut yet.

## Keys

- No existing shortcut changed.
- Permission answers: keys are always 1, 2, 3 in button order. The remembered rule now has a key (2). Deny is 3, or 2 when no rule is offered (as before).
- Questions: digit keys pick an option in the focused question; Enter submits; Tab moves to the next question. The 0.5 s guard on digits stays.
- Running list: Esc or a click outside closes it (it did not before).
- Skills browser: Enter opens the file, Cmd+Enter inserts. Both also exist as row buttons. The palette action still has no default key.

## Wording changes

- Permission: "Allow once", "Always allow …", "Deny and say why…" replace "Yes", "Yes, and don't ask again for …", "No, tell Claude what to do instead". The rule text after "Always allow" still comes from Claude Code.
- Message box placeholder: "Message Claude…"; the key hints sit in a separate quiet line.
- Warm-up reads "Getting ready" and is never shown as Working.
- Context: "Context 45.2k of 200k · 23%". From 80% it is red and offers "Compact", which only inserts /compact; you send it.

## Behaviour changes

- Enter while Claude works queues one message (the unmerged feature, taken as is). More text waits in the box.
- "@" lists files of the chat's own folder, not the window's open folder.
- "/" and "@" show a "no match" row instead of closing.
- Pictures over 5 MB are sent by path with a warning.
- Effort is a five-part labelled control instead of a slider.
- The skills browser is a tab page with an "Insert into" session picker; agents cannot be inserted ("Claude picks agents").
- The turn footer shows the cost of the turn and of the session side by side.

## Gaps in the shared files (not fixed here)

- pd.css: `.th .v` (tool verb) collides with the syntax class `.v`, so tool verbs such as "Agent", "Workflow", "Read" render in the variable colour on every artboard, X-ChatPane included.
- pd.css: `.sheet` has a fixed 460 px width; narrower spec boxes need an inline width.
- pd.css: `.btn.dis` and `.mi.dis` fail the contrast lint unless marked `data-nolint`.
