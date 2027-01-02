# The messages between Playdown and its clients

What Playdown Desktop, the phone app and the browser page say to `playdown-engine`, and what it answers. This is the only copy: the specs refer to it by chapter (K1 to K9) and do not repeat it.

- **K3 to K5 are frozen.** They are what the phone app 1.2.1 (`playdown-apps`, commit `00a20c7`), the browser page and `playdown-remote` 0.12.1 (`proto` 12) speak today.
- **K6 grows.** It holds what is new for Playdown Desktop.

| Term | Meaning |
|---|---|
| Client | Playdown Desktop, the phone app, the browser page, the menu bar, the command line |
| Device | A phone, tablet or browser that was let in by pairing |
| Look-only | A device that may see, not change (`view`). The others have `full` access |
| Group, Master, Member | Several computers seen through one of them, the Master. A Member is reached through its Master only |

## K1. Rules

1. **The format is what app 1.2.1 uses now.** No new format, no new `proto`, no translator.
2. App 1.2.1 **and the browser page of `playdown-remote` 0.12.1**, unchanged, work fully with the engine. Both get exactly the messages they get today, without one more field or event. The page that the engine itself serves is that one, and knows a group besides: it connects with `engine=1` and says everything else the way it always did.
3. Desktop uses the same messages as the phone. Its way is always the unix socket of the engine on its own computer.
4. What is needed besides is a **new `rpc` command** or a **new event** (K6), and only for a client that connects with `engine=1`. Fields, ops and events that exist keep their meaning and are not removed.
5. A client ignores fields and events it does not know. App 1.2.1 does.
6. Where this text differs from what the released versions do, **what they do is right**, and this text is corrected. For connections, pairing and the HTTP addresses that is `playdown-remote` 0.12.1; for the content of a chat (`src/lib/claude-ui/remote.ts`, `sync.ts`) and for `rpc` (`src-tauri/src/rpc.rs`) it is Playdown v0.41.1.

The details of each field are not repeated here, so there are no two versions of them:

