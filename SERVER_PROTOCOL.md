# Playdown Server Helper - Protocol v1

`playdown-server` is the small helper Playdown runs on a remote machine for
remote workspaces. It keeps terminal sessions (and the agents in them)
running when the SSH link drops, and replays their recent output when
Playdown reconnects. Source: [`server/`](server/). Linux and macOS.
Playdown installs it as `~/.playdown/bin/playdown-server`.

```
Playdown ── ssh host playdown-server connect ──► connect ── unix socket ──► daemon ──► PTYs
            (stdin/stdout = JSON lines)          (plain pipe)                (owns sessions)
```

- `playdown-server connect` reaches the per-user daemon, starting it if
  needed, then copies bytes both ways until either side closes. Run it over
  SSH; its stdin/stdout carry the protocol.
- The daemon runs in its own session (`setsid`), so it outlives the SSH
  connection. One daemon per state folder, guarded by a lock file.
- State folder: `~/.playdown/server/<hostname>` (owner-only `0700`; per
  host so a home folder shared over NFS still works), or
  `PLAYDOWN_SERVER_DIR`. Holds `daemon.sock` (`0600`), `daemon.lock`,
  `daemon.log` (the daemon's own errors, local only, capped at 1 MiB) and
  `agent.sock`, a link to the SSH agent of the latest `connect`.
- The daemon exits after `PLAYDOWN_SERVER_IDLE_SECS` (default 300) with no
  session and no client. It never exits on its own while a session is open.
- Framing: **JSON Lines** - one JSON object per `\n`-terminated line, UTF-8.
  Terminal data is base64-encoded raw PTY bytes, both directions.
- Any request may carry `req` (any JSON value). Replies to that request
  (`hello`, `pong`, `sessions`, `opened`, `scrollback`, `error`) echo it.

## Client → server

| op | fields | effect |
|---|---|---|
| `hello` | `v` (int), `name`? | server replies `hello` |
| `ping` | - | server replies `pong` (link check, round-trip time) |
| `sessions` | - | server replies a `sessions` snapshot |
| `open` | `id`?, `cwd`?, `cols`?, `rows`?, `env`? | start the user's login shell (`$SHELL -l`) in a new PTY. `id`: up to 128 of `A-Z a-z 0-9 - _ . :`, generated when missing. `cwd` may start with `~` (default `~`); it must exist. `env`: extra string variables. `TERM=xterm-256color` and `COLORTERM=truecolor` are always set; `SSH_CONNECTION`, `SSH_CLIENT` and `SSH_TTY` are removed (they would describe a dead link), and `SSH_AUTH_SOCK` points at `agent.sock` when an agent was forwarded. Replies `opened`, then everyone gets `sessions`. |
| `attach` | `id` | server replies `scrollback`: the session's recent output (up to 512 KiB, starting on a line boundary once older output has been dropped), followed by the sequences that restore terminal modes the program set earlier (mouse reporting, bracketed paste, alternate screen), since those scrolled out of the history long ago |
| `input` | `id`, `data` (b64) | write bytes to the session's PTY. Never blocks the connection: input waits in a queue (up to 4 MiB) for a program that isn't reading; past that it is refused with an `error`. |
| `resize` | `id`, `cols`, `rows` | resize the PTY ("last client wins"); both sizes are required |
| `close` | `id` | hang up the session: SIGHUP to every process in it (the shell's session, including background jobs and jobs that ignore SIGHUP), SIGKILL 3 s later to whatever is left. A program that started its own session (`setsid`, a real daemon) is left alone. The `exit` event confirms it. |
| `shutdown` | - | close every session, then stop the daemon (`playdown-server stop` sends this) |

## Server → client

| ev | fields | meaning |
|---|---|---|
| `hello` | `v`, `app`, `version`, `pid`, `caps`, `os`, `arch`, `host`, `home`, `shell` | handshake reply. `caps` lists feature groups (`term` in v1). |
| `pong` | - | reply to `ping` |
| `sessions` | `sessions[]` | full list, in creation order. Sent on request and to every client whenever a session starts or ends. Items: `{ id, cwd, pid, created, cols, rows }` (`created`: Unix seconds) |
| `opened` | `id` | the session from your `open` exists; sent before any of its output |
| `scrollback` | `id`, `data` (b64) | reply to `attach` |
| `output` | `id`, `data` (b64) | live PTY output, for every session, to every client |
| `exit` | `id`, `code`, `closed` | the shell ended (`code` may be null). `closed` is true when it ended because of `close` or `shutdown`. |
| `error` | `msg`, `op`?, `id`? | a request failed; the connection stays up |
| `bye` | `reason` | the daemon is stopping (`stop`, `idle`, `signal`), or was already stopping when you connected (`stopping`). Its sessions are closing. Connect again: a fresh daemon starts once the old one is gone. |

## How Playdown uses it

Per server, Playdown runs the system `ssh` twice, both as its own children:

1. The master (`ssh -M`, a control socket in `~/.playdown/cm/` on the
   client) logs in once, prints the server's `uname -s`/`uname -m` and the
   installed helper's `--version`, then runs `cat >/dev/null`. Its stdin is
   a pipe held by Playdown, so it ends when Playdown exits, even by a crash.
2. When the helper is missing or a different version, Playdown sends the
   binary over the master's login on stdin
   (`cat > tmp; chmod 755; tmp --version; mv -f tmp ~/.playdown/bin/playdown-server`:
   a cut-off upload never replaces a working helper).
3. The channel, also over the master's login, runs `playdown-server
   connect` and carries this protocol for the whole connection.

Playdown pings every 5 s and takes 15 s of silence (or a jump in the wall
clock, meaning the computer slept) for a dead link. It then kills both ssh
processes and reconnects with growing pauses (up to 15 s), `attach`es every
session it shows, and nudges the size (rows - 1, then back) so full-screen
programs redraw. A `close` sent while the link was down is sent again after
the reconnect. Sessions it doesn't show are offered back to the window on
connect (left by a crash, or started from another computer).

Closing a tab sends `close`. Closing a window, disconnecting or quitting
sends `close` for the sessions Playdown opened, and only stops showing the
ones it took over with `attach`: those keep running, as they were found.

## Versions

`hello.v` is the protocol number (`playdown-server --version` prints it
too). It goes up only for a change an older Playdown can't handle. The
helper's version always equals the Playdown version that ships it. A newer
helper binary can be installed while an older daemon still holds sessions;
`connect` then talks to the older daemon, which `hello` reveals.

## Notes

- Every client receives every session's output, like the bridge. A client
  that falls more than 4096 lines or 16 MiB behind is cut off instead of
  slowing the terminals; it reconnects and replays with `attach`.
- A request line over 8 MiB cuts the client off.
- No network listener: only the same user reaches the socket, through SSH.
- Children are always reaped; a stopped daemon leaves no process behind.
