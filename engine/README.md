# playdown-engine

The part of Playdown 2.0 that keeps running without a window. It owns the
sessions (terminals, chats, folders, meters); Playdown Desktop, phones and
browsers only show them.

**What it does:** terminals, chats with Claude Code, files, meters, remote access
over Tailscale (a phone or a browser opens a session without Playdown Desktop),
and groups of computers. More of it is under "The engine itself". For building
Playdown Desktop there is a demo mode with made-up content, which has all of it.

One binary, no telemetry. macOS and Linux.

```bash
playdown-engine start             # in the background; returns when it is ready
playdown-engine status --json     # {"running","pid","version","sock","mode"}
playdown-engine logs --lines 50   # also while it is off
playdown-engine stop
playdown-engine start --hold      # as Playdown Desktop starts it, see below
playdown-engine mode on --login   # goes on without Desktop; starts by itself
playdown-engine remote on         # phones and browsers can come in, over Tailscale
playdown-engine remote https on   # and an https address for browsers
playdown-engine pair              # let one in: shows the codes, and asks you
playdown-engine devices           # who was let in; revoke, rename, access
playdown-engine group rename this "Mac mini"   # what others see of this computer
playdown-engine group             # the computers of the group, see below
```

Started with `start` it runs until it is stopped (Engine mode). Started with
`start --hold` it ends with the Desktop that holds it, or after a minute without
one: [`contract/CONTRACT.md`](../contract/CONTRACT.md), K7.

On a Mac `launchd` runs it, so that it does not count as a part of whatever
started it: folders it may open, and how long it lives, are its own matter
(`src/launch.rs`). "Start at login" is a file in `~/Library/LaunchAgents`; it can
also be switched off in System Settings, General, Login Items. The demo is a
plain process.

## On a Linux server

```bash
curl -fsSL https://raw.githubusercontent.com/z-alamsyah/playdown/main/engine/install.sh | sh
playdown-engine remote on && playdown-engine pair    # over SSH: shows the codes, and asks you
```

(For a build that is not released: `PLAYDOWN_ENGINE_FILE=<a .tar.gz> engine/install.sh`,
with the file that the workflow "Engine" built.)

It needs no root and no Desktop: the program goes to `~/.local/bin`, and
`mode on --login` makes it a service of `systemd --user` that starts with the
computer, with nobody logged in. For that systemd has to keep what you run while
you are logged out, which it is told to ("lingering"; `mode off` leaves that as it
is, `loginctl disable-linger` takes it back). After a crash systemd starts it again.

- Without lingering `start` runs a plain process: systemd would end it with your last
  login. Most systems let a plain process go on, but not after a restart.
- `stop` ends the terminals and what runs in them, also with `nohup`. What went
  its own way, as tmux and `setsid` do, goes on.
- A newer one: `playdown-engine update`, or with `--check` only whether there is
  one. Nothing looks for it by itself. The download has to have the checksum that
  GitHub has of it, and the program changes in one step. An engine that nobody uses
  makes way for the new one at once; one with sessions goes on until you `stop` and
  `start` it. The command of above does the same.
- Fedora and others with SELinux were not tried out yet.

## Several computers

One computer, the Master, can open what is on the others, its Members. Whoever is
paired with the Master sees all of them, and a Member takes in no phone or browser
of its own. It goes one way: a Member never opens its Master or another Member.

```bash
playdown-engine pair                        # on the Master: shows a code, and asks you
playdown-engine group join 100.64.0.7 K7Q29XMF   # on the other computer, with that code
playdown-engine group                       # who is there
playdown-engine group access view           # on a Member: its Master may only look
playdown-engine group leave                 # on a Member
playdown-engine group remove <id>           # on the Master
```

- Both show the same six digits before you say yes. Other digits: someone is in
  between.
- The Master is best a computer that is always on, and needs `remote on`. A Member
  calls it, so a Member needs Tailscale and no open port.
- Both know each other by a key of their own (`key` in the folder below), whatever
  their address is. An engine that is started with another folder is another
  computer.
