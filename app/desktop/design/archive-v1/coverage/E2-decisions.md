# E2 decisions: editor, preview, notes, data files, voice

## Would drop (not dropped, needs a yes)
- E-083 JSON preview: the code can never be reached. Proposal: drop it. JSON keeps Format, Minify and Sort keys in the context bar.

## Shortcuts: changed or newly assigned
- ⌘E switches Edit and Preview for the current file only. It no longer changes other tabs (E-069, E-070).
- Side by side has no shortcut yet. Open choice: ⌘⌥E.
- ⌘G Go to line now also works in Preview: it scrolls to the block of that line (E-058).
- ⌥ drag selects a column and ⌘D adds the next match. Both need multiple selections turned on (E-051).
- ⌘⌥[ and ⌘⌥] fold and unfold. These are the library defaults, now listed (E-054).
- Format JSON is written ⌥⇧F and Minify ⌘⇧M. Same keys as before, now also buttons (E-060, E-061).
- In an HTML preview ⌘S and ⌘W reach the app. They were swallowed by the page (E-092). ⌘F shows "Find is not available in HTML preview."
- Voice: Esc and a Cancel button also stop transcribing (E-141). "Start voice input" is in the Edit menu and command list (E-136).

## Behaviour changes to confirm
- View (Edit, Preview, Side by side) is kept per file, not per group (E-070).
- A tick in a task list is written to the file, so it makes the file Unsaved (E-074).
- Relative images and links in Markdown resolve from the document's folder. mailto opens the mail app (E-075, E-076).
- Every Mermaid fence style is recognised (E-080). A diagram error shows the line and the source (E-079).
- Find in preview also matches across bold text and coloured code. Still no options and no replace (E-082).
- HTML preview: toolbar with Reload, Open in browser and widths. It reloads on a changed CSS or JS file too. A refused file shows as "2 files blocked". The ninth preview pauses the oldest with a Reload button (E-085 to E-090).
- Click in the git gutter opens an inline peek with Revert change and Open diff, on marked lines only (E-065). Marks refresh after a commit in a worktree too (E-066).
- Binary, too large and slow files get their own states with a way on (E-038 to E-040). "Download a copy" for a too-large server file is new and needs the engine to allow it.
- Save shows "Saving…" then "Saved 14:06" (E-041). Conflicts, disk changes and quit prompts are on State-Files and State-Quit.
- Status bar: words in full, cursor position, no "0w · 0c · 0L" for images and diffs (E-049).
- An SVG has Picture and Source views (E-035). The image viewer gets zoom, backgrounds, size, Copy and Reveal in Finder (E-096). Images reload when changed on disk (E-098).
- .jsonc and .json5 stay plain text. Open choice: give them JSON colours without Format.
- Invalid JSON is found by our own parser, so the line is always known (E-062).

## Notes (was "Annotations")
- Panel is named "Notes". Default width 320 px, minimum 240 (was 280 and 200) (E-111, E-112).
- Notes are tied to their quote, not a line number. A lost quote shows "Text changed" with Re-attach. Notes follow a renamed file (E-129).
- A note can be edited. Delete and "Clear this file's notes" act at once with Undo, no confirm dialog (E-120 to E-122).
- A click outside the note popover keeps the draft (E-116).
- "Send to…" asks which session and can show the prompt first. Notes stay after sending, marked Sent, with "Clear sent notes". They were deleted at once (E-126). Open choice: clear sent notes by themselves after a day.
- A failed save of the notes file shows a toast (E-128).

## Voice
- A pill at the caret shows the state. The status bar item stays and is clickable (E-139).
- "0:15 left" appears near the 2 minute limit (E-140).
- The text editor counts as a text field, so dictation lands in the document (E-142).
- Error toasts stay until closed and carry a button: Open System Settings, Open Settings, Voice, Try again (E-144, E-145).
- Cancel shows a short "Voice input cancelled" notice. Open choice: keep it silent as before (E-138).
- A mic button in the message box is new. Open choice: hide it when voice is off, or keep it as the way to find the setting.
