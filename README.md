# 📝 Playdown

[![Downloads](https://img.shields.io/github/downloads/z-alamsyah/playdown/total?label=downloads&color=ff3e00)](https://github.com/z-alamsyah/playdown/releases)
[![Latest release](https://img.shields.io/github/v/release/z-alamsyah/playdown?label=version)](https://github.com/z-alamsyah/playdown/releases/latest)
[![Stars](https://img.shields.io/github/stars/z-alamsyah/playdown)](https://github.com/z-alamsyah/playdown/stargazers)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE)

A lightweight **workbench for agentic workflows**: the markdown your agents read and write, and the terminals they run in — side by side. Works with **any coding agent**, because Playdown remotes the terminal, not the harness.

[![Playdown: a spec in preview with review notes, and a coding agent applying them in the built-in terminal](assets/screenshot.jpg)](https://playdown-app.pages.dev/#tour)

<p align="center"><a href="https://playdown-app.pages.dev/#tour">Watch the 30-second tour</a> (meters, multi-select, phone takeover, keep awake and more)</p>

## What is this?

Playdown puts the two halves of agent-driven work in one light window: the markdown that steers agents (PRDs, skills, specs, manifests) and the terminal sessions the agents actually run in. Review a spec, annotate it like a PR, send the feedback to the agent in the built-in terminal, watch the files reload as it edits. It's built for people who live in markdown and terminals all day — and it's harness-agnostic: Claude Code, Cursor CLI, aider, opencode, or any CLI agent works, because everything (including phone remote and Telegram alerts) operates at the terminal/PTY level.

| | Playdown | Typical code editor |
|---|---|---|
| App bundle | ~5 MB | 100+ MB |
| RAM (idle) | ~70–100 MB | 300–500+ MB |
| Startup | < 0.5s | 1–3s |

🌐 **[Landing page & download →](https://playdown-app.pages.dev/)**

## Install

### macOS / Linux — one line (recommended)

```bash
curl -fsSL https://raw.githubusercontent.com/z-alamsyah/playdown/main/install.sh | bash
```

- **macOS:** installs the `.dmg` to `/Applications`, clears the quarantine flag (unsigned), launches it, and adds the `playdown` command. Apple silicon with macOS 12 or later gets [version 2](#version-2-for-mac). Intel Macs get the newest 0.x release with an Intel build.
- **Linux:** installs the `.deb` (Debian/Ubuntu/**WSL**), `.rpm` (Fedora), or falls back to the AppImage in `~/.local/bin`. The `playdown` command works from your shell.

### macOS — manual (.dmg)

1. Download the latest `_aarch64.dmg` from [Releases](https://github.com/z-alamsyah/playdown/releases/latest). On an Intel Mac, take the newest `_x64.dmg` from [all releases](https://github.com/z-alamsyah/playdown/releases).
2. Open it, drag **Playdown** → **Applications**.
3. First launch only: right-click **Playdown** → **Open** (it's unsigned, so Gatekeeper asks once).

### Linux / WSL notes

- Needs `libwebkit2gtk-4.1` (the `.deb`/`.rpm` pull it in automatically).
- **WSL:** GUI apps need **WSLg** (Windows 11 / recent Windows 10). Run `wsl --update` if the window doesn't appear.

### Windows

Download the `.msi` or `.exe` of [v0.42.0](https://github.com/z-alamsyah/playdown/releases/tag/v0.42.0). The releases of version 2 have no files for Windows.
(The terminal and remote bridge are macOS/Linux for now.)

### From source

```bash
git clone https://github.com/z-alamsyah/playdown.git
cd playdown
pnpm install
pnpm tauri build      # bundle for your OS
# or: pnpm tauri dev   # run in dev mode
```

## Version 2 for Mac

On a Mac with Apple silicon and macOS 12 or later, Playdown 2 is a new app (37 MB). Linux, Windows and Intel Macs stay on 0.x, which is what most of this page describes.

- **Sessions outlive the window.** An engine inside the app owns terminals and chats. They go on when you quit Playdown, unless you switch that off in Settings.
- **Several computers in one window.** One computer is the Master, and opens terminals, chats, files and meters of the others. Files can be copied between them, up to 12 MB each towards the others. A Linux server joins with [`playdown-engine`](engine/README.md#on-a-linux-server).
- **Remote access is part of the engine**, without the separate companion, and works **only over Tailscale**. The same Wi-Fi is not enough any more.
- **Not in version 2:** SSH servers, worktrees, and the list of pull requests.
- **Updating from 0.x** takes over your settings, shortcuts, recent folders, notes and paired devices. macOS may ask again for the folders Playdown may open.
- **Going back:** the files of 0.x stay as they are. Stop the engine with `/Applications/Playdown.app/Contents/MacOS/playdown-engine mode off` and then the same with `stop`, quit Playdown, and install the `.dmg` of [v0.41.1](https://github.com/z-alamsyah/playdown/releases/tag/v0.41.1).

## Features

**The workbench:**

- 🖥️ **Built-in multi-session terminal** — real PTYs (new / switch / rename / kill), dockable bottom or right side-by-side with the editor, resizable, `` Ctrl+` `` to toggle. xterm.js lazy-loaded — zero cost until opened. "New agent terminal" in the command palette starts a session with your configured agent command.
- 💬 **Annotate → send to your agent** — flip on Annotate (`⌘⇧A`, forces preview), click any block in the rendered markdown, leave a comment; each note is quoted and anchored to its source line and persists per file. **Copy as prompt** exports every annotated file's notes as one prompt; **Send to terminal** pastes it into the *active* terminal session (bracketed paste — multi-line prompts don't self-execute) and clears the annotations. Notes anchor by line number, so heavy edits above them can drift older notes.
- 📊 **Agents at a glance** — every terminal tab shows live status derived from PTY signals: spinner = working, red = needs you, green = done. OS notification when a background agent blocks or finishes; status bar totals across sessions.
- 📱 **Remote access (phone + Telegram)** — the optional [playdown-remote](https://github.com/z-alamsyah/playdown-remote) companion streams your sessions to a phone browser and a Telegram bot. **Works with any coding agent: it remotes the terminal, not the harness.** While the phone drives a session, the laptop shows *In use on another device* with a *Take back here* button. See [Remote access](#remote-access-phone--telegram).
- **Remote servers (SSH)**: open terminals and folders on a Linux server, with your Tailscale machines listed for you. Agents run on the server instead of your laptop, and keep running when the connection drops; Playdown reconnects and redraws the screen. The explorer shows the server's folder: edit files there, and drop files from your computer onto it to upload them. See [Remote servers](#remote-servers-ssh).
- 🔄 **Auto-reload** — files edited outside (say, by an agent) refresh in place; unsaved work is never clobbered.
- 🧬 **Git-aware** — gutter marks added/changed/deleted lines vs HEAD; click for a side-by-side diff. Compare any two files.
- **Worktree per agent** - command palette ▸ *New worktree + agent…* creates a git worktree for a branch in `<repo>.worktrees/` next to your project and opens your agent terminal there, so agents never edit the same files. Switch to or remove worktrees from the palette; removal is never forced, so git refuses while a worktree has uncommitted changes. Local git folders only. Inside a worktree the git gutter takes its new baseline when you reopen the file, not right after a commit.
- **Skill browser** - find skills, agents and commands from `~/.claude`, `.agents`, the open project and installed Claude Code plugins (command palette ▸ *Browse skills, agents & commands*; it has no default key, set one in Settings). Enter opens the file in the editor; `⌘Enter` types `/name ` into the active terminal without running it. Read-only: it lists folders and reads the top of each file.
- **Agent setup (beta)** - one table of the skills, rules and subagents that Claude Code, Codex, OpenCode, Copilot CLI and Antigravity read, for all projects or the open one (sidebar icon, or command palette ▸ *Agent setup*). Click a cell to turn a skill on or off for an agent, install skills from a git repository after looking through their files, and add, edit, copy or remove a rule per agent. It works on the agents' own files, with no store of its own: a file it changes is backed up first in `~/.playdown/backups`, and a folder it removes goes to the Trash. Subagents are read-only. macOS and Linux.
- **Failed commands show on the tab** - in zsh, a command that ends with a non-zero exit code puts a red `x<code>` on its terminal tab, and a long command that fails or finishes while you are elsewhere sends a notification. Zsh only (bash and fish are left alone), applies to new terminals, and can be turned off in Settings. It reports the shell's own commands: while an agent is running, its status still comes from the output signals above.
- **Pull requests** - command palette ▸ *Pull requests (GitHub)* lists open PRs with CI and review status. Enter checks one out into its own worktree (`<repo>.worktrees/pr-<n>`), opens your agent terminal there and copies a ready-made review prompt to the clipboard; paste it into the agent. `⌘Enter` opens the PR on GitHub. Needs the [GitHub CLI](https://cli.github.com) installed and signed in (`gh auth login`); Playdown stores no token. Local git folders only.
- **HTML preview + annotate (macOS)** - `⌘E` on an `.html` file shows the page itself, next to your editor, and it reloads as you type or as an agent edits the file. Annotate works like it does for markdown: click an element or select text, leave a comment, and the note carries the element's tag, a CSS selector and the source line it came from. The page runs in a sandboxed frame: it can load its own CSS, scripts and images from its folder (and from the web), but cannot reach Playdown, your terminals or files outside that folder; `.env`-like files are never served. Links to the web open in your browser, links to other files open as tabs. Double-click still opens the file in your browser. Limits: macOS only for now; a page with its own strict Content-Security-Policy blocks the annotate helper (the preview still shows); elements created by the page's scripts point at their nearest parent's line.
- **Claude chat UI** - ＋ ▸ *New Claude session (chat UI)* runs Claude Code as a chat in the terminal panel, and *Resume Claude session…* reopens a past one. The chat-bubble button in the terminal header moves the session between chat UI and terminal in place, keeping the conversation: it shows on a chat and on any local terminal running Claude Code (also on the tab's right-click menu, and as a shortcut you can set). It works between turns; macOS and Linux. A chat can be either pane of a split (`⌘\`), next to a terminal or another chat. `↑` in the message box brings back what you sent before (`↓` goes forward again, to your draft), and the icon under a message or a reply copies it. A message sent with `Enter` while Claude is working waits and goes when the turn ends (one at a time; *Cancel*, stopping or a failed turn puts it back in the box). **+** or a drop from the file manager attaches files: pictures up to 5 MB go with the message, anything else is named by its full path for Claude to read. Next to the model the box shows the tokens in context and, after the first reply, how full the context window is. `Ctrl+C` works as in a terminal: it stops Claude, else clears the message box (`↑` brings the text back), and twice on an empty box it exits Claude Code and leaves a shell in the same tab. `/exit` does that at once. While agents or commands run in the background, a bar above the message box says what they do and for how long; the tab keeps its spinner until the agents are done.
- **Meters** - the gauge icon in the sidebar (or a click on the status bar chip) shows CPU and memory as gauges with a two-minute CPU history, and per Claude Code session the model, context size, tokens and Claude Code's own cost estimate, read from the transcripts it writes in `~/.claude/projects`. The status bar chip turns amber or red, with a word next to the color, when the CPU stays busy or macOS reports memory pressure. **Top processes** (macOS): unfold it under the gauges for your ten busiest processes by CPU or by memory (the footprint Activity Monitor shows), with the app each belongs to. ✕ ends one with a second click inside three seconds; one that ignores the request gets a *Force* button. Only your own processes are listed, never Playdown itself, and a kill is refused if the pid now belongs to a different process. The list is read straight from the kernel every three seconds while unfolded, and not at all while folded (the default). **Accounts**: plan limits for Claude Code, Codex, Cursor, GitHub Copilot, Z.AI, OpenCode Go and the rest of the 19 providers [quota-axi](https://github.com/kunchenguid/quota-axi) (MIT) knows. In Settings ▸ Terminal & agents, *Install* puts quota-axi 0.1.74 in `~/.playdown/tools` with npm (`--ignore-scripts`, about 5 MB; it needs Node.js 22.19+, and *Install Node.js* gets one with Homebrew when none is found), then the providers that have a login on this computer are listed with *Connect*. Meters shows one card per connected account: what is left in each window, with a marker for the time left and whether the pace runs out before the reset. quota-axi reads the agents' own local logins and asks each provider's own usage endpoint with them; Playdown gets only the result and keeps it in memory. It runs only for connected providers, every three minutes while Meters is shown (a reading under a minute old is reused), never logs in or renews a login, and reads the macOS Keychain (where Claude Code, Cursor, Copilot CLI and Muse keep tokens) only after *Allow Keychain access*. *Uninstall* removes it with its cache and grants. Logins kept only in environment variables are not seen from Playdown. **Several accounts** (Claude Code and Codex): each extra login lives in a folder of its own, the one `CLAUDE_CONFIG_DIR` or `CODEX_HOME` points at. *Add another account* takes a name (`work` makes `~/.claude-work`) or a folder path, creates the folder when new, and offers the folders in your home folder that already hold a login; *Log in* opens a terminal with that variable set, and each account gets its own card in Meters, named by its folder and email. Each Claude Code account has its own Keychain item, so each asks for Keychain access once. *Remove* forgets the folder in Playdown only: the folder and its login stay. **Claude Code status line**: *Connect* adds a small script in front of your status line in `~/.claude/settings.json` (only that entry changes, your own status line keeps running, a backup is kept, *Disconnect* puts it back), after checking that `claude` is logged in. It gives context and cost per terminal, and Claude Code's plan limits without quota-axi or the Keychain, for the default account (`~/.claude`). Claude Code calls its transcript format internal, so an update can blank some numbers until Playdown catches up.
- **Voice input (macOS, beta)** - hold right Option to talk and release to finish (or tap to start, tap again to stop; Esc cancels). The text goes where the cursor was, or into the active terminal, and is never sent with Enter. Speech is turned into text on your Mac by [whisper.cpp](https://github.com/ggml-org/whisper.cpp), set up from Settings ▸ Terminal & agents with two buttons: *Install* runs `brew install whisper.cpp` (Homebrew needed), *Download* fetches the recommended model into `~/.playdown/models` with a progress bar and checks it against its published SHA-256. Both can be stopped and end with the app; voice turns on once both are there. Nothing is downloaded until you click. No audio leaves the Mac and nothing keeps running between clips. On an M2 with the recommended `ggml-large-v3-turbo-q5_0` model (574 MB), an 8 s clip takes about 3 s with a fixed language and about 6 s with auto-detect, using about 740 MB of memory while it runs. Off by default.
- **Keep awake (macOS)** - the cup in the status bar keeps the Mac from sleeping while agents work (released 5 minutes after the last one goes quiet), for 1, 2 or 4 hours, or until you turn it off; optionally keeps the screen on too. One setting for all open windows, and agents in any of them count. It holds a standard macOS power assertion (see `pmset -g assertions`), which macOS drops by itself if Playdown quits or crashes. Closing the lid still sleeps the Mac.

**The editor:**

- **One sidebar, stacked views** - Files, Servers, Meters and Outline share the sidebar: show any mix from the icon rail, fold each one by its header, `⌘B` collapses the whole sidebar to the rail.
- 📂 **Folder tree** — open a folder (or drag one onto the window; every launch begins on the start page, with your recent folders on it); all files including dotfiles, nested indent guides, drag-and-drop to move (the destination folder lights up under the pointer), Finder/file-manager drops to import. Select several with `⌘`-click (Ctrl-click off macOS) or Shift-click to drag them together, copy their paths (`⌘C`) or move them to Trash (`⌘⌫`, one confirmation)
- 🗂️ **Tabs & split panes** — drag tabs to reorder, move between groups, or split to any edge (VSCode-style, nested, resizable); `⌘\` splits right
- ✏️ **Edit ⇄ Preview** — markdown (and HTML on macOS) opens rendered, `⌘E` flips to the source; edit left, live preview right, and `⌘F` finds inside the rendered view too
- 🔎 **Quick Open** (`⌘P`), **global search** across file contents (`⌘⇧F`), **find/replace** in the editor (`⌘F`), **go to line** (`⌘G`)
- ⚡ **Command palette** (`⌘⇧P`) — every action, keybinding, and recent folder
- 🧭 **Outline**, 🧩 **frontmatter-aware** (foldable in editor, metadata card in preview), ✨ **GFM**, 🧜 **Mermaid** (lazy-loaded)
- 🔡 **JSON tools** — format (`⇧⌥F`), minify (`⌘⇧M`), optional key sorting, parse errors pointed at the exact line
- 🎨 **Syntax colors for source files** — `.ts`, `.js`, `.go`, `.rs`, `.py`, `.html`, `.css` and ~30 more (highlighting only: no compiler, no diagnostics)
- 🖼️ **Image preview** — png/jpg/gif/webp/svg/bmp/ico/avif inline; `.html` files preview inside Playdown on macOS (see above) and open in your browser on double-click
- 🗃️ **File ops** — new file/folder, rename, delete to Trash, copy full/relative path
- ⌨️ **`playdown` CLI** — `playdown .` opens a folder from your shell; `--update` pulls the latest release. Settings ▸ General installs it (and shows where it is, with an Uninstall)
- **Updates** - Settings ▸ General ▸ *Check for update* asks GitHub for a newer release (only when you click). On macOS it installs it there, and a restart finishes it; on Linux it gives you `playdown --update`, on Windows the download page.
- 🪟 **Multi-window** (File ▸ New Window) with per-window titlebar colors, 🔍 **zoom** (the terminal text scales with it), ⚙️ **settings** (`⌘,`) with fully rebindable shortcuts, 🌗 **three GitHub palettes** (dark / dark dimmed / light) with an **adaptive mode** that follows the clock, session persisted across restarts

**The deal:**

- 🆓 **Free forever** — no sign-in, no telemetry, no subscription. Open source (MIT).

## Remote access (phone + Telegram)

Left the desk while an agent works? Three steps:

1. Playdown → **Settings → Remote → Remote access: On**
   (Playdown runs the companion for you and shows the QR right in Settings.)
2. If the companion isn't installed yet, click **Install playdown-remote** there: it runs the
   companion's own installer (below), which puts the latest release in `/usr/local/bin` or
   `~/.local/bin` without sudo. Or run it yourself:
   ```bash
   curl -fsSL https://raw.githubusercontent.com/z-alamsyah/playdown-remote/main/install.sh | sh
   ```
3. Scan the QR — same Wi-Fi, or anywhere via [Tailscale](https://tailscale.com) (direct WireGuard, no relay, no cloud, no account).

To update the companion later, click **Check for update** next to its version in the same place,
then **Update to vX.Y.Z**. Playdown only asks GitHub when you click. The update restarts the
companion, so scan the new QR on your phone.

Tired of scanning a new QR on every start? Pair the device once in **Settings → Remote → Pair a
device…**:

- **A browser** is paired on an HTTPS address that the companion sets up through Tailscale. Turn
  on **HTTPS via Tailscale** in the same tab. The address is the same at home and away, and the
  page can be put on the phone's home screen as an app.
- **An app** that speaks the companion's pairing protocol scans a QR there and is let in after you
  approve it on the computer, with the same six digits on both screens.

Each paired device can be renamed, set to look only, or removed, and stays paired when Playdown or
the computer restarts. Over plain Wi-Fi an app's key is not encrypted, so pair over Tailscale where
you can. Settings says when the installed playdown-remote is too old for this.

When a phone leaves a terminal, the *In use on another device* cover goes away by itself (with a
companion that tells Playdown so). Opening a full-screen program such as `vim` or `htop` on the
phone redraws it there, instead of showing only the part that was still in the history.

You get a mobile web terminal — sessions grouped by agent status (needs-you / working / done / idle) with a TUI-friendly key bar — and an optional **Telegram bot** (`--telegram <token>`) that pings you when an agent blocks or finishes, with inline Enter/Esc/1/2/3 keys to answer from the notification.

The design is harness-agnostic on purpose: the bridge forwards raw PTY bytes and terminal-level signals, so any CLI agent — or plain `vim` — works unmodified. The socket contract is documented in [`BRIDGE_PROTOCOL.md`](BRIDGE_PROTOCOL.md); build your own companion on it. Requires Playdown ≥ 0.13.0 (macOS/Linux).

## Remote servers (SSH)

Run your agents on a bigger machine and keep the laptop cool:

1. Command palette (`⌘⇧P`) → **Connect to server…**
2. Pick a machine from your Tailscale list, or type `user@host` (any name your `~/.ssh/config` knows works too), and the folder to start in.
3. Terminals you open in that window now run on the server. The status bar shows the server, and each tab carries its name. **New local terminal** in the palette still opens one on your computer.
4. The explorer shows that folder on the server under your local one, each with its own header (untick **Show this folder in the explorer** to leave it out). Open, edit and save files there; create, rename, move and delete files and folders; search them with `⌘⇧F`. Drag files or folders from Finder, or from your local folder, onto a server folder to upload them, with progress and a cancel button.

How it works:

- Playdown uses your system `ssh` (your keys, `~/.ssh/config`, your agent), logging in once per server. When Tailscale SSH asks for a browser check, the dialog shows the link.
- On first connect it copies a small helper, `playdown-server`, to `~/.playdown/bin` on the server: one static file of about 800 KB, no network listener. Playdown downloads the helper matching its own version from this repo's GitHub release once, and keeps it in `~/.playdown/server-bin`.
- The helper keeps your terminals running when the link drops (laptop sleep, Wi-Fi change). Playdown reconnects by itself and replays the screen. Protocol: [`SERVER_PROTOCOL.md`](SERVER_PROTOCOL.md).
- Closing a tab, its window, or Playdown closes the terminals you started there on the server too. Terminals already running on the server when you connect (left by a crash, or started from another computer) come back as tabs; quitting or closing the window leaves those running, only closing their tab ends them.
- Remote access on your phone sees server terminals like local ones.
- Files go over a second channel of the same login, so a big upload never slows your terminals. Files open in the editor reload when they change on the server (an agent editing them, say). If a file you edited changed on the server meanwhile, saving asks whether to replace it or load the server's version.
- Deleting on a server moves things to `~/.playdown/trash` there, not gone for good. Empty it yourself when you like.

Limits for now: Linux servers (x64 and arm64), macOS or Linux on your side, and key or Tailscale SSH logins (no password prompts). Files over 10 MB don't open in the editor (uploads have no limit). Very large folders show their first 20,000 entries. A server folder isn't reopened at the next launch; the last local one is.

To remove everything from a server: `~/.playdown/bin/playdown-server stop; rm -rf ~/.playdown`

## Keyboard shortcuts

All shortcuts are rebindable in Settings (`⌘,`). Defaults:

| Shortcut | Action |
|---|---|
| `⌘P` | Quick open (find file) |
| `⌘⇧F` | Search in files |
| `⌘⇧P` | Command palette |
| `⌘F` | Find / replace in editor |
| `⌘G` | Go to line |
| `⌘O` | Open folder |
| `⌘S` | Save |
| `⌘E` | Toggle edit / preview |
| `⌘⇧A` | Toggle annotate mode |
| `⌘\` | Split right; in the terminal, add a pane, as many as you like. Drag a terminal's tab or a pane's header to an edge to place it there, or a line between panes to resize |
| `⌘⇧\` | In the terminal: back to one pane |
| `⌘B` | Collapse / expand the sidebar |
| `⌘⇧O` | Show / hide Outline in the sidebar |
| `⇧⌥F` | Format document (JSON) |
| `⌘⇧M` | Minify JSON |
| `` Ctrl+` `` | Toggle terminal |
| `⌘T` | New terminal session |
| `⌘X` | Close terminal session |
| `⌘J` | Focus editor ⇄ terminal |
| `⌘⌥↓` / `⌘⌥↑` | Next / previous terminal session |
| `⌘W` | Close tab |
| `⌘⌥W` | Close other tabs |
| `⌘⇧W` | Close all tabs |
| `⌘1`–`⌘9` | Select tab |
| `Ctrl+Tab` / `Ctrl+⇧+Tab` | Cycle tabs |
| `⌘⌥←` / `⌘⌥→` | Focus previous / next split group |
| `⌘=` / `⌘-` / `⌘0` | Zoom in / out / reset |
| `⌘,` | Settings |

## Development

Prerequisites: [Node.js](https://nodejs.org) + [pnpm](https://pnpm.io) + [Rust](https://rustup.rs).

```bash
pnpm install
pnpm tauri dev      # run the app in dev mode
pnpm tauri build    # produce a distributable bundle (.app / .dmg / …)
```

## Tech

- **Shell:** Tauri v2 (Rust core, system WebView — no bundled Chromium)
- **UI:** Svelte 5 + Vite + TypeScript
- **Editor:** CodeMirror 6
- **Rendering:** markdown-it + highlight.js + mermaid

## License

MIT — see [LICENSE](LICENSE).

## Attribution & forks

Playdown is open source — fork, clone, and modify away. A few asks:

- **Keep the notice.** The MIT license requires derivative works to retain the copyright and license text (`Copyright (c) 2026 z-alamsyah`). See [NOTICE](NOTICE).
- **Rename your fork.** The license covers the *code*, not the brand. **"Playdown"** and its logo are trademarks of z-alamsyah — please ship modified versions under a different name and don't use the Playdown logo as your app's primary mark.
- **Credit the origin.** You're encouraged to state your project is **"based on Playdown"** (or *a fork of Playdown*), linking back to <https://github.com/z-alamsyah/playdown>.

> **No telemetry, ever.** The app phones nothing home. Usage is gauged only from public GitHub release **download counts** ([shields badge](https://github.com/z-alamsyah/playdown/releases) above). Downloads happen only for something you start: the server helper for its version from GitHub releases (the first time you connect to a server), whisper.cpp and its model (when you set up voice input), and quota-axi from npm (when you install it for plan limits). Once you connect a provider, quota-axi asks that provider's own usage endpoint with your existing login, the same service your agent already talks to. Nothing about you is sent to Playdown or anyone else.