- A client that opens a terminal of a Member has a connection of its own to it,
  through the Master. One that is slow is in nobody's way. Files go over another
  one, and so do messages with pictures: typing does not wait for them. The Master
  keeps nothing of a file, nor of a chat.

Its folder is `~/.playdown/engine` (`~/.playdown-demo` for the demo), or the one in
`PLAYDOWN_ENGINE_HOME`. At the first start there it takes over what the Playdown
before version 2 knew, such as its settings and the paired devices (`src/before.rs`),
and leaves the files of that one as they are.

An engine before version 2.0.0 was for trying out beside that Playdown, in
`~/.playdown-next` and at port 7424: the version in `Cargo.toml` alone decides
(`BESIDE` in `src/home.rs`). The voice models and quota-axi are in `~/.playdown` for
all of them.

| File | What |
|---|---|
| `engine.sock` | The socket for Playdown Desktop and the command line (`0600`) |
| `engine.lock` | Held while the engine runs: one engine per folder |
| `engine.log` | What went wrong, 1 MB at most. Never chat, terminal text, tokens or codes |
| `state.db` | Which folders and sessions are open, for after a restart (`0600`). No text of a chat or a terminal. `state.db-wal` and `-shm` belong to it |
| `settings.json` | The settings that someone changed (`0600`: it can have the Telegram token) |
| `key` | What this computer proves with who it is in a group (`0600`). Its ID comes from it |
| `launchd.plist`, `start.lock` | How `launchd` started it; one `start` at a time |
| `group.json` | The group it is in, with the keys of the others |
| `devices.json` | Paired devices, once there are any |
| `web-profile/` | The browser of the page's Web tab, once it was used |
| `state.db.bad-<time>`, `....json.unreadable` | A file that could not be read, put aside. Safe to delete |
| `demo/`, `demo.py`, `fake_desktop.py`, `demo.sock` | The demo's made-up home folder, its content, and the connection to it |
| `server/`, `server.sock` | The same for the demo's made-up server |
| `scenario/` | All of that for `--scenario` |

## Demo mode, for building Playdown Desktop

```bash
export PLAYDOWN_ENGINE_HOME=~/.playdown-demo
cargo run --manifest-path engine/Cargo.toml --features demo -- start --demo
```

Then connect to `ws://localhost/ws?engine=1` over the unix socket
`~/.playdown-demo/engine.sock`; `GET /info` answers there too. No token. The
messages are those of the phone app (proto 12), and with `engine=1` also what is
new for Desktop. [`contract/`](../contract/) says which, with examples that the
demo is checked against.

Desktop starts the engine itself, with `start --hold`. To have it start the demo,
give it a small script as `PLAYDOWN_ENGINE_BIN`:

```bash
#!/bin/sh
exec /path/to/playdown/engine/target/debug/playdown-engine "$@" --demo
```

`--demo` belongs to each command (`start --hold --demo`, `status --json --demo`);
`status` then says `demo` as the mode.

- Three projects, four terminals and three chats, one of them streaming. Files can
  be edited, sessions opened and closed. Restarting the demo resets the sessions;
  for fresh files, stop it and delete `~/.playdown-demo`.
- It never runs `claude`, never opens a port, and its file commands stop at the
  edge of `~/.playdown-demo/demo`.
- **Pairing** can be tried whole: switch on `remoteAccess`, open pairing, and after
  5 seconds a made-up phone asks to be let in. It opens no port: the addresses,
  `100.64.0.7` and `demo-mac.example.ts.net`, belong to nobody.
- **Another computer** can join as well, and be opened like a Member. Once there is
  a phone, the code of the next pairing window is used by a made-up `Linux server`,
  with a project, two terminals and two chats of its own. After a restart it is
  still a Member. Files it has are in `~/.playdown-demo/server/demo`.
- **Joining a group:** every address and code works, and after 3 seconds this
  computer is a Member of `Mac mini`. A code that begins with `DENY`, `LATE`,
  `FULL`, `CODE`, `KEYS` or `AWAY` ends as `denied`, `timeout`, `full`, `code`,
  `fingerprint` or `unreachable`; four more letters or digits make it a code.