| Source | What it has |
|---|---|
| [`BRIDGE_PROTOCOL.md`](https://github.com/z-alamsyah/playdown/blob/v0.41.1/BRIDGE_PROTOCOL.md), tag `v0.41.1` | Sessions, terminals, chats (`ui_*`), chat sync v2, `rpc` |
| [`README.md` of `playdown-remote`](https://github.com/z-alamsyah/playdown-remote/blob/v0.12.1/README.md), tag `v0.12.1`, "For apps" | `/info`, `/pair`, `/ws`, `/file`, `/files`, `/tunnel`, and what proto 4 to 12 added |
| The same file, "Supervisor protocol" | The messages about pairing and devices on the computer's side |
| `docs/CHAT_SYNC.md` of `playdown-apps`, commit `00a20c7` | The client's side: keeping, merging, sending again |

## K2. Ways in

| Client | Way | Comes in with |
|---|---|---|
| Desktop on this computer, menu bar, command line | HTTP and WebSocket on the unix socket `engine.sock` | Being the same user; no token |
| Phone, tablet | `http://` and `ws://` over Tailscale, port 7423 | `?dt=<token>` |
| Browser | The HTTPS address of Tailscale, or `http://100.x` | The device's cookie, or the token of a link |

- One text frame is one JSON object. Terminal data is the raw bytes in base64.
- On the unix socket the URL is `ws://localhost/ws`. The host name is ignored.
- The path of a unix socket has 103 bytes at most on macOS.
- On the unix socket only `/info`, `/ws` and `/file` have to be there. Who comes that way is the owner: no `dt`. From inside one of the engine's own sessions `/file` gives what is in the open folders.

Dart opens both through the unix socket with `HttpClient.connectionFactory`; it was tried with the engine's own server. `PdLink` in the phone app takes a way to connect from outside (`SocketOpener`), so its code can be used unchanged.

## K3. HTTP addresses

| Address | What it does | Used by app 1.2.1 |
|---|---|---|
| `GET /info` | Name, `proto`, version, whether pairing is open | Yes |
| `GET /auth?dt=` | The token still counts (204) or was taken away (401) | Yes |
| `POST /pair`, `POST /unpair` | Pairing, and leaving | Yes |
| `GET /ws` | The connection | Yes |
| `GET /file`, `GET /files` | A file to keep, the list of a project's files | Yes |
| `GET /tunnel` | A connection through the computer's network | Yes |
| `GET /`, `/assets/*`, `/api/session`, `/api/pair`, `/api/unpair`, `/web` | The browser page and its Web tab | No, for the browser |
| `/manifest.webmanifest`, `/sw.js`, `/icons/*`, `/apple-touch-icon.png`, `/apple-touch-icon-precomposed.png` | The page as an app on the home screen | No, for the browser |

Examples: `frozen/http/`, `frozen/pairing/`.

**Pairing** differs by kind of device:

| | App | Browser |
|---|---|---|
| Code | 8 characters, in the QR | 6 digits |
| Where | Any address, `POST /pair` | The HTTPS address only, `POST /api/pair`; elsewhere 404 |
| Asked on the computer | Yes. Both show the same 6 digits, and the answer is waited for up to 2 minutes | No: whoever types the digits is in |
| Access | As chosen on the computer; look-only unless `full` is said | `full`, until it is changed on the computer |
| Key | `token`, shown once | Cookie `__Host-playdown_device` |

Pairing stays open for 10 minutes. Five wrong codes, of either kind, close it. 12 devices at most.

## K4. Messages on `/ws`

### K4.1 From the client

| Group | `op` |
|---|---|
| Connection | `ping` (`every`, `quiet`), `part`, `unpair` |
| Lists | `sessions` |
| Terminals | `attach` (`redraw`), `detach`, `input`, `resize`, `open`, `close`, `rename`, `interrupt` |
| Chats | `ui_attach` (`v`, `have`, `first`), `ui_detach`, `ui_page`, `ui_send` (`cid`, `files`), `ui_interrupt`, `ui_allow`, `ui_deny`, `ui_mode`, `ui_model`, `ui_effort`, `ui_open` (`resume`, `title`, `fork`, `cid`), `ui_history`, `ui_pic`, `ui_steps` |
| Commands | `rpc` (`rid`, `cmd`, `args`) |

An `op` that is not known, and text that is not JSON, gets no answer; the connection stays.

### K4.2 From the engine

| Group | `ev` |
|---|---|
| Connection | `hello`, `playdown`, `pong`, `part`, `bye`, `error` |
| Lists | `sessions`, `workspaces` |
| Terminals | `scrollback`, `output` |
| Chats | `ui`, `ui_page`, `ui_ack`, `ui_answer`, `ui_history`, `ui_pic`, `ui_steps` |
| Commands | `rpc_result`, `fs_change` |

`rpc_result` may carry a `cid`: the number Playdown gives to the connection that asked. It means nothing to a client.

In short:

```json
← { "ev": "hello", "proto": 12, "version": "1.0.0", "device": "Pixel 8", "view_only": false, "playdown": true, "home": "/Users/me", "tailscale": null, "addrs": [], "web": null }
← { "ev": "sessions", "sessions": [ { "id": "s1", "label": "claude", "status": "working", "kind": "claude-ui", "ws": "main" } ] }
→ { "op": "ui_attach", "id": "s1", "v": 2, "first": 10, "have": [[41, "1x9f"]] }
← { "ev": "ui", "id": "s1", "part": true, "n": 43, "win": [[42, "k2p0"]], "turns": [ { "ix": 42, "h": "k2p0", "rows": [ { "t": "text", "x": "Hello" } ] } ], "meta": { "busy": false } }
```

### K4.3 The order when a client connects

1. `hello`, always the very first
2. The newest `sessions`, then the newest `workspaces`
3. Terminal output and chats only after `attach` or `ui_attach`
4. After a connection is lost: connect again, then attach again

A client that says nothing for 45 seconds is cut off (later if it gave `every`). Not on the engine's own socket: there the system tells at once when the other side is gone, and a Desktop that is paused must not lose what it holds. Before the connection of a device is closed on purpose it gets `bye` with `why`: `revoked`, `unpaired` or `access`.

Examples: `frozen/connection/`.

### K4.4 The content of a chat

`turns` with `rows`, exactly as Playdown sends them now (`text`, `think`, `note`, `compact`, `tool`, `tl`). These have to be the same: `ix`, `h`, `n`, `win` (50 turns at most), `meta`, `pending`, `cmds`, and the parts of proto 10 (`part`, `cut`, `p`, `mp`).

A client never computes `h`, it only compares. The engine may make it in any way, as long as the same turn has the same `h` while the engine lives.

Examples: `frozen/chat/`, with what Claude Code said to get there.

### K4.5 Length of texts

One format for all clients. Every connection begins with the **short limits**, which are those of today. A client with a large screen asks for the long ones with `client_limits` (K6.1), before its first `ui_attach`.

| What | Short (as today) | Long |
|---|---|---|
| Text of an answer | 8,000 characters | 200,000 |
| The person's message, a plan | 6,000 | 64,000 |
| Report of a subagent | 3,000 | 64,000 |
| Output of a command | 2,500 | 16,000 |
| Result of another tool | 1,500 | 16,000 |
| Command | 1,200 | 16,000 |
| Diff | 60 lines, 300 characters a line | 2,000 lines, 2,000 characters a line |

- The long limits are a design, not measured yet. What is beyond them is asked for with `ui_row` (K6.1).
- A turn whose content differs between the two limits has a different `h` in each, so a client that changes its limits asks for that turn again.

## K5. The `rpc` commands of today

| Group | `cmd` |
|---|---|
| Reading files | `list_dir`, `list_dir_tree`, `is_dir`, `stat`, `read_file`, `fs_read_stamped`, `read_image_data_url`, `search_in_files`, `fs_watch`, `fs_unwatch` |
| Writing files | `write_file`, `fs_write_stamped`, `create_file`, `create_dir`, `rename_path`, `delete_path`, `import_file` |
| Git (only for the clients there are) | `is_git_repo`, `git_status`, `git_head_content` |
| Meters | `sys_sample`, `top_processes`, `kill_process`, `agent_meters`, `agent_usage`, `agent_providers`, `limits` |
| Others | `workspace_open`, `agent_login`, `default_shell` |

App 1.2.1 uses all of them except `agent_usage` and `default_shell`.

| Asked for | Answer: `ok: false` with `error` |
|---|---|
| A command that is not known | `not available remotely`. Playdown itself says `not available remotely: <cmd>`; a client takes either |
| A command that changes something, from a look-only device | `this device is view-only` |
| A folder that is not open, from a look-only device | `outside the folders open in Playdown` |
| Anything but reading, from the browser page | `not available in a browser` |
| A text of more than 16 MB | `the file is too large to open (more than 16 MB)`. New: Playdown read any |
| A large file, while other clients still take in theirs | `too much is being read at the same time: try again`, after 20 seconds. New |
| A large request, while others are still on their way (to a Member over a slow line) | `too much is being sent at the same time: try again`, after 20 seconds. For `ui_send` it is `busy`. New |

- Write `op`, `rid`, `node` and, for `ui_send`, `id` and `cid` before anything long. Of a request that is refused for its size only the start is read, to say why: `request too large` (`big` for `ui_send`) for one of more than 16 MB. Without an `op` there the connection ends.
- For a look-only device a search and `list_dir_tree` do not go into folders that links lead to. New: they did, also out of the open folder.
- `fs_change` can name the watched folder itself. Then so much has changed that the system did not say what: read again what is shown. New.

The browser page has `list_dir`, `stat`, `read_file`, `read_image_data_url`, `sys_sample`, `limits`, `top_processes` and `agent_meters`.

Examples: `frozen/rpc/`. A reason that comes from the system (`No such file or directory (os error 2)`) is in its own words.

## K6. What is new

Everything new is a new `cmd` or `ev`. **App 1.2.1 and the browser page of `playdown-remote` 0.12.1 never get it.**

**A client asks for it with `engine=1` in the address of `/ws`:** `ws://localhost/ws?engine=1` for Desktop, or `ws://100.x.y.z:7423/ws?dt=<token>&engine=1` for a later phone app. Only that connection gets `engine` in `hello`, and the events of K6:

```json
{ "ev": "hello", "proto": 12, "engine": { "version": "0.3.0", "build": "4f1c09ab52de", "api": 1, "node": "8bc910cfbfea8dd9", "caps": ["hold", "terminal"] } }
```

- `caps` names the groups that are there **and that this connection may use**. Desktop **hides** what belongs to a group that is not named. That way the demo mode, and an engine that is not finished, can be used.
- `api` goes up only for a change that is not compatible. Desktop supports the current number and the one before it.
- `build` tells two engines of the same version apart. It is made from the bytes of the program: another build has another one.
- `node` is the ID of the computer connected to (K6.5): 16 hexadecimal digits, the same after every start.
- `playdown-remote` 0.12.1 ignores `engine=1` and answers `hello` without `engine`. Desktop takes it for an engine without any group. That is for development only.
- Without `engine=1` a command of K6 is answered like one that is not known (K5).
- A command that was done and has nothing to say is answered `"result": null`.
- What a command changes comes to everyone as an event, also to who asked. To them the answer comes first. Only for `terminal` and `chat`, whose changes are seen in `sessions` and `workspaces`, either may come first.

| Asked for | Answer: `ok: false` with `error` |
|---|---|
| A command of a group that is not in `caps` because it is not there | `not available remotely` |
| A command of K6.2, from a look-only device or the browser page | `this device is view-only` |
| A command of K6.3, from anywhere but the unix socket | `only on the computer itself` |
| A command of K6.2 or K6.3, from inside one of the engine's own sessions | `not from inside Playdown: use its Settings, or a terminal outside of it` |
| `args` that are missing or of the wrong kind | `bad arguments` |

### K6.1 For every client, look-only too

| Group | `cmd` | Answer |
|---|---|---|
| `limits` | `client_limits` `{size}`; `size`: `short`, `long` | The length of texts on this connection (K4.5) |
| `nodes` | `nodes_watch` `{on}` | The computers of the group, and what the Members have (K6.5) |
| `detail` | `session_detail` `{id}` | What Session Detail shows, without the graph |
| `usage` | `usage_history` `{id?, range}`; `range`: `1h`, `24h`, `7d` | Points with average and peak. Without `id`: the whole computer. Gaps are not filled |
| `usage` | `usage_watch` `{id?, on}` | While it is on, a `usage` event every 5 seconds |
| `row` | `ui_row` `{id, ix, path, part, from?}` | A text of a chat that was cut, in full, 64 KB at a time |
| `row` | `ui_kids` `{id, ix, path, from?}` | All rows of a subagent, 100 at a time |

### K6.2 For clients with full access

Through the unix socket, or from a device with full access over Tailscale. A look-only device is refused. A Master may pass these on to a Member.

| Group | `cmd` | What it does |
|---|---|---|
| `engine` | `engine_status` | Version, memory, number of sessions, mode |
| `terminal` | `term_open` `{ws, cwd, agent}` → `{id}` | Opens a terminal in a folder and says its ID |
| `terminal` | `session_move` `{id, position}`, `workspace_close` `{ws}` | Order of the tabs, closing a workspace |
| `chat` | `chat_open` `{ws, cwd?, resume?, ...}` → `{id}` | Opens a chat and says its ID |
| `chat` | `claude_status` | Whether Claude Code is on this computer, its version and who pays for it |
| `chat` | `term_claude`, `term_claude_take`, `chat_as_terminal` `{id}` | A terminal that becomes a chat, and a chat that becomes a terminal |
| `chat` | `chat_unqueue` `{id}` | Takes back a message that waits for the end of a turn |
| `chat` | `list_skills` `{root?}` | Skills, subagents and commands, for the slash menu |
| `chat` | `session_fork` `{id, k?}` → `{id}` | A fork of an open session or of a past one. With `k` (the key of a turn) it has the conversation **before** that message, as `fork` in `ui_open`. Without `k`, all of it |
| `agents` | `agents_list` | The agents that a chat can be with, and which of them are on this computer |
| `agents` | `chat_past` `{agent, ws?, cwd?, cursor?}` | The past conversations of an agent other than Claude Code |
| `lost` | `sessions_lost`, `sessions_reopen` `{ids}` | What was open when the engine ended the last time, and opening it again |
| `settings` | `settings_get`, `settings_set` `{key, value}` | The settings of sessions, which the engine keeps. A secret is never sent |
| `files` | `path_info` `{path, base?}`, and `regex` in `search_in_files` | Where a path leads that stands in a text; searching files for an expression |
| `preview` | `html_preview_file` `{page, path}` | A file that belongs to an HTML page |
| `awake` | `keep_awake_get`, `keep_awake_set` | Keeps the computer awake. Not there where it cannot be done, as on Linux |
| `quota` | `quota_...`, `agent_folder_add`, `agent_folders_found`, `claude_meter_connect` | Installs, connects and reads the quota of accounts through **quota-axi**, as now |
| `setup` | `agentcfg_...` | Skills, rules and subagents of the agents, as now |

### K6.3 From the unix socket only

Commands that change who may come in, or whether the engine runs. Never passed on to another computer.

**What runs inside a session of the engine may only look**, also through the unix socket: `hello.view_only` is `true`, and `caps` has what K6.1 has. An agent runs as the same person as Desktop, and could say yes to its own question otherwise. A Desktop that is started from a terminal of the engine it connects to is one of these.

| Group | `cmd` | What it does |
|---|---|---|
| `hold` | `engine_hold` | Desktop becomes a holder of the engine (K7) |
| `hold` | `engine_quit` `{force}` | Says goodbye. In the default mode the engine stops too. When something is at work and `force` is not given, the answer is `{busy: [id]}` and it does not stop |
| `engine` | `engine_log` `{lines}` → `{text}` | The last lines of the engine's log, as `logs` on the command line |
| `usage` | `usage_clear` | Removes the CPU and RAM history of this computer |
| `engine` | `engine_mode` `{keep, login}`, `engine_stop` `{force}` | Engine mode and start at login; stopping |
| `settings` | `settings_set` for remote, HTTPS and Telegram | The settings of access |
| `telegram` | No command: the settings `telegramToken` and `telegramChat`, and a line in `remote_state` | A bot of the person's own that tells them when an agent needs them, or is done |
| `remote` | `remote_state`, `remote_pair`, `remote_decide`, `remote_access`, `remote_revoke`, `remote_rename` | `args` are those of the "Supervisor protocol" |
| `files` | `copy_into` `{src, dir}` | Copies a file of this computer into a folder |
| `voice` | `voice_...` | Speech to text, with whisper.cpp on this computer |
| `update` | `app_update_...` | A newer Playdown |
| `group` | The table below | The group of computers |

**Messages of the group:**

| `cmd` | What it does | Used on |
|---|---|---|
| `group_state` | The role, and the list of computers. On a Member just itself and its Master | All |
| `group_join` `{link}` or `{addr, code}`, `group_join_cancel` | Joins, or stops waiting | The computer that joins |
| `group_decide` `{req, approve}` | Answers a computer that asks to join | Master |
| `group_rename` `{node, name}` | Another name, for this computer or for a Member | All; for a Member its Master |
| `group_remove` `{node}` | Out of the group | Master |
| `group_access` `{view}` | Look-only for this computer | Member |
| `group_leave` | Leaves the group | Member |

**Pairing is opened** with `remote_pair`, for devices and computers alike. What each command says exactly is in K6.6.

### K6.4 New events

| `ev` | What it has | Sent to |
|---|---|---|
| `engine` | `{stops: true}`: the engine ends on purpose, and closes the connection. A connection that breaks without it means a crash | Everyone |
| `usage` | `{id?, point}`: a new CPU and RAM sample, without `id` of the whole computer | Clients that use `usage_watch`, for what they watch |
| `awake` | `{state}`: what `keep_awake_get` would answer now | Clients with full access |
| `nodes` | `{nodes}`: the computers that this client can open. On a Member and on a computer without a group just this one | Clients that use `nodes_watch` |
| `term_owner` | `{id, by}`: the size of the terminal is held by device `by`, or `null`. For "In use on another device". On a Member `by` can also be a device of its Master, or the Master itself. A client that connects gets one for each terminal that is held, right after `workspaces` | Clients with full access |
| `term_end` | `{id, code}`: the shell of a terminal ended, with this exit code (128 and the number of the signal, when one ended it). The terminal stays in `sessions` with what it shows, until someone closes it | Everyone |
| `session_info` | `{id, agent?, now?, model?, context_left?, failed?, queued?}`: what a list can say of a session besides its row (below) | Everyone |
| `trouble` | `{kind, path?}`: something is wrong with the engine. With `over: true`: not anymore (below) | Clients with full access |
| `settings` | `{key, value}`: a setting changed. A secret is only `true` or `false` | Clients with full access |
| `remote` | `{line}`: `pairing`, `request`, `devices`, `https`, `urls` as in the "Supervisor protocol", `network`, and `telegram` (K6.6). With `group`, `pairing` also has `computer: {code, link}`, for a computer that joins | The unix socket only |
| `group` | `{state}`: something in the group changed. `{request}` and `{request_end}`: a computer asks to join. `{join}`: how it goes, on the computer that joins | The unix socket only |

- **`term_owner`, `term_end`, `session_info` and `trouble` hold until the next one** about the same thing. A client that connects gets those that hold, right after `workspaces`.
- **`session_info`** is whole every time: a field that is not there does not hold anymore. `agent` is who the chat is with, `{id, name}`, when that is not Claude Code (K6.6, `agents`). `now` is the step that runs, `{n, v, d}` as in a tool's row of a chat. `model` is its name for people. `context_left` goes from 1 (empty) to 0. `queued` is the message that waits for the end of the turn: `{text, cid?, held?}`, of its text the first 2,000 characters (K6.6, `chat`). `failed: true`: the agent stopped with an error; which one is in `meta.err` of the chat. It can come a moment before `sessions` has a new session.
- **`trouble`:** `disk_full`: nothing can be saved. `no_access`: the system does not let the engine into the folder `path`. `data_reset`: its data could not be read, so it began anew; `path` is where the old file is. This one holds until the engine ends.
- **The event says who is asking:** a device comes with `remote`, a computer with `group`. The two dialogs can differ without another field.

The exact content of a command is settled **before** its group is built, by adding examples to `contract/` and answers to the demo mode (K8). Every group has both now: K6.6, with examples in `engine/`. Until the engine itself has a group, it can still be changed when Desktop turns out to need something else (K9).

### K6.5 Other computers of the group

`node` is the ID of a computer. Without it, the computer connected to is meant.

1. The client sends `nodes_watch` with `on: true`.
2. The engine sends `nodes`, and again whenever the list changes. On a Member and on a computer without a group it has just this computer.
3. On a Master `sessions` and `workspaces` now also come for each Member that is online: an event of its own for each, with its `node`. They are not mixed into one list. IDs are only unique on their own computer, so `t1` can be there twice.
4. To reach a Member the client adds `node` to messages of K4, K5, K6.1 and K6.2. Answers and events carry the `node` they come from. For `GET /file` and `GET /files` it goes in the address, `&node=<ID>`; `path` and `root` are the ones on that computer.
5. The computer connected to is meant without a `node`. Its own ID may be given too, but what comes from it never has one.

**A computer that cannot be reached** is answered at once, with `why`: `offline`, `update` (its Playdown has to be updated) or `unknown`. On a Member, any other computer is `unknown`. A message that names another computer is never done on this one instead.

| Sent | Answer |
|---|---|
| `rpc` | `rpc_result` with `ok: false`, `error` and `why` |
| `ui_send` with `cid` | `ui_ack` with `ok: false` and `why`: it was not sent |
| Anything else | `error` with `op`, `id`, `msg` and `why` |

| `GET /file`, `GET /files` | 502 for `offline` and `update`, 404 for `unknown`, with the reason as text for people. 404 is also a file that is not there |

**Files have their own connection to a Member,** which the engine opens when they are asked for. Typing does not wait for a large file, and the answer to a command for files can come before or after anything else that was asked at the same time. A `ui_send` with large files goes that way too. What the client sends for the same chat after it still arrives after it.

**When the connection to a Member breaks:**

- An `rpc` that was not answered ends with `offline`. It may have been done all the same.
- A `ui_send` that no turn has the `cid` of yet, and no `ui_ack` either, is sent again with the same `cid` when the computer is back, as after a connection of its own that was lost.
- `nodes` says `offline`. The client keeps the last lists of that computer, if it wants to show them.
- When it is back, `nodes` says `online` and its lists come again, whole. What was attached or watched there has to be asked for again.
- It can also be `offline` for a moment for one client only, when just that client's part of the connection broke. For the client it is the same.

Without `nodes_watch` no message has a `node`, except `hello.engine`. So app 1.2.1 and the browser page of `playdown-remote` 0.12.1 never see one.

The engine's own page (`engine/src/remote/page.html`) does all of this, and can be read as an example: IDs of other computers get the computer in front where they come in (`arrived`) and lose it where they go out (`say`).

### K6.6 The groups, one by one

**`engine`**

| `cmd` | `args` | `result` |
|---|---|---|
| `engine_status` | | `{version, build, mode, started, memory, sessions}`; `build` as in `hello`, `mode` as in K7, `started` in Unix seconds, `memory` in bytes (the engine alone), `sessions` how many |
| `engine_log` | `{lines?}`, 100 when not given, 5,000 at most | `{text}` |
| `engine_mode` | `{keep?, login?}`, at least one | `null`. Changes the settings of these names. `login` is a LaunchAgent on a Mac, and on Linux a service of `systemd --user` that starts with the computer. What the system has counts, also after the person took it away there. When the system refuses, `error` says why, in words for people |
| `engine_stop` | `{force?}` | `{stops: true}`, and it ends. `{busy: [id]}` when something is at work and `force` is not given |
| `engine_stop` | `{unused: true}` | `{stops: true}`, and it ends, only when no session is open and no Desktop holds it. Otherwise `{stops: false}` |

**`group`**

| `cmd` | `args` | Error |
|---|---|---|
| `group_state` | | |
| `group_join` | `{link}`, or `{addr, code}` with `addr` as `host` or `host:port` (7424 when not given) | `not a link of Playdown`, `not an address`, `a code has 8 letters and digits`, `this computer is joining already`, `this computer is a Master: remove its Members first`, `this computer is a Member of <name>`, `another computer asks to join this one: answer it first` |
| `group_join_cancel` | | `this computer is not joining` |
| `group_decide` | `{req, approve}` | `nobody is waiting for that answer` |
| `group_rename` | `{node, name}` | `no such computer` |
| `group_remove` | `{node}` | `no such computer` |
| `group_access` | `{view}` | `this computer is in no group` |
| `group_leave` | | `this computer is in no group` |

`group_state` answers what the event `{state}` has too, the others `null`:

| Field | Value |
|---|---|
| `role` | `standalone`, `master` or `member`. The first computer that is let in makes this one a Master, the last one that goes ends it |
| `computers` | This one first. On a Master its Members, on a Member its Master, and never the other Members |
| `request` | The computer that is asking to join, or `null`: `{req, name, platform, confirm}` |
| `join` | The attempt to join that is on its way, or `null`: as the event `{join}` |

| Of a computer | Value |
|---|---|
| `node`, `name` | |
| `self`, `master` | Whether it is this one, and whether it is the Master |
| `status` | `online`, `offline`, or `update`: its Playdown has to be updated |
| `last_seen` | Unix seconds. `null` while it is online |
| `platform` | `macos` or `linux` |
| `version`, `cores`, `ram` | Of its engine; processor cores; bytes of memory |
| `latency_ms` | `null` when it is not online. A change of this alone is no event |
| `caps` | The groups that can be used there from here. Empty when it is not online |
| `access` | `full`, or `view`: the Member lets its Master only look |
| `joined` | Unix seconds. `null` on a computer that is no Member |

On a Member the row of its Master has only `node`, `name`, `addr`, `self`, `master` and `status` (`online` or `offline`).

**The name of a computer** is the one that its system has, until `group_rename` gives it another. That one is kept, on a computer without a group too, and is the name everywhere: in `group_state`, `nodes`, `/info`, links and on the browser page. A Member and its Master tell each other, at once or when they meet again; when both have changed it, the later name counts. A device that is paired already asks `/info` for it.

- **A computer asks:** `{request}` comes to the Master. Both computers show the same `confirm`, and the person answers with `group_decide`. How it ended comes as `{request_end: {req, end}}`, with `end` as for a device: `approved`, `denied`, `timeout` (2 minutes), `cancelled` (pairing was closed), `left`. One computer asks at a time, and a Master has 8 Members at most.
- **On the computer that joins** each step is an event `{join}`. First `connecting`, then `waiting` with `name` and `confirm`: the person compares the digits and says yes on the Master. The last one is one of these:

| `join.state` | Meaning |
|---|---|
| `approved` | It is a Member now |
| `denied`, `timeout` | The person said no, or nobody answered |
| `full` | The Master has no room |
| `busy` | Another computer is asking the Master just now |
| `self` | The address is this computer's own |
| `update` | The Master's Playdown is too old for this one |
| `code` | The code is wrong or has run out |
| `fingerprint` | Not the Master that the link was made for |
| `unreachable` | No answer from that address |
| `cancelled` | `group_join_cancel` |

- `removed` comes later: the Master took this computer out. One that was offline then is told when it is back.
- **Members come in where phones do.** When `remoteAccess` is switched off on the Master, its Members are offline until it is on again.
- **Joining switches `remoteAccess` off.** On a Member it cannot be switched on, and pairing cannot be opened: `this computer is a Member of <name>`. The list of devices is kept. After leaving, remote access stays off until someone switches it on.

**`hold`**

| `cmd` | `args` | `result` |
|---|---|---|
| `engine_hold` | | `null`. This connection holds the engine |
| `engine_quit` | `{force?}` | `{stops: true}`: it ends now. `{stops: false}`: it goes on, as it is in Engine mode or someone else holds it. `{busy: [id]}`: nothing was changed, and this connection still holds it |

At work is a session with the status `working` or `blocked`. `engine_quit` from a connection that does not hold the engine: `this connection does not hold the engine`.

**`limits`:** `client_limits` `{size}`; `short` or `long`; `null`. In the demo mode the texts are the same in both.

**`nodes`:** `nodes_watch` `{on}`; `null`, and then the event `nodes`. For each computer it has `node`, `name`, `platform`, `status` and `self`. For another one than this also what `hello` would say there:

| Field | Value |
|---|---|
| `view_only` | Whether this client may only look there: because it may only look here, or because the Member lets its Master only look |
| `caps` | The groups it can use there. Empty when the computer is not online |
| `home` | The home folder there. `null` when it is not online |

**`settings`:** `settings_get` answers all of them, `{key: value}`. `settings_set` `{key, value}` answers `null`. A value that is the same as before is no change, so no event.

| Key | Value | When nobody chose | Changed by |
|---|---|---|---|
| `agentCommand` | What a new agent terminal runs, one line. Empty: as when nobody chose | `"claude"` | Full access |
| `agentFolders` | `{claude: [folder], codex: [folder]}`: other accounts, for the meters | Both empty | Full access |
| `meterProviders` | `[name]` | `[]` | Full access |
| `shellIntegration` | `true`, `false` | `true` | Full access |
| `remoteAccess`, `remoteHttps` | `true`, `false` | `false` | The unix socket |
| `telegramToken` | Text. Secret: shown as `true` (there is one) or `false` | `false` | The unix socket |
| `telegramChat` | A number as text, may begin with `-` | `""` | The unix socket |
| `keep`, `login` | `true`, `false` | `false` | `engine_mode` only |

Errors: `no such setting`, `not a value for this setting`, `engine_mode changes this one`. What only concerns a window, such as the theme, Desktop keeps itself.

**`terminal`**

| `cmd` | `args` | `result` |
|---|---|---|
| `term_open` | `{ws?, cwd?, agent?}`. Without `ws` the first workspace, without `cwd` its folder. `agent: true` runs `agentCommand` in it | `{id}`. It can be attached to at once |
| `session_move` | `{id, position}`: its place among the sessions of its workspace, from 0. Past the end is the last | `null` |
| `workspace_close` | `{ws}`. Ends its sessions, without asking. Its files stay | `null` |

Errors: `no such workspace`, `no such folder`, `no such session`.

**`remote`:** `args` are those of the "Supervisor protocol", without `cmd`.

| `cmd` | `args` | Error |
|---|---|---|
| `remote_state` | | |
| `remote_pair` | `{open}` | `remote access is not on`; when it is on but cannot come up, the `error` of `network` |
| `remote_decide` | `{pid, approve, access}` | `nobody is waiting for that answer` |
| `remote_access` | `{id, access}` | `no such device` |
| `remote_rename` | `{id, name}` | `no such device` |
| `remote_revoke` | `{id}` | `no such device` |

- `remote_state` answers `{lines}`: how everything is now, as the same lines that later come with `remote` events: `network`, `urls`, `https`, `pairing`, `request` when someone is asking, `devices`. The others answer `null`.
- **Remote access is switched on** with the settings `remoteAccess` and `remoteHttps`, not here. How that goes comes as lines: `{"event":"network","state":"off"}`, `"ready"` with `url`, or `"error"` with `error` and `hint`. The line `https` has the same form, and also `"starting"`. Both change by themselves too: Tailscale is switched off, and comes back.
- **Only Tailscale gets in.** `addrs` never has a `lan`. Without Tailscale there is no `url`, no code and no QR.
- `decide` without `access` lets a device in look-only.
- With `group`, an open `pairing` also has `computer: {code, link}`, for a computer that joins. The code is the one of `app`. The link is the one of `app` with `f` added, the fingerprint of this computer. The QR and the link for a phone do not have it.

**`telegram`** has no command. The bot works while `telegramToken` and `telegramChat` are set, also without remote access, without Desktop, and after a restart. On a Member it does not: its Master's bot tells of the sessions there too, and a token is refused as `remoteAccess` is.

How it is comes as a line, last in `remote_state` and in the event `remote`:

| `state` | With | |
|---|---|---|
| `off` | | No token, or a Member |
| `starting` | | It asks Telegram who it is |
| `ready` | `bot` | Its name in Telegram, without `@` |
| `error` | `error`, `hint` | Text for people: the token or the chat is wrong, there is no chat yet, Telegram cannot be reached, another program uses the same bot |

- A new token or chat gets a first message there, so the person sees that it works.
- Desktop sets the chat before the token, or both right after each other.
- With a token and no chat the bot answers whoever writes to it with the ID of that chat, and does nothing else.
- It writes when a session becomes `blocked` or `done`, with what a terminal shows or a chat asks. Secrets are masked as far as they can be told from other text. Buttons answer a terminal with a key, and a chat with yes or no. `/status`, `/tail 1` and `/send 1 text` are for the rest.

**`chat`**

| `cmd` | `args` | `result` |
|---|---|---|
| `chat_open` | `{ws?, cwd?, resume?, title?, model?, mode?, effort?}`. `ws` and `cwd` as in `term_open`. `resume`: the ID of a Claude session. `model`, `mode`, `effort` as in `ui_model`, `ui_mode`, `ui_effort` | `{id}`. When a chat with that session is open already, it is that one |
| `claude_status` | | `{found, version?, signed_in?, plan?}`. `plan` as in `agent_providers` |
| `term_claude` | `{id}` of a terminal | `{session_id, cwd, busy}`: the Claude session that runs in it. `null`: none |
| `term_claude_take` | `{id}` | `{id}` of a chat with that session. The terminal is closed, and the chat has its place among the tabs |
| `chat_as_terminal` | `{id}` of a chat | `{id}` of a terminal with that session, in its place |
| `session_fork` | `{id, k?}`; `id` of an open chat, or the ID of a Claude session, open or past | `{id}` of the new chat, right after the one it comes from |
| `chat_unqueue` | `{id}` of a chat | `{text, cid?, pictures?}`: the message that waited, in full. `pictures`: how many it had. They are not sent back |
| `list_skills` | `{root?}`: a project, for what it has besides | `[{kind, name, description, path, scope}]`; `kind`: `skill`, `agent`, `command`; `scope`: `user`, `project`, `plugin:<name>` |

Errors: `no such workspace`, `no such folder`, `no such session`, `not a chat`, `no such message` (no message of the person has that `k`), `no Claude session in this terminal`, `Claude is working`, `no message waits`, and `send a message first`: a fork without a message of its own cannot go on in a terminal.

**A message that waits.** `ui_send` with `"queue": true` is not refused as `busy` while Claude works: the engine keeps the message and sends it when the turn has ended, also when no client is there anymore. One at a time: the next one is refused with `why: "queued"`. While it waits, `session_info` has `queued` (K6.4). When the turn does not end well (it was stopped, or Claude Code broke), the message is not sent: `held` is `true` then, and it is the person's to take back with `chat_unqueue` and send again, with the same `cid` if they like. A client without `queue` finds everything as it was.

**The name of a chat** that `rename` gives (`custom` in `sessions`) belongs to its Claude session. It is there again when that session is opened, however it is opened, and `ui_history` has it as `t`. A terminal that is renamed while Claude Code runs in it names that session too. An empty name takes it away. The engine keeps the name; Claude's own files are not changed.

What a subagent wrote comes with the chat and with `ui_kids`, the steps of a workflow with `ui_steps` (K4). There is no command that sends Claude's own files.

**`agents`:** chats with other agents than Claude Code.

| `cmd` | `args` | `result` |
|---|---|---|
| `agents_list` | | `[{id, name, found, version?}]`. `found`: its program is on this computer. Claude Code is the first one, with the `id` `claude` |
| `chat_open` | As in `chat`, and `agent?`: an `id` of `agents_list`. Without it: `claude` | `{id}` |
| `chat_past` | `{agent, ws?, cwd?, cursor?}`. `ws` and `cwd` as in `chat_open` | `{items, next?}`. `items`: `[{id, title, at, cwd}]`, as the agent orders them. `title` and `at` (Unix milliseconds) can be `null`. With `next` as `cursor` the next ones come |

- **Everything else is as for any chat.** In `sessions` it has the `kind` `claude-ui` too, and `label` is the name of the agent. A client that knows nothing of this group shows it and can answer it.
- **Who it is with** is in `session_info.agent` and in `session_detail.agent`. Where it is not there, it is Claude Code.
- **What can be chosen** (`models`, `levels`, `modes` in `meta`) is only known once the agent runs: it starts when someone looks at the chat. Until then, and for what an agent does not have, a list is empty. `chat_open` takes a `model`, `mode` or `effort` unseen. When the agent does not take one, the chat says so.
- **`resume`:** `chat_open` takes an `id` of `chat_past`, with its `cwd`. What was said before comes from the agent when someone looks at the chat. When it does not have that conversation anymore, `meta.err` says so.
- **What an agent cannot do:** without `fork: true` in `meta` a chat has no forks. Of a long conversation only the end is kept; what came before it is a note that says so.
- `chat_past` starts the agent and ends it again. It is not for Claude Code, whose past is in `ui_history`. Its `error` is otherwise what the agent says, for the person: that nobody is signed in, say.

Errors: `no such agent`, `agent not found` (its program is not here), of `session_fork` `this agent cannot fork`, and of `chat_as_terminal` `the agent is working` and `not with this agent`. `term_claude`, `term_claude_take` and `claude_status` are only about Claude Code.

**`lost`**

| `cmd` | `args` | `result` |
|---|---|---|
| `sessions_lost` | | `{crashed, sessions}`. `sessions`: `[{id, kind, name, ws, cwd, session_id?}]`, with `kind` as in `session_detail`. `crashed: false`: it was stopped |
| `sessions_reopen` | `{ids}`: those that are wanted, or none | `null`. The others are forgotten, and `sessions_lost` is empty from then on |

- Projects are open again by themselves when the engine starts, sessions are not: a person may have closed Playdown to be rid of them.
- They come back with the same `id`, name and place. A chat goes on with its Claude session. A terminal has a new shell in the same folder; what it showed is gone.

Error: `no such session`.

**`row`**

| `cmd` | `args` | `result` |
|---|---|---|
| `ui_row` | `{id, ix, path, part, from?}` | `{text, from, next, total, partial}` |
| `ui_kids` | `{id, ix, path, from?}` | `{rows, from, next, total}` |

- `ix` is the turn. `path` is the place of the row in `rows`, and for each subagent further the place among **all** its rows: `[3]`, `[3, 17]`.
- `part` is the field that was cut: `x`, `cmd`, `out`, `res`, `plan` or `diff`. For the person's message it is `u`, with an empty `path`. A `diff` comes as text, each line with its sign (`+`, `-`, a space, `@`) in front.
- A text that was cut ends with `…`. A `diff` that was cut has as many lines as K4.5 allows.
- `ui_row`: `from`, `next` and `total` are bytes of UTF-8. A piece never ends inside a character. Ask again with `next` until it is `null`. `partial: true`: the tool still runs, so there may be more later.
- An app that takes a chat in parts gets a long turn without its first rows (`cut`). Those count in `path` all the same.
- A subagent's row comes with the last 30 of its rows. `ui_kids` has them from the first one, 100 at a time, or fewer when they are long; `next` as above, but in rows. Its `total` also tells which places the last 30 have.

Errors: `no such session`, `no such row`.

**`detail`:** `session_detail` `{id}`. What does not exist is left out. Error: `no such session`.

| Field | Value |
|---|---|
| `id`, `kind`, `name` | `kind`: `chat` or `terminal` |
| `ws`, `cwd`, `branch?` | |
| `opened` | Unix milliseconds |
| `status`, `since` | As in `sessions` |
| `claude?` | `{session_id, model, mode?, context_used?, context_size?, input?, output?, cost_usd?}`, as far as it is known. In a terminal it is there while Claude Code runs and its status line is connected (`claude_meter_connect`), without `mode`, `input` and `output` |
| `agent?` | In place of `claude`, for a chat with another agent: the same, as far as it is known, with the `id` and `name` of the agent |
| `now` | `{cpu, mem, tool_cpu?, tool_mem?}` of the session with all it started. `tool_...`: what of it belongs to programs that Claude runs |
| `top` | Its processes that use the most CPU, 5 at most. The rows are those of `top_processes` |

CPU is in cores (`1.5` is one and a half), memory in bytes. Here and in `usage`.

**`usage`**

| `cmd` | `args` | `result` |
|---|---|---|
| `usage_history` | `{id?, range}` | `{step, cores, ram, points}`. `step` in seconds: 5 for `1h`, 60 for `24h`, 600 for `7d` |
| `usage_watch` | `{id?, on}` | `null`. For this connection, and for several at once if asked for each |
| `usage_clear` | | `null`. Of the whole computer and of all sessions |

- A point: `{t, cpu, cpu_max, mem, mem_max, tool_cpu?, tool_mem?, swap?}`. `t` is Unix seconds, `cpu` and `mem` are the average of that `step`, `..._max` the highest value in it.
- Points begin with the second look, up to 10 seconds after a session was opened. Those of a terminal go with it, those of a chat are there when it is opened again.
- When the engine was off or the computer asleep there are no points, and none of the whole computer either while no session was open and nobody watched it. Two that are further apart than `step` have a gap between them: do not draw a line across it.
- The event has `point` with a `step` of 5. Of the whole computer it also has `swap`: the bytes of memory that are on the disk now. `usage_history` does not have it.

Error: `no such session`.

**`files`**

| `cmd` | `args` | `result` |
|---|---|---|
| `path_info` | `{path, base?}`. `path` may begin with `~/`, or be relative to `base` | `{path, dir}`, with the whole path. `null`: nothing is there |
| `copy_into` | `{src, dir}` | The path of the copy. A name that is taken gets a number |
| `search_in_files` | `{root, query, regex: true}` | As in K5: at most 500 lines, `[{path, line, text}]`. `query` is an expression here. Without `regex: true` it is words, as always |

Errors of `copy_into`: `no such folder`, `no such file`.

- An expression is looked for in each line by itself, in upper or lower case: `^` and `$` are the ends of the line, with the spaces that `text` leaves out. A client that wants it more exact looks through the lines it gets. As there are never more than 500, some may be missing then.
- `\w`, `\d`, `\s` and `\b`, and upper and lower case, only know the letters of ASCII. There is no `(?=`, `(?!`, `(?<=`, `(?<!`, `\1` or `\p{...}`.
- Error: `cannot search for this expression: ...`, with the reason. Also for one that is too large (about 600 letters).

**`preview`:** `html_preview_file` `{page, path}` → `{mime, dataBase64}`. `page` is the HTML file, `path` a file beside it, relative to its folder. Desktop shows the page in a web view without a network, and asks for each file that the page wants. Only what a web page is made of is sent, and nothing outside the folder of the page, also not through a link.

Errors: `no such page`, `outside the folder of the page`, `no such file`, `not a file for a page`, `too large` (more than 10 MB).

**`awake`:** both commands answer the state, and the event `awake` has it when it changes: `{mode, held, display, until}`.

| Field | Value |
|---|---|
| `mode` | `off`; `agents`: while an agent works; `until-off`; or a number of minutes, 1 to 1440 |
| `held` | Whether the computer is kept awake at this moment |
| `display` | The screen as well |
| `until` | Unix seconds, when minutes were asked for. Otherwise `null` |

`keep_awake_set` `{mode?, display?}`, at least one. The engine itself knows who works, so nobody has to tell it.

**`quota`**

| `cmd` | `args` | `result` |
|---|---|---|
| `quota_status` | | `{version, installed, node, node_ok, brew, installing, node_installing, providers}`. `version` is the one that would be installed, `installed` the one that is there or `null`, `providers` is `[{id, name}]` |
| `quota_install`, `quota_install_node` | | The version |
| `quota_setup_stop` | `{job}`: `install`, `node` | `null`. What was running is answered with the error `stopped` |
| `quota_uninstall` | | `null` |
| `quota_auth` | | `[{id, name, state, folder}]`; `state`: `found`, `expired`, `keychain` (macOS has to be asked), `none` |
| `quota_read` | | `[row]`, for the providers in `meterProviders` and the accounts in `agentFolders`. An error as long as quota-axi is not installed |
| `quota_allow_keychain` | `{provider, folder?}` | `[row]` of that account. macOS asks the person first, on that computer |
| `agent_folder_add` | `{provider, input}` | The folder of another account, made if it is not there. It counts once it is in `agentFolders`. `input` is what the person typed: a short name (`work` is `~/.claude-work`), or a path that begins with `/` or `~/`. An error is a sentence to show |
| `agent_folders_found` | | `{claude: [folder], codex: [folder]}`: those that look like one |
| `claude_meter_connect` | `{on}` | As `agent_providers` |

| Of a row | Value |
|---|---|
| `key`, `id`, `name` | `id` is the provider, `key` also says which account |
| `folder` | The folder of another account. `null`: the default one |
| `plan`, `account`, `credits`, `error` | Text or `null` |
| `status` | `fresh`, `stale`, `unavailable`, `auth_required`, `rate_limited`, `error` |
| `reason`, `auth` | Why, in the words of quota-axi, such as `keychain_access_required`; `usable`, `expired_refreshable`, `unusable` |
| `refreshed_at` | Unix seconds or `null` |
| `not_set_up` | Nobody is signed in there |
| `windows` | `[{id, label, kind, left, used, resets_at, time_left, pace, spend}]`; `left`, `used` and `time_left` from 0 to 1 |

Errors: `quota-axi is not installed`, `already running`, `stopped`, `this provider keeps nothing in the Keychain`, `no such account folder`, `this provider has one account only`, `this is the default account`, `not a folder`.

**`setup`**

| `cmd` | `args` | `result` |
|---|---|---|
| `agentcfg_scan` | `{root?}`: a project. Without it, what the person has everywhere | The table, below |
| `agentcfg_plan` | `{root?, intent}` | What a change would do. Nothing is touched |
| `agentcfg_apply` | `{root?, intent, token}`, with the `token` of the plan | `{scan, message, touched}`; `touched`: files with a new text |
| `agentcfg_rule_diff` | `{root?, title, a, b}`: the `mark` of two texts | `[path, path]`: two files to compare |
| `agentcfg_backups` | | `[{id, when, what, files}]`, the newest first, at most 50: what the files of a change had before it. `when` is Unix milliseconds, `what` the change in words, `files` their paths |
| `agentcfg_restore` | `{root?, id}` | As `agentcfg_apply`. All files of that change get the text they had. One that was not there goes to the Trash |
| `agentcfg_repo_fetch` | `{root?, source}`: `owner/repo` or a git address | `{session, url, commit, skills}` |
| `agentcfg_repo_install` | `{root?, session, picks, replace}`; `picks`: names | As `agentcfg_apply` |
| `agentcfg_repo_cancel` | `{session?}` | `null`. Without `session` it stops the fetch, with it the list is thrown away |

| The table | Value |
|---|---|
| `supported`, `home`, `root`, `sandbox` | |
| `agents` | `[{id, name, present, dir, rules_locked}]`. The order of the columns |
| `skills`, `rules`, `subagents` | `[{id, name, description, cells, places, source, read_only, body}]` |
| `cells` | One for each agent: `{state, via, locked}`; `state`: `on`, `off`, `differs`, `unknown`. `locked` says why it cannot be changed |
| `places` | Where it is: `{path, link_to, broken, variant, line, note, mark}`. `variant` 0 is the main text, others differ from it |
| `source` | `{kind, label}` or `null` |
| `notes`, `extras` | `[{kind, agent, text, fix}]`; `[{kind, agent, text, path}]` |

| `intent.do` | Besides |
|---|---|
| `skill_set` | `name, agent, on` |
| `skill_keep` | `name, keep`: the `variant` that wins |
| `skill_delete` | `name` |
| `skill_adopt` | `row`: the `id` of a skill from a plugin |
| `rule_set` | `title, agent, on, text?`: a `mark` |
| `rule_keep` | `title, text`: the `mark` that wins |
| `rule_put` | `title, body, agents` |
| `rule_delete` | `title` |
| `rule_link_agents_md` | Only in a project |

- **The plan** is `{steps, after, lost, warnings, blocked, destructive, simple, ok, writes, token}`. `after` and `lost` are names of agents. `blocked` says why it cannot be done. `simple`: it can be done without asking. `ok` is the word for the button. `writes` are the files with a new text: ask first when one of them is open with changes that are not saved.
- The files may have changed since the plan: then `agentcfg_apply` answers `changed-on-disk`. Ask for the plan again.
- A skill of a repository: `{name, description, dir, files, more, blocked, installed}`. `files` is `[{path, size, script, link}]`, `more` how many were left out. `installed` says what would change, `{dir, changed, added, removed}`, or `null`.
- **Backups are of files with rules**, of the person's own and of all projects. What a restore writes over is kept as well, so it can be taken back too. Skills have none: what goes away is in the Trash.
- A fetched copy waits for an install for half an hour. Then it is gone, as after `agentcfg_repo_cancel`.
- Other errors are sentences for the person, as now.

**`voice`**

| `cmd` | `args` | `result` |
|---|---|---|
| `voice_status` | | `{cli, models, models_dir, installing, downloading, brew}`; `cli`: the path of `whisper-cli` or `null` |
| `voice_install_cli` | | Its path |
| `voice_download_model` | | The name of the model |
| `voice_download_progress` | | `{done, total}` in bytes |
| `voice_setup_stop` | `{job}`: `install`, `download` | `null`. What was running is answered with the error `stopped` |
| `voice_remove` | `{what: "cli"}`, or `{what: "model", model?}`: the name of one. Without it, the one that can be downloaded | `null` |
| `voice_transcribe` | `{dataBase64, model, lang?}`: a WAV of 16 kHz, mono, 16 bits. Without `lang` the language is found out | The text, empty when nothing was said |

Desktop records, as macOS gives the microphone to an app with a window. The recording is not kept: the engine hands it to whisper in a file without a name, which is gone when that ends. At most 4 minutes of it. Homebrew installs and removes `whisper-cli`; one that came another way is not removed. Errors: `already running`, `stopped`, `whisper-cli is not installed`, `no such model`, `not a recording of 16 kHz, mono, 16 bits`. Others are sentences for the person.

**`update`**

| `cmd` | `args` | `result` |
|---|---|---|
| `app_update_check` | | `{latest, newer, way}`; `way`: `install` (Playdown can do it), `command` or `page` (the person has to) |
| `app_update_install` | | The version that is in place now. It counts after a restart |
| `app_update_restart` | `{force?}` | As `engine_stop`. The new Playdown opens once the engine and Desktop have ended |

- **On Linux** the engine is a program of its own, with releases `engine-v<version>`. `latest` is the newest of those, `way` is `command`, and `app_update_install` is refused: the person types `playdown-engine update` there.
- **Where it comes from:** the releases of `z-alamsyah/playdown` on GitHub, the newest one with a file whose name ends in `_aarch64.app.tar.gz`. In it is `Playdown.app`, with the engine in `Contents/MacOS/playdown-engine`. Nothing is looked for without `app_update_check`.
- **What is checked:** the checksum that GitHub has of the file, the signature of the app, that a developer whom Apple knows is still the same one, the version in `Info.plist`, and that the new engine runs here.
- **The whole app is replaced**, in one step. The engine and Desktop go on with their files of before until the restart. After `app_update_install` the installed version is the new one, so `newer` is false.
- **`app_update_restart`:** Desktop quits after `{stops: true}`. The app is opened as soon as both have ended; when Desktop is still there after 30 seconds, it is not.
- `way` is `page` for a copy that cannot be replaced: one that is not in an app, was opened where it was downloaded to, or is in a folder this person may not write in.

In the demo mode nothing is installed, fetched or opened, whatever a command is called; `quota`, `setup` and `voice` change only the made-up home folder, and `app_update_restart` just ends the engine.

**Commands that take long** (`..._install...`, `voice_download_model`, `agentcfg_repo_fetch`, `quota_read`) are answered when they are done, and nothing else waits for them. They go on when the connection is lost: `quota_status` and `voice_status` say whether something still runs.

## K7. Running the engine

Desktop knows one program and one socket. The demo mode and the real engine are the same program:

| Command | What it does |
|---|---|
| `playdown-engine start --hold` | **What Desktop uses.** Starts the engine in its default mode if it is not running, and ends when the socket is ready, with exit code 0. Without `engine_hold` within 60 seconds the engine stops |
| `playdown-engine start` | For a person at a terminal. The same, but in Engine mode |
| `playdown-engine start --demo` | The demo mode. In development builds only. With `--hold` it also ends with the Desktop that holds it |
| `playdown-engine start --demo --scenario <name>` | The demo mode in trouble (below) |
| `playdown-engine logs --lines <n>` | The last lines of the log, read from the file. Works while the engine is not running |
| `playdown-engine status --json` | `{running, pid, version, sock, mode}`; `mode`: `default`, `engine`, `demo` |
| `playdown-engine stop` | Stops cleanly |
| `playdown-engine mode [on [--login] \| off]` | Engine mode and start at login (on Linux: with the computer), as `engine_mode` does it; `off` ends both. Without a word: says what they are |
| `playdown-engine remote [on \| off \| https on \| https off]` | The settings `remoteAccess` and `remoteHttps`, and how that went |
| `playdown-engine pair` | Opens pairing, shows the codes, and asks at the terminal who may come in. Ends with the first device |
| `playdown-engine devices [revoke <id> \| rename <id> <name> \| access <id> full\|view]` | The paired devices |
| `playdown-engine update [--check]` | On Linux: puts the newest engine in the place of this program. One that runs makes way when nobody uses it, and goes on otherwise. With `--check`, on a Mac too: only says whether there is a newer one |
| `playdown-engine --version` | The version, and the `build` in brackets: `playdown-engine 0.3.0 (4f1c09ab52de)` |

**An engine of before an update** goes on with its sessions. `start` replaces it with the program that `start` is of once no session is open in it and no Desktop holds it. It runs as before: in Engine mode if it was. Until then Desktop talks to the old one, and can tell by `hello.engine.build`.

`start` does not change the mode of an engine that runs already; `playdown-engine mode on` and `engine_mode` do. An engine that a person started with `start` stays in Engine mode until it is stopped, whatever `keep` says. `engine/README.md` says which of these are there today.

| Variable | Meaning |
|---|---|
| `PLAYDOWN_ENGINE_BIN` | The program Desktop starts. Otherwise the one inside Playdown.app |
| `PLAYDOWN_ENGINE_HOME` | The folder of its data; the socket is `<folder>/engine.sock` |

| Used by | Folder | Port |
|---|---|---|
| Demo mode | `~/.playdown-demo/` | None |
| An engine before version 2.0.0: beside the Tauri version | `~/.playdown-next/` | 7424 |
| From version 2.0.0 on: in the place of the Tauri version | `~/.playdown/engine/` | 7423 |

- **The version alone decides.** Desktop does not have to know the folder: without `PLAYDOWN_ENGINE_HOME`, `status --json` says in `sock` where the socket is, also while no engine runs.
- **What the Tauri version knew** is taken over once, when an engine starts in `~/.playdown/engine/` for the first time: `agentCommand`, `agentFolders`, `meterProviders`, `shellIntegration`, `remoteAccess`, `remoteHttps`, the Telegram bot, the paired devices, the bookmarks of the Web tab, and where skills came from. Its files stay as they are. Theme, layout, shortcuts and annotations are Desktop's to take over, from `~/Library/Application Support/id.alamsyah.playdown/`.
- With `--view-only` in the arguments of its companion, the devices are taken over as ones that may only look, and the Telegram bot is not.

**The demo mode** has made-up projects, terminals and chats. It does not run `claude`, reads none of the person's files and opens no port. It is held against the same examples as the engine, so what Desktop is built on is what is checked.

- **For a real shell**, `vim` or text from an input method there is the engine itself: `start` or `start --hold`, without `--demo`. `PLAYDOWN_ENGINE_HOME` keeps it apart from another one.
- **`--scenario`** plays one difficulty, the same way every time: it begins with nothing from an earlier run, and leaves the demo without a scenario as it was. `engine/scenario-*.txt` has what a client sees.

  | Name | What happens |
  |---|---|
  | `drop` | Every connection breaks after 8 seconds, without a goodbye |
  | `crash` | The engine is killed in the middle of the first turn that a client starts |
  | `slow` | Whatever a client asks takes 1.5 seconds longer |
  | `busy` | Sessions are at work: `engine_quit` is answered with `busy`, and `ui_send` is refused as `busy` |
  | `few-caps` | `caps` is only `engine`, `hold` and `settings` |
  | `empty` | No project, no session |
  | `long` | One more chat, of 3,000 turns |
  | `lost` | The engine crashed before: no session is open, and `sessions_lost` has them |
  | `group`, `view` | A Master with one Member that is online; with `view` it lets its Master only look |
  | `member`, `master-off` | A Member of `Mac mini`; with `master-off` that one is not there |
  | `removed` | A Member that its Master takes out, 3 seconds after a client connected |

**When the engine does not start,** Desktop runs `playdown-engine logs --lines <n>`. It does not read the file itself, whose place may change.

**Holding the engine.** Once connected, Desktop sends `engine_hold`:

- It leaves with `engine_quit`: the default mode stops, Engine mode goes on.
- The holder's connection breaks without a goodbye: Desktop is taken to have crashed. The default mode waits 60 seconds, then stops.
- When several hold it, the last goodbye counts.
- `keep` is a setting: once it is on, `start --hold` starts in Engine mode too. Switched off while nobody holds the engine, the 60 seconds begin.
- Every end on purpose is said first, with the event `engine` (K6.4).

## K8. Checking it

`contract/` has conversations (`→` sent, `←` answered) and one program that holds an engine against them, `check.py`. It is run against:

| What | Why |
|---|---|
| `playdown-remote` 0.12.1 with `engine/tests/fake_bridge.py` | That the examples are right: this is what is released |
| The demo mode | That Desktop is built on the right behaviour |
| `playdown-engine` | That going from the demo to the engine changes nothing |

- The examples of K3 to K5 are **recorded**, not written from memory: connections, pairing and HTTP from `playdown-remote` 0.12.1, chats and `rpc` from Playdown v0.41.1. Only made-up projects are recorded, as this repository is public.
- They are **frozen** in `contract/frozen/`. The check refuses a change to one.
- On a connection without `engine=1` the fields have to be **exactly the same**. One more is a failure.
- What is in a chat depends on what Claude says, so `frozen/chat/` has both: the lines of Claude Code and the chat that comes of them. The engine's tests play them. Any other chat has to have the same fields as those.
- The examples of K6 and K7 are written by hand (`engine/`, `socket/`), as there is nothing yet to record. The demo mode and the engine both have to pass them.
- What changes with every run (IDs, times, `h`, versions) is held against its shape, not its value.
- An example that a program cannot have is left out, and said so.
- Besides this, the real app 1.2.1 and the real browser page are tried with the engine at every joint point.

How to run it, and how to read and write an example: [`README.md`](README.md).

## K9. Changing it

1. Only by adding. Nothing is removed and nothing changes its meaning.
2. One change has all of it: this text, the examples, and the answers of the demo mode.
3. Whoever works on Desktop and whoever works on the engine both agree before it goes in.
4. K3 to K5 are not changed. The only exception is a decision of the repository's owner, since the phone app and the browser page that people have are affected.
5. Desktop may ask for a new command at any time, with its examples in `contract/`. The engine follows.
