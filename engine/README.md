# playdown-engine

The part of Playdown 2.0 that keeps running without a window. It will own the
sessions (terminals, chats, folders, meters); Playdown Desktop, phones and
browsers only show them.

**Now:** the skeleton. It starts, stops, keeps a log, answers on its own socket,
and has a demo mode with made-up content for building Playdown Desktop. It has
no sessions of its own yet, and opens no port.

One binary, no telemetry. macOS and Linux.

```bash
playdown-engine start             # in the background; returns when it is ready
playdown-engine status --json     # {"running","pid","version","sock","mode"}
playdown-engine logs --lines 50   # also while it is off
playdown-engine stop
```

Its folder is `~/.playdown-next` (`~/.playdown-demo` for the demo), or the one in
`PLAYDOWN_ENGINE_HOME`. It is separate from `~/.playdown`, so it can run beside
the Playdown you use now.

| File | What |
|---|---|
| `engine.sock` | The socket for Playdown Desktop and the command line (`0600`) |
| `engine.lock` | Held while the engine runs: one engine per folder |
| `engine.log` | What went wrong, 1 MB at most. Never chat, terminal text, tokens or codes |
| `devices.json` | Paired devices, once there are any |
| `demo/`, `demo.py`, `demo.sock` | The demo's made-up home folder, its content, and the connection to it |

## Demo mode, for building Playdown Desktop

```bash
export PLAYDOWN_ENGINE_HOME=~/.playdown-demo
cargo run --manifest-path engine/Cargo.toml --features demo -- start --demo
```

Then connect to `ws://localhost/ws` over the unix socket
`~/.playdown-demo/engine.sock`; `GET /info` answers there too. No token. The
messages are those of the phone app (proto 12): [`contract/`](../contract/) says
which, with examples that the demo is checked against.

- Three projects, four terminals and two chats, one of them streaming. Files can
  be edited, sessions opened and closed. Restarting the demo resets the sessions;
  for fresh files, stop it and delete `~/.playdown-demo`.
- It never runs `claude`, never opens a port, and its file commands stop at the
  edge of `~/.playdown-demo/demo`.
- It needs `python3` (the one that comes with Xcode's command line tools will do).
- To act on it from outside, write a command into `~/.playdown-demo/demo/cmd`:
  `echo "pend c1 question" > ~/.playdown-demo/demo/cmd` has a chat ask something.
  The list is at the top of [`tests/fake_bridge.py`](tests/fake_bridge.py), with
  the `FAKE_...` variables that can be set before `start`.
- Not in a release: only a build with `--features demo` has it.

Not there yet: `start --hold`, `hello.engine` and the commands only Desktop uses,
pairing, `--scenario` and `--shell`.

## Develop

```bash
cargo test --features demo        # unit tests, and the real program in temporary folders
tests/demo_check.sh               # the demo through its socket, every group of tests/ws_check.py
../contract/check.py engine target/debug/playdown-engine    # the demo against the contract
cargo clippy --all-targets --features demo -- -D warnings
```

| File | What |
|---|---|
| `src/main.rs` | The command line |
| `src/engine.rs` | The running engine: lock, socket, ready, stop |
| `src/local.rs` | The socket. The same connection code as for a phone |
| `src/home.rs`, `src/lock.rs`, `src/log.rs` | The folder, one engine per folder, the log |
| `src/demo.rs` | Demo mode (`--features demo`) |
| `src/remote/` | `playdown-remote`: everything for phones, tablets and browsers |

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
leaks memory), and a connection can be the owner's (`Who::Owner`).

`tests/fake_bridge.py` and `tests/ws_check.py` come from there too. What was
added also works with `playdown-remote` itself.