- **What happens in the group** can be had by writing a word into
  `~/.playdown-demo/demo/group`, as in `echo offline > ~/.playdown-demo/demo/group`:

  | Word | What happens |
  |---|---|
  | `ask` | The server asks to join now. Pairing has to be open |
  | `offline`, `online` | The server goes, and comes back |
  | `update` | The server's Playdown is too old |
  | `view on`, `view off` | The server lets its Master only look, or do everything |
  | `master offline`, `master online` | On a Member: its Master goes, and comes back |
  | `removed` | On a Member: the Master takes this computer out |
- **"In use on another device":** `echo "owner t1 Pixel 8" > ~/.playdown-demo/demo/cmd`,
  and `owner t1` to let go.
- **More of what can happen**, written into the same file: `end t1 3` (the shell of
  `t1` ends with that exit code, as `exit 3` typed in it does), `fail c2 on` (Claude
  Code stopped with an error), `trouble disk_full`, `trouble no_access /some/folder`,
  `trouble data_reset /the/old/file`, and `trouble off disk_full`.
- **After a crash:** `start --demo --scenario lost` offers the sessions of before.
- **`Long texts and subagents`** is a chat with everything that comes cut: a long
  message, answer, command, output, diff and plan, a subagent with 140 rows, and a
  command that still runs.
- **The graph** goes back seven days, with gaps: every night, and a few minutes
  half an hour before the demo began.
- **HTML preview:** `~/.playdown-demo/demo/proj3/site/index.html`, a page with
  files of its own.
- **Quota, voice, updates, skills and rules** can be gone through whole, and also
  stopped half-way. Nothing is installed or fetched; what changes is only in the
  demo's own folder. `example/empty` is a repository without skills.
- **In trouble, or in a group:** `start --demo --scenario drop`. CONTRACT.md K7 has
  the names. A scenario has a home folder of its own, `~/.playdown-demo/scenario/demo`,
  which is made anew at every start; so are the `cmd` and `group` files in it.
