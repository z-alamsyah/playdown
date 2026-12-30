# contract

[`CONTRACT.md`](CONTRACT.md) says which messages go between Playdown and its clients. The conversations beside it are the same thing in a form that can be run.

| Folder | What it has |
|---|---|
| `frozen/connection/` | Connecting, asking whether anyone is there, what is refused |
| `frozen/http/` | The addresses besides `/ws` |
| `frozen/pairing/` | Letting an app or a browser in, and out again |
| `frozen/rpc/` | Files, git and the computer itself (`rpc`) |
| `frozen/chat/` | What Claude Code says, and the chat that Playdown makes of it ([below](#chats)) |
| `socket/` | What only the engine's own socket has |
| `engine/` | What is new for Playdown Desktop, on a connection with `engine=1` (K6, K7) |

`socket/` and `engine/` were written by hand, as nothing was released yet that has it. `frozen/` was recorded, from `playdown-remote` 0.12.1 and (`rpc/`, `chat/`) from Playdown v0.41.1, and is **not changed**: the phone app and the browser page that people have rely on it. When the check fails, the program is wrong, not the example.

## Checking

```bash
contract/reference.sh /tmp/reference                        # playdown-remote 0.12.1, checksum included
contract/check.py remote /tmp/reference/playdown-remote     # the examples are right
cargo build --features demo --manifest-path engine/Cargo.toml
contract/check.py engine engine/target/debug/playdown-engine    # the demo mode does the same
contract/check.py real engine/target/debug/playdown-engine      # the engine itself, as far as it is there
contract/check.py frozen                                    # no frozen example was changed (what is committed)
python3 contract/check_test.py                              # the checker itself
```

Add the path of an example to run just that one. All it needs is Python 3.9. Every example gets a program and a temporary folder of its own; `~/.playdown`, Tailscale and a running Playdown are not touched. When one fails, its folder stays, with the logs.

`SKIP` says what the program lacks. The demo mode opens no port, so it passes over `frozen/pairing/` and `frozen/http/`. The engine itself (`real`) is held against everything in `frozen/` through its port, as a phone sees it. `playdown-remote` has nothing of `engine/`.

## Reading an example

```
# An app forgets the computer.
# needs: port

phone → POST /unpair {"dt":"${full}"}
phone ← 204
phone ← {"ev": "bye", "why": "unpaired"}
phone ← closed
```

One line is one message: who, `→` sent or `←` answered, and what. A line that begins with four spaces goes on with the message before it: headers first, then the body.

| Sent | |
|---|---|
| `GET /info`, `POST /pair {...}` | A request over HTTP |
| `WS /ws` | Opens a WebSocket; `← 101` says that it is open |
| `{...}` | A message on it |
| `text "..."`, `bytes "..."` | Text as it is, or a binary message |
| `close` | Closes it |

| Answered | |
|---|---|
| `200 {...}` | Status, and a JSON body that no cache keeps |
| `404 "..."` | Status, and a plain text |
| `200` with `(any)` | There is a body, and it may change |
| `{...}` | The next message. `sessions`, `workspaces`, `output`, `ui` and `fs_change` come by themselves and are passed over, except right after `101`; any other one is a failure |
| `hello` | The greeting; what it says is in the examples about it |
| `nothing` | Nothing comes for a second |
| `closed` | The connection is closed |

- **Who:** any name is a client. `browser` comes over the HTTPS address: what a browser and Tailscale add (`Host`, `Origin`, the cookie, `X-Forwarded-Proto`) is added. `computer` is the computer's side, in the lines of the "Supervisor protocol"; what it says may have more fields than the example. `demo` is the made-up Playdown behind the demo mode: `demo → status t1 working` has something happen there ([`fake_bridge.py`](../engine/tests/fake_bridge.py) lists what it understands). `demo → group ask` is for the made-up group ([`engine/README.md`](../engine/README.md)).
- **Fields** have to be exactly those of the example, except `cid` in `rpc_result` (CONTRACT.md, K4.2). Of the headers, only `content-type`, `cache-control`, `set-cookie`, `etag`, `accept-ranges` and `content-range` are looked at.
- **`${name:kind}`** stands for a value that changes. The first time it takes any value of that kind, after that `${name}` is the same value again. A `?` after the kind allows `null`.

| Kind | |
|---|---|
| `text`, `int`, `num`, `bool`, `list`, `object` | Any text that is not empty, whole number, number, true or false, list, object |
| `time` | Unix seconds, about now |
| `id`, `key` | The ID of a device; its token or cookie |
| `output` | Output of a terminal in base64. May be empty |
| `code`, `digits` | A code for an app; 6 digits |
| `version` | `1.2.3` |
| `addrs` | A list of `{"addr", "kind"}` |

Known from the start: `${home}` (the home folder), `${computer}` (its name), `${full}` and `${view}` (the tokens of two apps that are paired already, one of them look-only), `${run}` (the token of the link), `${site}` (the HTTPS address), `${echo}` (a program that sends back what it gets), and after `POST /pair` `${confirm}` (the 6 digits, made as an app makes them).

- **Lists that are sent whole** also come by themselves: `remote` with `devices`, `urls` or `network`, `group` with `state`, `nodes`, and `session_info`. Where an example names one, the one that is as described is waited for.
- **`node`:** a message of another computer of the group is another message. `sessions` with a `node` is waited for as such.
- **`# needs:`** `port`, `https`, `socket`, `playdown`, `fresh` or `demo`. `playdown`: something that answers about files and chats, which `playdown-remote` hands on. `fresh`: no agent was ever used in its home folder, as in the one an engine gets here; the demo has made-up ones. `demo`: only the made-up Playdown can do it, such as a phone that asks to be let in.
- **`# group: hold settings`** leaves the example out when the program's `hello.engine.caps` does not name these.
- **`# start: --hold`** is added when the engine is started.
- **`# file: <name> <text>`** puts a file in the home folder first (`{"base64":"..."}` for one that is no text). **`# commit: <folder>`** puts what is there so far into a git of its own; files after it are changes.

## Chats

`frozen/chat/` is read differently: it is not a talk with a program, but what goes on inside one.

```
claude → {"type":"control_request","request_id":"req-1",...}
chat ← {"meta":{"st":"blocked"},"pending":[{"r":"req-1","n":"Bash",...}]}
phone → {"op":"ui_allow","id":"c1","req":"req-1"}
claude ← {"type":"control_response",...}
phone ← {"ev":"ui_answer","id":"c1","req":"req-1","ok":true}
```

| What goes in | |
|---|---|
| `phone → {...}` | What a client sends |
| `claude → {...}` | A line that Claude Code prints; `exit {...}`: it ended |
| `clock → 1500` | So many milliseconds pass. It starts at 2026-01-05 09:00 UTC, and only moves here |
| `disk → {...}` | A line of the conversation on disk, for `resume`; `truncated`: its beginning was not read |
| `title`, `workflow`, `steps` `→` | What the files of Claude Code say from now on: its title, a workflow's run, an agent's steps |
| `start → "..."` | Starting Claude Code fails the next time, with this |

| What comes out | |
|---|---|
| `claude ← start {...}` | Claude Code is started, with this |
| `claude ← {...}` | A line for it; `end`: it is closed |
| `phone ← {...}` | An answer to the clients |
| `chat ← {...}` | What changed in the newest chat since the last time: fields of `meta`, `gone` (fields of `meta` that are not there anymore), `pending`, `cmds`, `n`, `offset`, and the turns from the `from`th of the window on. `all`: the whole |
| `row ← {...}` | The chat's row in the list of sessions |

- A new chat is as `new.txt` says; the others only have what differs from it.
- `claude ←` and `phone ←` are complete: nothing else goes out. `chat ←` and `row ←` are looked at where they stand.
- Left out, as they say nothing here: `ix` and `h` of a turn. The keys of turns (`t1`) and the IDs of requests (`pd-1`) are numbered as they appear, and `(small)` stands for a picture made smaller.
- `${x*9000}` is 9000 times `x`.

The engine's own tests play these (Engine 4). `check.py` takes the fields from them: whatever chat it meets has to have exactly those, no matter what is in it.

## Adding one

1. Write down what is sent. For an answer, what it is waited for by is enough: `phone ← {"ev":"hello"}`, `phone ← 200`. Give the values that change a `${name:kind}`.
2. For something that is released, have the answers filled in: `contract/check.py remote <program> --record <example>`, for `rpc/` with `record_rpc.py`, for `chat/` with `record_chat.mjs`. Read what was written: this repository is public, so no real name, address or folder may be in it.
3. For something new, write the answers by hand, outside `frozen/`.

Not in the examples, as it would take too long or needs a crowd: being cut off after 45 seconds, the 13th device (409 `full`), pairing that runs out. The engine's unit tests have the rules for these. A pairing request that nobody answers for 2 minutes (408) is tested nowhere yet.
