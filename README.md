# 📝 Playdown

[![Downloads](https://img.shields.io/github/downloads/z-alamsyah/playdown/total?label=downloads&color=ff3e00)](https://github.com/z-alamsyah/playdown/releases)
[![Latest release](https://img.shields.io/github/v/release/z-alamsyah/playdown?label=version)](https://github.com/z-alamsyah/playdown/releases/latest)
[![Stars](https://img.shields.io/github/stars/z-alamsyah/playdown)](https://github.com/z-alamsyah/playdown/stargazers)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE)

A lightweight **workbench for agentic workflows**: the markdown your agents read and write, and the terminals they run in — side by side. Works with **any coding agent**, because Playdown remotes the terminal, not the harness.

![Playdown demo — annotate a PRD, send the review to a coding agent in the built-in terminal, watch it work](assets/demo.gif)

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

- **macOS:** installs the `.dmg` to `/Applications`, clears the quarantine flag (unsigned), launches it, and adds the `playdown` command.
- **Linux:** installs the `.deb` (Debian/Ubuntu/**WSL**), `.rpm` (Fedora), or falls back to the AppImage in `~/.local/bin`. The `playdown` command works from your shell.

### macOS — manual (.dmg)

1. Download the latest `.dmg` from [Releases](https://github.com/z-alamsyah/playdown/releases/latest).
2. Open it, drag **Playdown** → **Applications**.
3. First launch only: right-click **Playdown** → **Open** (it's unsigned, so Gatekeeper asks once).

### Linux / WSL notes

- Needs `libwebkit2gtk-4.1` (the `.deb`/`.rpm` pull it in automatically).
- **WSL:** GUI apps need **WSLg** (Windows 11 / recent Windows 10). Run `wsl --update` if the window doesn't appear.

### Windows

Download the `.msi` or `.exe` from [Releases](https://github.com/z-alamsyah/playdown/releases/latest).
(The terminal and remote bridge are macOS/Linux for now.)

### From source

```bash
git clone https://github.com/z-alamsyah/playdown.git
cd playdown
pnpm install
pnpm tauri build      # bundle for your OS
# or: pnpm tauri dev   # run in dev mode
```

## Features

**The workbench:**

- 🖥️ **Built-in multi-session terminal** — real PTYs (new / switch / rename / kill), dockable bottom or right side-by-side with the editor, resizable, `` Ctrl+` `` to toggle. xterm.js lazy-loaded — zero cost until opened. "New agent terminal" in the command palette starts a session with your configured agent command.
- 💬 **Annotate → send to your agent** — flip on Annotate (`⌘⇧A`, forces preview), click any block in the rendered markdown, leave a comment; each note is quoted and anchored to its source line and persists per file. **Copy as prompt** exports every annotated file's notes as one prompt; **Send to terminal** pastes it into the *active* terminal session (bracketed paste — multi-line prompts don't self-execute) and clears the annotations. Notes anchor by line number, so heavy edits above them can drift older notes.
- 📊 **Agents at a glance** — every terminal tab shows live status derived from PTY signals: spinner = working, red = needs you, green = done. OS notification when a background agent blocks or finishes; status bar totals across sessions.
- 📱 **Remote access (phone + Telegram)** — the optional [playdown-remote](https://github.com/z-alamsyah/playdown-remote) companion streams your sessions to a phone browser and a Telegram bot. **Works with any coding agent: it remotes the terminal, not the harness.** See [Remote access](#remote-access-phone--telegram).
- **Remote servers (SSH)**: open terminals and folders on a Linux server, with your Tailscale machines listed for you. Agents run on the server instead of your laptop, and keep running when the connection drops; Playdown reconnects and redraws the screen. The explorer shows the server's folder: edit files there, and drop files from your computer onto it to upload them. See [Remote servers](#remote-servers-ssh).
- 🔄 **Auto-reload** — files edited outside (say, by an agent) refresh in place; unsaved work is never clobbered.
- 🧬 **Git-aware** — gutter marks added/changed/deleted lines vs HEAD; click for a side-by-side diff. Compare any two files.
- **Worktree per agent** - command palette ▸ *New worktree + agent…* creates a git worktree for a branch in `<repo>.worktrees/` next to your project and opens your agent terminal there, so agents never edit the same files. Switch to or remove worktrees from the palette; removal is never forced, so git refuses while a worktree has uncommitted changes. Local git folders only. Inside a worktree the git gutter takes its new baseline when you reopen the file, not right after a commit.
- **Skill browser** - find skills, agents and commands from `~/.claude`, `.agents`, the open project and installed Claude Code plugins (command palette ▸ *Browse skills, agents & commands*; it has no default key, set one in Settings). Enter opens the file in the editor; `⌘Enter` types `/name ` into the active terminal without running it. Read-only: it lists folders and reads the top of each file.
- **Failed commands show on the tab** - in zsh, a command that ends with a non-zero exit code puts a red `x<code>` on its terminal tab, and a long command that fails or finishes while you are elsewhere sends a notification. Zsh only (bash and fish are left alone), applies to new terminals, and can be turned off in Settings. It reports the shell's own commands: while an agent is running, its status still comes from the output signals above.
- **Pull requests** - command palette ▸ *Pull requests (GitHub)* lists open PRs with CI and review status. Enter checks one out into its own worktree (`<repo>.worktrees/pr-<n>`), opens your agent terminal there and copies a ready-made review prompt to the clipboard; paste it into the agent. `⌘Enter` opens the PR on GitHub. Needs the [GitHub CLI](https://cli.github.com) installed and signed in (`gh auth login`); Playdown stores no token. Local git folders only.
- **HTML preview + annotate (macOS)** - `⌘E` on an `.html` file shows the page itself, next to your editor, and it reloads as you type or as an agent edits the file. Annotate works like it does for markdown: click an element or select text, leave a comment, and the note carries the element's tag, a CSS selector and the source line it came from. The page runs in a sandboxed frame: it can load its own CSS, scripts and images from its folder (and from the web), but cannot reach Playdown, your terminals or files outside that folder; `.env`-like files are never served. Links to the web open in your browser, links to other files open as tabs. Double-click still opens the file in your browser. Limits: macOS only for now; a page with its own strict Content-Security-Policy blocks the annotate helper (the preview still shows); elements created by the page's scripts point at their nearest parent's line.

**The editor:**

- 📂 **Folder tree** — open a folder (or drag one onto the window); all files including dotfiles, nested indent guides, drag-and-drop to move (the destination folder lights up under the pointer), Finder/file-manager drops to import
- 🗂️ **Tabs & split panes** — drag tabs to reorder, move between groups, or split to any edge (VSCode-style, nested, resizable); `⌘\` splits right
- ✏️ **Edit ⇄ Preview** — per-pane toggle for markdown (`⌘E`); edit left, live preview right, and `⌘F` finds inside the rendered view too
- 🔎 **Quick Open** (`⌘P`), **global search** across file contents (`⌘⇧F`), **find/replace** in the editor (`⌘F`), **go to line** (`⌘G`)
- ⚡ **Command palette** (`⌘⇧P`) — every action, keybinding, and recent folder
- 🧭 **Outline**, 🧩 **frontmatter-aware** (foldable in editor, metadata card in preview), ✨ **GFM**, 🧜 **Mermaid** (lazy-loaded)
- 🔡 **JSON tools** — format (`⇧⌥F`), minify (`⌘⇧M`), optional key sorting, parse errors pointed at the exact line
- 🎨 **Syntax colors for source files** — `.ts`, `.js`, `.go`, `.rs`, `.py`, `.html`, `.css` and ~30 more (highlighting only: no compiler, no diagnostics)
- 🖼️ **Image preview** — png/jpg/gif/webp/svg/bmp/ico/avif inline; `.html` files preview inside Playdown on macOS (see above) and open in your browser on double-click
- 🗃️ **File ops** — new file/folder, rename, delete to Trash, copy full/relative path
- ⌨️ **`playdown` CLI** — `playdown .` opens a folder from your shell; `--update` pulls the latest release
- 🪟 **Multi-window** (File ▸ New Window) with per-window titlebar colors, 🔍 **zoom**, ⚙️ **settings** (`⌘,`) with fully rebindable shortcuts, 🌗 **three GitHub palettes** (dark / dark dimmed / light) with an **adaptive mode** that follows the clock, session persisted across restarts

**The deal:**

- 🆓 **Free forever** — no sign-in, no telemetry, no subscription. Open source (MIT).

## Remote access (phone + Telegram)

Left the desk while an agent works? Three steps:

1. Playdown → **Settings → Terminal & agents → Remote access: On**
   (Playdown runs the companion for you and shows the QR right in Settings.)
2. If the companion isn't installed yet:
   ```bash
   curl -fsSL https://raw.githubusercontent.com/z-alamsyah/playdown-remote/main/install.sh | sh
   ```
3. Scan the QR — same Wi-Fi, or anywhere via [Tailscale](https://tailscale.com) (direct WireGuard, no relay, no cloud, no account).

You get a mobile web terminal — sessions grouped by agent status (needs-you / working / done / idle) with a TUI-friendly key bar — and an optional **Telegram bot** (`--telegram <token>`) that pings you when an agent blocks or finishes, with inline Enter/Esc/1/2/3 keys to answer from the notification.

The design is harness-agnostic on purpose: the bridge forwards raw PTY bytes and terminal-level signals, so any CLI agent — or plain `vim` — works unmodified. The socket contract is documented in [`BRIDGE_PROTOCOL.md`](BRIDGE_PROTOCOL.md); build your own companion on it. Requires Playdown ≥ 0.13.0 (macOS/Linux).

## Remote servers (SSH)

Run your agents on a bigger machine and keep the laptop cool:

1. Command palette (`⌘⇧P`) → **Connect to server…**
2. Pick a machine from your Tailscale list, or type `user@host` (any name your `~/.ssh/config` knows works too), and the folder to start in.
3. Terminals you open in that window now run on the server. The status bar shows the server, and each tab carries its name. **New local terminal** in the palette still opens one on your computer.
4. The explorer shows that folder on the server (untick **Show this folder in the explorer** to keep your local one). Open, edit and save files there; create, rename, move and delete files and folders; search them with `⌘⇧F`. Drag files or folders from Finder onto a server folder to upload them, with progress and a cancel button.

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
| `⌘\` | Split right |
| `⌘B` | Toggle sidebar |
| `⌘⇧O` | Toggle outline |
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

> **No telemetry, ever.** The app phones nothing home. Usage is gauged only from public GitHub release **download counts** ([shields badge](https://github.com/z-alamsyah/playdown/releases) above). The one download it makes itself: the first time you connect to a server, it fetches the server helper for its version from GitHub releases. Nothing about you is sent.