- It needs `python3` (the one that comes with Xcode's command line tools will do).
- To act on it from outside, write a command into `~/.playdown-demo/demo/cmd`:
  `echo "pend c1 question" > ~/.playdown-demo/demo/cmd` has a chat ask something.
  The list is at the top of [`tests/fake_bridge.py`](tests/fake_bridge.py), with
  the `FAKE_...` variables that can be set before `start`.
- Not in a release: only a build with `--features demo` has it.

`hello.engine.caps` names the groups of commands that are there: in the demo all of
CONTRACT.md K6. Start at login is only kept as a setting in the demo.

## The engine itself

`start` without `--demo` is the engine itself:

- **Terminals**, with the person's own shell: folders, tabs, their order, names,
  titles and status. `PLAYDOWN_ENGINE_HOME=/tmp/pde playdown-engine start --hold` is
  one to try things in.
- **From inside a session** (an agent, or a command typed in a terminal of the
  engine) one may only look: `stop`, `pair`, `remote on` and the rest are refused.
  It is a hurdle, not a wall: a program that hides where it came from gets past it.
- **Chats with Claude Code**, with the `claude` that the person's own shell finds, and
  with their login. What Claude may not do without them, a client is asked.
  - Everything a phone, a tablet or a browser is sent is as Playdown 0.41.1 sends it.
    `contract/frozen/chat` holds that against recordings.
  - Of a chat the newest turns are in memory, up to 8 MB. Older ones are read from
    Claude Code's own files when someone scrolls back. The engine keeps no copy of
    a conversation.
  - Files of a message go to `uploads`, only for this person, and are removed after
    three days.
  - A name that a person gives a chat stays with its conversation, also when it is
    closed. The engine keeps it (`src/chat/names.rs`), not Claude Code's files.
  - A message can wait for the end of a turn (`"queue": true`). The engine sends it
    then, also with nobody there.
  - A chat becomes a terminal and back, with the same conversation in Claude Code.
  - Claude Code takes some hundred MB for each chat. One that had nothing to do for
    30 minutes is ended, and goes on with the next message. Not while a turn, a
    question or something in the background goes on, nor when it has what would be
    gone with it: a planned wake-up, a worktree, permissions for this session only.
  - Pictures in a chat get small copies on a Mac only. On Linux they open in full.
- **Chats with OpenCode**, by the same rules, in the same form for every client
  (CONTRACT.md K6.6, `agents`). It is spoken to through the Agent Client Protocol
  (`opencode acp`), and has the login, the settings and the models that it has in a
  terminal. What is different:
  - Only what is in memory can be scrolled back to. OpenCode keeps its conversations
    in a database of its own, which is not read: an older one is told by OpenCode when
    it is opened again. The list of them is asked for in the same way.
  - No forks, no workflows, no to-do list. Its question to choose from does not come
    through this protocol.
  - It takes much more memory than the engine: about 600 MB for one chat, 1.6 GB for
    six (2.6.4, January 2027). It is ended after half an hour without anything to do,
    and started again with the next message.
- **After a restart** the folders are open again, and the sessions of before are
  offered (`sessions_lost`), also when the engine was killed. A chat goes on with its
  conversation. One in which nothing was said yet is not offered.
- **Phones, tablets and browsers** that were paired. Everything is as with
  `playdown-remote` 0.12.1, but for one thing: only Tailscale gets in.
  - The port, 7423, is open on this computer's Tailscale addresses and on
    loopback, which Tailscale needs for the HTTPS address. Nobody on the Wi-Fi
    reaches it, and no setting changes that.
  - It opens and closes with Tailscale, and every connection ends with it. Why it
    is closed is in `remote` on the command line, and in the line `network`.
- **Files:** lists, reading and writing, searching for words or an expression
  (`regex: true`), changes as they happen, and what
  git says of them.
  - A text is opened up to 16 MB, a picture up to 25 MB. Large answers wait for each
    other, so that they stay within the memory the engine may take. One that has to
    wait for more than 20 seconds is refused, with `try again`. The same goes for
    large requests, and for what comes from a Member.
  - What is deleted goes to the trash of the computer: on a Mac as Finder does it
    (without "Put Back" in some versions of macOS), on Linux to the folder that file
    managers there use.
  - Who may only look is not led out of the open folders by a link either.
  - Linux watches a folder one by one, 20,000 at most, without `node_modules`,
    `target` and most of `.git`.
- Meters: what the agents used comes from the files they write themselves, plan
  limits from Claude's status line (`shell/pd-meter`, when the person connects it)
  or from quota-axi. That one is installed only when asked for, into
  `~/.playdown/tools`, needs Node.js 22.19 or later, and runs only for one answer at a time.
- What each session takes of the processor and of the memory is measured every five
  seconds as long as one is open, and kept in `state.db` for a week. All that a
  session began counts, also what came and went between two looks and what was left
  in the background.
- **Keep awake** (`keep_awake_set`, on a Mac): always, for some minutes, or as long as
  an agent works and five minutes more. The choice is kept, minutes are not. With the
  lid closed the Mac sleeps all the same.
- **Telegram:** a bot of your own (make one with @BotFather) writes to you when an
  agent needs you or is done. `telegram on` asks for its token and your chat.
  - Buttons answer: a key for a terminal, yes or no for a chat. `/status` lists the
    sessions, `/tail 1` shows what is in one, `/send 1 text` types into it.
  - Nothing comes in from outside: the engine asks Telegram. It needs no Tailscale
    and no `remote on`. Only the chat you named is listened to. In a group chat that
    is everyone in it.
  - What it sends passes through Telegram's servers. Tokens and passwords are masked
    first (`src/remote/redact.rs`), as far as they look like one.
  - One bot for each computer. In a group the Master's tells of the Members too.
- **The browser tab** of the page runs a Chrome that is installed here, without a
  window and with a profile of its own. It ends with the engine.
- **Voice:** `whisper-cli` of whisper.cpp turns a recording into text on this
  computer. Homebrew installs it, and a model of 574 MB is downloaded, only when the
  person asks for it. It runs for one recording at a time, as a program of its own
  with a memory of its own.
- **HTML preview:** a page gets files from its own folder, of the kinds that pages
  are made of, 10 MB each at most.
- **Agent setup:** one table of the skills, rules and subagents that Claude Code,
  Codex, OpenCode, Copilot CLI and Antigravity read, worked out from their files
  each time it is asked for. A change is planned first, and done only when the
  files are still as they were. Folders go to the Trash, and rule files are kept in
  `backups/agentcfg` before they change, the last 50 changes. Skills can come from
  a git repository, over https or ssh, with the person's own git.
- **Updates**, on a Mac: a newer Playdown is fetched from the releases on GitHub only
  when it is asked for, checked, and put in the place of the whole app in one step.
  The one of before stays in `.Playdown.app.update` beside it until the next start.
  From the Playdown before version 2 it is that one's own update button, which runs
  the `install.sh` of the repo: `engine/mac/update_check.sh` tries that out on GitHub
  for every build of the app, and before every release.
- Closing a terminal ends everything in it, also what was started with `nohup` or
  `&`: the programs are asked first (`SIGHUP`), and killed after three seconds.
  `stop` does this for all of them, and is done when they are gone. What began a
  session of its own, as tmux does, is not a part of the terminal any more.

## Develop

```bash
cargo test --features demo        # unit tests, and the real program in temporary folders
cargo test files::trash -- --ignored   # on a Mac: the trash, on a small disk image of its own
tests/demo_check.sh               # the demo through its socket, every group of tests/ws_check.py
tests/page.py target/debug/playdown-engine [folder]   # the browser page in a real Chrome, with a group of two engines.
                                  # Puts pictures of it in the folder. The page has to stay ES2019 without flex `gap`: Safari 12
# tests/systemd_check.sh: installed on Linux, and there after a restart. Only in CI
cargo build --release --features demo && tests/memory.py <the program>   # what it may take: CI refuses what is over a limit.
                                  # On a Mac also the icon in the menu bar, for which it needs Xcode's command line tools
tests/long_run.py <the program>   # a day of work: it may not take more and more. `--hours 1 --every 0` for a shorter one.
tests/speed.py <the program>   # how long a person waits for it.
tests/agents/try_it.py target/debug/playdown-engine <model>   # by hand only: a chat with the real OpenCode, which asks a real model
../contract/check.py engine target/debug/playdown-engine    # the demo against the contract
../contract/check.py real target/debug/playdown-engine      # and the engine itself
cargo clippy --all-targets --features demo -- -D warnings
```

| File | What |
|---|---|
| `src/main.rs` | The command line |
| `src/engine.rs` | The running engine: lock, socket, ready, stop |
| `src/local.rs` | The socket. The same connection code as for a phone |
| `mac/` | Signing and packing Playdown.app for a release (`.github/workflows/desktop.yml`), and what programs in a terminal may ask for |
| `src/before.rs` | What the Playdown before 2.0 knew, taken over once |
| `src/desk.rs` | What is open: folders, their sessions, the lists of them |
| `src/files.rs`, `src/files/` | Files: read and written, whole folders, searching, the trash, git, changes |
| `src/ws.rs` | The engine's end of a WebSocket: large files go through it without copies that stay |
| `src/alloc.rs` | Large blocks of memory, which go back to the system at once |
| `src/meters.rs`, `src/meters/` | This computer, what the agents used, their accounts and plan limits, quota-axi |
| `src/procs.rs` | The processes of this computer: what each one works and takes, who started whom |
| `src/history.rs`, `src/history/` | What each session takes: its processes, the points of the graphs, Session Detail |
| `src/env.rs` | What a terminal of the person has: the environment, and where their programs are |
| `src/setup.rs`, `src/setup/` | Skills, rules and subagents of the agents, and changing them |
| `src/voice.rs` | Speech to text: whisper.cpp, its models, a recording |
| `src/update.rs`, `src/version.rs` | A newer Playdown: fetched, checked, put in place, opened again. Which engine this is |
| `src/download.rs` | A file from the network that has to be the one that was published |
| `src/tool.rs` | Programs that are run for an answer, such as git, or for a longer job that can be stopped, such as an installation |
| `src/chat.rs`, `src/chat/` | The chats: what an agent says and is told, and what clients are shown of it |
| `src/chat/agent.rs`, `src/chat/agent/` | What is particular to one agent: Claude Code and its files, those that speak ACP |
| `src/desk/chats.rs` | Chats among the sessions: opening, forks, from a terminal and back |
| `src/long.rs` | JSON with a file in it, which is then not in memory twice |
| `src/term/` | The terminals: the system's end of one, what is kept of its output, who shows it, its status |
| `src/proc.rs` | The programs in a terminal, and ending them |
| `src/outbox.rs` | What waits to go to a client, counted in bytes; room for large answers |
| `src/api.rs` | What a client with `engine=1` gets: commands, events, who may use them |
| `src/group.rs` | The group: Master, Members, joining |
| `src/nodes.rs` | The Members, as one client of the Master sees them |
| `src/key.rs` | The key of this computer, and connections where both ends have one |
| `src/link.rs`, `src/link/` | Between computers: what is said, the Master's end, the Member's end |
| `src/life.rs` | How long the engine lives: held by Desktop, or Engine mode |
| `src/launch.rs`, `src/launch/` | How it is started: launchd on a Mac, systemd on Linux; start at login, or with the computer |
| `src/client.rs` | The command line as a client of the engine that runs |
| `src/settings.rs` | The settings it keeps for every client |
| `src/store.rs` | `state.db`: what is open, for after a restart, and the points of the graphs |
| `src/home.rs`, `src/lock.rs`, `src/log.rs` | The folder, one engine per folder, the log |
| `src/memory.rs` | How much memory the engine uses |
| `src/demo.rs`, `src/pretend.rs`, `src/pretend_group.rs`, `src/scenario.rs` | Demo mode (`--features demo`): its content, its remote access, its group, its troubles |
| `src/port.rs` | The port: open with Tailscale, for nobody else; the HTTPS address |
| `src/telegram.rs`, `src/telegram/` | The bot: what it says and does, Telegram itself, and the sessions as it has them |
| `src/devices_cli.rs`, `src/group_cli.rs` | `remote`, `pair`, `devices`, `telegram` and `group` on the command line |
| `src/remote/` | `playdown-remote`: everything for phones, tablets and browsers |

The tests never run a real agent: `tests/claude.py` and `tests/acp.py` stand in for
them, and do as they are told (`run <command>`, `wait`, `crash`). How the real ones
speak is in `contract/frozen/chat` and `tests/agents`.

They have a Tailscale of their own, too: in a build with `--features demo`,
`PLAYDOWN_ENGINE_TAILNET` names a folder with a made-up `tailscale` command and the
`addresses` it gave out, and `PLAYDOWN_ENGINE_PORT` another port. The real one is
never asked, let alone changed. In the same way `PLAYDOWN_ENGINE_TELEGRAM` is where
Telegram is, `PLAYDOWN_ENGINE_BROWSER` what runs for the Web tab,
`PLAYDOWN_ENGINE_UPDATES` where the releases are, and `PLAYDOWN_ENGINE_OPEN` what
opens the app after an update.

`start` runs `playdown-engine run` in a session of its own and waits for one line
from it: `ready`, `busy` (another engine has the folder), or why it cannot run.

### Fixes in `remote`

`src/remote/` is `playdown-remote` 0.12.1. As long as that program is in use, a
fix is made there first and brought over, from the root of this repo:

```bash
git -C ../playdown-remote format-patch -1 --stdout <commit> -- src \
  | sed 's/crate::/crate::remote::/g' | git apply -p2 --directory=engine/src/remote
```

For that the files keep their names, and `cargo fmt` leaves them alone. What is
different here: `main.rs` became `mod.rs` without the program in it, paths start
with `crate::remote::`, addresses are read with `if-addrs` (`local-ip-address`
leaks memory), the port is opened by `src/port.rs`, and a connection can be the
owner's (`Who::Owner`). What was added
for `engine=1` is marked "Engine only" (`web.rs`, `bridge.rs`, `control.rs`).

`tests/fake_bridge.py` and `tests/ws_check.py` come from there too. What was
added also works with `playdown-remote` itself. What only Playdown Desktop asks for
is in `tests/fake_desktop.py`, which `playdown-remote` does not have.
