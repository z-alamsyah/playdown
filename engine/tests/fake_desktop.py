"""What only Playdown Desktop asks a Playdown for (contract/CONTRACT.md, K6),
answered by the fake one. `fake_bridge.py` reads this file from beside itself
when FAKE_DESKTOP=1, as the engine's demo mode has it.

Everything is made up and stays in memory, but for a few files in FAKE_DIR that
can be looked at. Nothing is installed, fetched or started, whatever a command is
called. Who may ask was settled by the engine before a command comes here.
"""
import asyncio, base64, copy, json, os, re, struct, time, traceback, zlib

import __main__ as fake
from __main__ import CHATS, DIR, ORDER, ROOTS, SESS, SINCE, TERMS, RpcError

COMMANDS = {}
BAD = "bad arguments"
MISSING = object()


def command(then=None):
    """`then` is awaited once the answer is out: what the command changed comes
    to everyone as an event, and to who asked after the answer."""
    def add(f):
        COMMANDS[f.__name__] = (f, then)
        return f
    return add


async def answer(conn, m):
    f, then = COMMANDS[m["cmd"]]
    a = m.get("args") or {}
    print("DESKTOP", m["cmd"], fake.dumps(a)[:200], flush=True)
    try:
        if not isinstance(a, dict):
            raise RpcError(BAD)
        res = {"ok": True, "result": await f(a)}
    except RpcError as e:
        res = {"ok": False, "error": str(e)}
    except Exception:
        traceback.print_exc()
        res = {"ok": False, "error": f"the demo went wrong in {m['cmd']}: see fake.log"}
    conn.send({"ev": "rpc_result", "rid": m.get("rid"), "cid": m.get("cid"), **res})
    if then and res["ok"]:
        await then()
    try:
        await conn.w.drain()
    except Exception:
        pass


def arg(a, key, kind, default=MISSING):
    """An argument of that kind. One that is missing or null takes `default`."""
    v = a.get(key)
    if v is None:
        if default is MISSING:
            raise RpcError(BAD)
        return default
    if not isinstance(v, kind) or (kind is int and isinstance(v, bool)):
        raise RpcError(BAD)
    return v


def number(a, key):
    v = arg(a, key, int, 0)
    if v < 0:
        raise RpcError(BAD)
    return v


def texts(a, key):
    v = arg(a, key, list)
    if not all(isinstance(x, str) for x in v):
        raise RpcError(BAD)
    return v


def own(path):
    """In the demo's own folder?"""
    return (os.path.realpath(path) + os.sep).startswith(os.path.realpath(DIR) + os.sep)


def must_be_own(path):
    if not own(path):
        raise RpcError(fake.NOT_OWN)
    return path


def put_file(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8") as f:
        f.write(text)


def setting(key, default):
    """A setting that the engine keeps, in the folder around this one."""
    try:
        with open(os.path.join(DIR, "..", "settings.json"), encoding="utf-8") as f:
            return json.load(f).get(key, default)
    except (OSError, ValueError):
        return default


class Job:
    """What takes a while: one at a time, and it can be stopped."""
    def __init__(self):
        self.stopped, self.began = None, 0.0

    async def run(self, seconds):
        if self.stopped:
            raise RpcError("already running")
        self.stopped, self.began = asyncio.Event(), time.time()
        try:
            await asyncio.wait_for(self.stopped.wait(), seconds)
        except asyncio.TimeoutError:
            return
        finally:
            self.stopped = None
        raise RpcError("stopped")

    def stop(self):
        if self.stopped:
            self.stopped.set()

    def running(self):
        return self.stopped is not None


# ---- sessions --------------------------------------------------------------------

def session(a, key="id"):
    sid = arg(a, key, str)
    row = next((r for r in fake.all_sessions() if r["id"] == sid), None)
    if row is None:
        raise RpcError("no such session")
    return row


def keep_order(change):
    """The tabs as they are, and `change` for what comes or goes."""
    ids = [r["id"] for r in fake.all_sessions()]
    change(ids)
    ORDER[:] = ids


def new_terminal(ws, screen, **more):
    sid = fake.new_id("t")
    n = sum(1 for x in SESS if x["ws"] == ws) + 1
    SESS.append({"id": sid, "label": f"Terminal {n}", "status": "idle", "ws": ws, **more})
    TERMS[sid] = fake.Term(sid, screen.format(id=sid).encode())
    return sid


async def end_terminal(sid):
    SESS[:] = [x for x in SESS if x["id"] != sid]
    term = TERMS.pop(sid, None)
    if term and term.tail:
        term.tail.cancel()
    await fake.term_owner(sid, None)


def end_chat(sid):
    CHATS.pop(sid, None)
    for conn in fake.CONNS:
        conn.watching.discard(sid)


@command(then=fake.lists_changed)
async def term_open(a):
    ws, agent = arg(a, "ws", str, next(iter(ROOTS), None)), arg(a, "agent", bool, False)
    if ws not in ROOTS:
        raise RpcError("no such workspace")
    cwd = arg(a, "cwd", str, None) or ROOTS[ws]
    if not os.path.isabs(cwd) or not os.path.isdir(cwd):
        raise RpcError("no such folder")
    must_be_own(cwd)
    if agent:
        sid = new_terminal(ws, "claude (agent terminal {id})\r\n> ", title="claude", agent=True)
    else:
        sid = new_terminal(ws, "new terminal {id}\r\n$ ")
    FOLDERS[sid] = cwd
    await asyncio.sleep(0.3)  # a moment, like a real tab
    return {"id": sid}


@command(then=fake.lists_changed)
async def session_move(a):
    row, at = session(a), arg(a, "position", int)
    if at < 0:
        raise RpcError(BAD)
    rows = fake.all_sessions()
    beside = [r["id"] for r in rows if r["ws"] == row["ws"] and r["id"] != row["id"]]
    beside.insert(at, row["id"])
    # The places of this workspace in the list stay; who has them changes.
    left = iter(beside)
    ORDER[:] = [next(left) if r["ws"] == row["ws"] else r["id"] for r in rows]


@command(then=fake.lists_changed)
async def workspace_close(a):
    ws = a.get("ws")
    if not isinstance(ws, str) or ws not in ROOTS:
        raise RpcError("no such workspace")
    for row in [x for x in SESS if x["ws"] == ws]:
        await end_terminal(row["id"])
    for chat in [c for c in CHATS.values() if c.ws == ws]:
        end_chat(chat.id)
    del ROOTS[ws]


# ---- chats (group `chat`) --------------------------------------------------------

AT_WORK = "Claude is working"
# The conversation in an agent terminal, when it was a chat before.
TALKS = {}


def claude_in(row):
    """The Claude session in a terminal, or None."""
    if not row.get("agent"):
        return None
    return TALKS.get(row["id"]) or f"5e55{row['id']}-0000-4000-8000-000000000000"


@command()
async def term_claude(a):
    row = session(a)
    sid = claude_in(row)
    return sid and {"session_id": sid, "cwd": folder_of(row), "busy": row["status"] in ("working", "blocked")}


@command(then=fake.lists_changed)
async def term_claude_take(a):
    row = session(a)
    if claude_in(row) is None:
        raise RpcError("no Claude session in this terminal")
    if row["status"] in ("working", "blocked"):
        raise RpcError(AT_WORK)
    await asyncio.sleep(1)  # Claude Code takes a moment to end
    row, cid = session(a), fake.new_id("c")
    keep_order(lambda ids: ids.__setitem__(ids.index(row["id"]), cid))
    title = row.get("custom") or "Chat from a terminal"
    CHATS[cid] = fake.Chat(cid, title, claude_in(row), row["ws"], 6)
    await end_terminal(row["id"])
    return {"id": cid}


@command(then=fake.lists_changed)
async def chat_as_terminal(a):
    row = session(a)
    chat = CHATS.get(row["id"])
    if chat is None:
        raise RpcError("not a chat")
    if chat.busy or chat.pending:
        raise RpcError(AT_WORK)
    screen = f"opencode --session {chat.sid}" if who(chat) else f"claude --resume {chat.sid}"
    tid = new_terminal(chat.ws, f"{screen}\r\n> ", title=chat.custom or chat.title, agent=not who(chat))
    if not who(chat):
        TALKS[tid] = chat.sid
    keep_order(lambda ids: (ids.remove(tid), ids.__setitem__(ids.index(chat.id), tid)))
    end_chat(chat.id)
    return {"id": tid}


@command(then=fake.lists_changed)
async def session_fork(a):
    of, k = arg(a, "id", str), arg(a, "k", str, None)
    chat = CHATS.get(of) or next((c for c in CHATS.values() if c.sid == of), None)
    if chat is None:
        if any(x["id"] == of for x in SESS):
            raise RpcError("not a chat")
        past = next((r for w in ROOTS.items() for r in fake.history_rows(w[1]) if r["id"] == of), None)
        if past is None:
            raise RpcError("no such session")
        ws = next(ws for ws, root in ROOTS.items() if past in fake.history_rows(root))
        chat = fake.Chat("past", past["t"], of, ws, 6)
    if who(chat):
        raise RpcError("this agent cannot fork")
    at = len(chat.turns)
    if k is not None:
        at = next((i for i, t in enumerate(chat.turns) if t["k"] == k and "u" in t), None)
        if at is None:
            raise RpcError("no such message")
    await asyncio.sleep(0.5)
    cid = fake.new_id("c")
    new = fake.Chat(cid, f"Fork: {chat.custom or chat.title}", f"00000000-0000-4000-8000-{int(cid[1:]):012d}", chat.ws, 0)
    new.turns = [dict(t) for t in chat.turns[:at]]
    new.next_key = len(new.turns)
    if chat.id in CHATS:
        keep_order(lambda ids: ids.insert(ids.index(chat.id) + 1, cid))
    CHATS[cid] = new
    return {"id": cid}


def given(a, key, known):
    """What a chat starts with: one of those that its `meta` offers."""
    v = arg(a, key, str, None)
    if v is not None and v not in known:
        raise RpcError(BAD)
    return v


# ---- other agents than Claude Code (group `agents`) ------------------------------

SPEAKERS = [{"id": "claude", "name": "Claude", "found": True, "version": "2.1.92"},
            {"id": "opencode", "name": "OpenCode", "found": True, "version": "1.4.3"}]
# Title, minutes ago. Two at a time, so that there is a second page.
OTHER_PAST = [("Find the slow query", 25), ("Rename the cart module", 180), ("Why does the build fail?", 1500)]


class OtherChat(fake.Chat):
    """One with OpenCode: what it offers is its own, and it has no forks."""
    def __init__(self, *args):
        super().__init__(*args)
        self.mode, self.model, self.ultra_ok = "build", "zai/glm", False

    def meta(self):
        models = [("zai/glm", "GLM", "Z.AI"), ("local/qwen", "Qwen", "Local")]
        return {**super().meta(), "fork": False, "modelName": dict((v, t) for v, t, _ in models).get(self.model, self.model),
                "models": [{"v": v, "t": t, "s": s, "e": False} for v, t, s in models],
                "levels": [["high", "High"], ["max", "Max"]],
                "modes": [["build", "Build", "Works on the project", False], ["plan", "Plan", "Only reads", False]]}

    def session(self):
        return {**super().session(), "label": "OpenCode"}


def agent_of(a):
    agent = next((x for x in SPEAKERS if x["id"] == arg(a, "agent", str, "claude")), None)
    if agent is None:
        raise RpcError("no such agent")
    return agent


def who(chat):
    """`None`: Claude Code, of which nothing is said."""
    return {"id": "opencode", "name": "OpenCode"} if isinstance(chat, OtherChat) else None


@command()
async def agents_list(a):
    await asyncio.sleep(0.3)  # each is asked for its version
    return SPEAKERS


@command()
async def chat_past(a):
    if agent_of(a)["id"] == "claude":
        raise RpcError(BAD)
    ws = arg(a, "ws", str, next(iter(ROOTS), None))
    if ws not in ROOTS:
        raise RpcError("no such workspace")
    cwd = arg(a, "cwd", str, None) or ROOTS[ws]
    if not os.path.isabs(cwd) or not os.path.isdir(cwd):
        raise RpcError("no such folder")
    at = int(arg(a, "cursor", str, "0"))
    await asyncio.sleep(0.5)  # it starts for this
    items = [{"id": f"ses_demo{at + n}", "title": title, "at": fake.now_ms() - ago * 60_000, "cwd": cwd}
             for n, (title, ago) in enumerate(OTHER_PAST[at:at + 2])]
    return {"items": items, **({"next": str(at + 2)} if at + 2 < len(OTHER_PAST) else {})}


@command(then=fake.lists_changed)
async def chat_open(a):
    agent = agent_of(a)["id"]
    ws, resume, title = arg(a, "ws", str, next(iter(ROOTS), None)), arg(a, "resume", str, None), arg(a, "title", str, None)
    if ws not in ROOTS:
        raise RpcError("no such workspace")
    cwd = arg(a, "cwd", str, None) or ROOTS[ws]
    if not os.path.isabs(cwd) or not os.path.isdir(cwd):
        raise RpcError("no such folder")
    must_be_own(cwd)
    made = fake.Chat if agent == "claude" else OtherChat
    offers = made("none", "", "", ws, 0).meta()
    model, mode = given(a, "model", [m["v"] for m in offers["models"]]), given(a, "mode", [m[0] for m in offers["modes"]])
    effort = given(a, "effort", [x[0] for x in offers["levels"]])
    count = 0
    if resume is not None:
        there = next((c for c in CHATS.values() if c.sid == resume), None)
        if there:
            return {"id": there.id}
        if agent != "claude" and resume.startswith("ses_demo"):
            count, title = 4, title or OTHER_PAST[int(resume[8:]) % len(OTHER_PAST)][0]
    if resume is not None and agent == "claude":
        past = next((r for root in ROOTS.values() for r in fake.history_rows(root) if r["id"] == resume), None)
        if past is None:
            raise RpcError("no such session")
        title, count = title or past["t"], 6
    await asyncio.sleep(0.5)  # the agent takes a moment to start
    cid = fake.new_id("c")
    sid = f"00000000-0000-4000-8000-{int(cid[1:]):012d}" if agent == "claude" else f"ses_new{cid}"
    chat = made(cid, title or "New chat", resume or sid, ws, count)
    chat.mode, chat.model, chat.effort = mode or chat.mode, model or chat.model, effort
    CHATS[cid], FOLDERS[cid] = chat, cwd
    return {"id": cid}


# A message that waits for the end of the turn, by chat.
QUEUED, send_now = {}, fake.on_send


async def on_send(conn, m):
    chat = CHATS.get(m.get("id"))
    text = m.get("text").strip() if isinstance(m.get("text"), str) else ""
    if chat is None or not text or not (chat.busy or chat.pending):
        await send_now(conn, m)
    elif m.get("queue") is not True:
        await fake.ack(chat.id, m.get("cid"), "busy")
    elif chat.id in QUEUED:
        await fake.ack(chat.id, m.get("cid"), "queued")
    else:
        QUEUED[chat.id] = {**m, "text": text}


fake.on_send = on_send


async def send_queued():
    for id, m in list(QUEUED.items()):
        chat = CHATS.get(id)
        if chat is None:
            del QUEUED[id]
        elif not (chat.busy or chat.pending) and chat.done:  # not when it was stopped
            del QUEUED[id]
            asyncio.ensure_future(send_now(None, m))


def queued(id):
    """What waits, as it is told."""
    m = QUEUED[id]
    return {"text": m["text"], **({"cid": m["cid"]} if m.get("cid") else {})}


@command()
async def chat_unqueue(a):
    row = session(a)
    if row["id"] not in CHATS:
        raise RpcError("not a chat")
    if row["id"] not in QUEUED:
        raise RpcError("no message waits")
    back = queued(row["id"])
    del QUEUED[row["id"]]
    return back


@command()
async def claude_status(a):
    await asyncio.sleep(0.3)  # Claude Code is asked
    return {"found": True, "version": "2.1.92", "signed_in": True, "plan": fake.provider()["plan"]}


@command()
async def list_skills(a):
    scopes = [(USER, "user")] + ([(scope(a), "project")] if a.get("root") else [])
    out = []
    for at, name in scopes:
        for s in at.state["skills"]:
            where = f"plugin:{s['plugin']}" if s["plugin"] else name
            out.append({"kind": "skill", "name": s["name"], "description": s["about"], "path": f"{at.skill_dir(s)}/SKILL.md", "scope": where})
    for s in SUBAGENTS:
        out.append({"kind": "agent", "name": s["name"], "description": s["about"], "path": f"{DIR}/.claude/agents/{s['name']}.md", "scope": "user"})
    out.append({"kind": "command", "name": "changelog", "description": "Write the changelog of a release",
                "path": f"{DIR}/.claude/commands/changelog.md", "scope": "user"})
    return out


# ---- texts in full (group `row`) -------------------------------------------------

PIECE = 64 * 1024
KIDS_SENT = 30   # of a subagent's rows, with the turn
KIDS_AT_ONCE = 100
# (key of the turn, path of the row, part) -> the text before it was cut, and
# (key of the turn, path of the row) -> all rows of a subagent.
WHOLE, ALL_KIDS = {}, {}


def cut(turn, path, row, part, text, most):
    """Put `text` into the row as every client gets it: cut, with a dot-dot-dot."""
    WHOLE[turn["k"], tuple(path), part] = text
    now = text() if callable(text) else text
    row[part] = now[:most] + "\u2026" if len(now) > most else now


def row_at(a):
    chat = CHATS.get(arg(a, "id", str))
    if chat is None:
        raise RpcError("no such session")
    ix, path = arg(a, "ix", int), arg(a, "path", list)
    if not all(isinstance(p, int) and not isinstance(p, bool) and p >= 0 for p in path):
        raise RpcError(BAD)
    if not 0 <= ix < len(chat.turns):
        raise RpcError("no such row")
    turn = chat.turns[ix]
    row, rows = turn, turn.get("rows", [])
    for depth, place in enumerate(path):
        if place >= len(rows):
            raise RpcError("no such row")
        row = rows[place]
        rows = ALL_KIDS.get((turn["k"], tuple(path[:depth + 1])), row.get("kids", []))
    return turn, tuple(path), row, rows


@command()
async def ui_row(a):
    part, start = arg(a, "part", str), number(a, "from")
    turn, path, row, _ = row_at(a)
    text = WHOLE.get((turn["k"], path, part), row.get(part))
    text = text() if callable(text) else text
    if part == "diff" and isinstance(text, list):
        text = "\n".join(sign + line for sign, line in text)
    # The person's message is the turn's, everything else a row's.
    if not isinstance(text, str) or (part == "u") != (path == ()):
        raise RpcError("no such row")
    data = text.encode()
    end = min(start + PIECE, len(data))
    while end < len(data) and data[end] & 0xC0 == 0x80:
        end -= 1  # not inside a character
    try:
        piece = data[start:end].decode()
    except UnicodeDecodeError:
        raise RpcError(BAD)
    return {"text": piece, "from": start, "next": end if end < len(data) else None, "total": len(data), "partial": row.get("s") == "run"}


@command()
async def ui_kids(a):
    start = number(a, "from")
    _, _, row, rows = row_at(a)
    if "kids" not in row:
        raise RpcError("no such row")
    end = min(start + KIDS_AT_ONCE, len(rows))
    return {"rows": rows[start:end], "from": start, "next": end if end < len(rows) else None, "total": len(rows)}


def server_log():
    """What `npm run dev` has printed: a line every 5 seconds."""
    n = 60 + int(time.time() - fake.START_S) // 5
    return "".join(f"{i * 5:6d} s  GET /cart/{i % 9} 200 \u2192 {3 + i * 7 % 40} ms\n" for i in range(n))


def long_chat():
    """A chat with everything that is cut on its way to a client."""
    chat = fake.Chat("c3", "Long texts and subagents", "5b1e7c44-20d9-4f6e-8a37-c2f0b96d1e58", "main", 0)
    t0 = fake.now_ms() - 40 * 60_000

    def turn(text, *rows):
        i = len(chat.turns)
        chat.turns.append({"k": f"c3-{i}", "d": True, "ts": t0 + i * 300_000, "te": t0 + i * 300_000 + 60_000, "u": text, "rows": list(rows), "ms": 60_000})
        return chat.turns[-1]

    t = turn("", {"t": "text"})
    cut(t, [], t, "u", "Go through this list, one by one.\n" + "\n".join(f"{i}. Check rule {i} of the discounts" for i in range(1, 301)), 6000)
    cut(t, [0], t["rows"][0], "x", "## All 300 rules\n\n" + "\n".join(
        f"- **Rule {i}** holds: the caf\u00e9 discount of {i % 50} % is applied once, before tax." for i in range(1, 1201)), 8000)

    tool = lambda n, v, d, **more: {"t": "tool", "n": n, "v": v, "d": d, "s": "ok", **more}
    t = turn("Build it and show me what changes", tool("Bash", "Ran", "cargo build --release"), tool("Edit", "Edited", "src/rules.rs"),
             tool("ExitPlanMode", "Plan", "## Plan: one table for all rules"))
    cut(t, [0], t["rows"][0], "cmd", "cargo build --release \\\n" + "".join(f"  --config 'env.RULE_{i}=\"on\"' \\\n" for i in range(60)), 1200)
    cut(t, [0], t["rows"][0], "out", "".join(f"   Compiling rule_{i:04d} v1.0.{i % 20} \u2192 {i * 7 % 900} ms\n" for i in range(4000)), 2500)
    lines = [["@", "@@ -1,300 +1,300 @@"]]
    for i in range(300):
        lines += [["-", f"    rule({i}, apply_twice);"], ["+", f"    rule({i}, apply_once);"]] if i % 2 else [[" ", f"    // rule {i}"]]
    WHOLE[t["k"], (1,), "diff"] = lines
    t["rows"][1]["diff"] = lines[:60]
    cut(t, [2], t["rows"][2], "plan", "## Plan: one table for all rules\n\n" + "\n".join(f"{i}. Move rule {i} into the table" for i in range(1, 601)), 6000)

    kids = []
    for i in range(140):
        kids.append({"t": "text", "x": f"Rule {i // 2 + 1} next."} if i % 2 == 0 else tool("Read", "Read", f"src/rules/{i // 2 + 1}.rs"))
    kids[5] = tool("Bash", "Ran", "cargo test rules")
    t = turn("Have someone else look at it", tool("Agent", "Agent", "Review all rules", id="long-ag", ms=310_000))
    cut(t, [0, 5], kids[5], "out", "".join(f"test rules::rule_{i} ... ok\n" for i in range(1, 301)), 2500)
    ALL_KIDS[t["k"], (0,)] = kids
    t["rows"][0]["kids"] = kids[-KIDS_SENT:]
    cut(t, [0], t["rows"][0], "res", "All rules hold but two.\n\n" + "\n".join(f"- Rule {i}: read and tested" for i in range(1, 301)), 3000)

    t = turn("Leave the server running", tool("Bash", "Run", "npm run dev", id="long-cmd", bg="running", cmd="npm run dev"), {"t": "text", "x": "It runs on port 5173."})
    t["rows"][0]["s"] = "run"
    cut(t, [0], t["rows"][0], "out", server_log, 2500)
    chat.next_key, chat.t0 = len(chat.turns), t0
    return chat


# ---- Session Detail and the graph (groups `detail` and `usage`) ------------------

HOUR, DAY = 3600, 86400
RANGES = {"1h": (5, HOUR), "24h": (60, DAY), "7d": (600, 7 * DAY)}
MiB = 1 << 20
# Since when each session is open, in seconds, and since when it has a graph: a
# chat that was closed and opened again goes on with the one it had.
OPENED = {"t1": fake.START_S - 3 * DAY, "t2": fake.START_S - 26 * HOUR, "t3": fake.START_S - 5 * HOUR, "t4": fake.START_S - 2 * DAY}
BEGAN = {"c1": fake.START_S - 6 * DAY, "c2": fake.START_S - 30 * HOUR}
FOLDERS = {}
cleared = 0.0
# Who works with what, out of `top_processes`: the pids of the tools.
TOOLS = {"c1": [5150, 5151, 1506], "t2": [4242, 1203], "c2": [1506], "t4": [1203]}


def folder_of(row):
    return FOLDERS.get(row["id"]) or ROOTS.get(row["ws"], DIR)


def chance(*seed):
    """0 to 1, and the same for the same seed."""
    return zlib.crc32(":".join(map(str, seed)).encode()) / 2 ** 32


def was_off(t):
    """Nothing was measured then: the Mac slept at night, and the engine was off
    for a few minutes half an hour before the demo began."""
    if fake.START_S - 35 * 60 <= t < fake.START_S - 31 * 60:
        return True
    return t < fake.START_S - HOUR and 1 <= time.localtime(t).tm_hour < 6


def load(row, t):
    """(cpu, mem, the tools' part of both) at `t`. CPU in cores."""
    if row is None:
        busy = 0.6 if chance("all", t // 900) > 0.5 else 0.25
        return fake.CORES * busy * (0.8 + 0.4 * chance("all", t // 5)), int((20 + 2 * chance("mem", t // 600)) * fake.GiB), 0, 0
    sid = row["id"]
    status, since = SINCE.get(sid, ("idle", 0))
    work = status == "working" if t * 1000 >= since else chance(sid, "work", t // 900) > 0.6
    claude = bool(claude_in(row)) or sid in CHATS
    cpu, mem = (0.02, 380 * MiB) if claude else (0.0, 9 * MiB)
    if work and claude:
        cpu, mem = 0.15 + 0.35 * chance(sid, "cpu", t // 5), mem + int(90 * MiB * chance(sid, "mem", t // 60))
    tools = work and chance(sid, "tool", t // 60) > 0.35
    tool_cpu = 0.4 + 2.6 * chance(sid, "toolcpu", t // 5) if tools else 0.0
    tool_mem = int((250 + 900 * chance(sid, "toolmem", t // 60)) * MiB) if tools else 0
    return cpu + tool_cpu, mem + tool_mem, tool_cpu, tool_mem


def has_claude(row):
    if row is None:
        return False
    return not who(CHATS[row["id"]]) if row["id"] in CHATS else bool(claude_in(row))


def point(row, t, step):
    seen = [load(row, t + at) for at in range(0, step, max(5, step // 6))]
    mean = lambda i: sum(s[i] for s in seen) / len(seen)
    out = {"t": t, "cpu": round(mean(0), 3), "cpu_max": round(max(s[0] for s in seen), 3), "mem": int(mean(1)), "mem_max": max(s[1] for s in seen)}
    if has_claude(row):
        out.update({"tool_cpu": round(mean(2), 3), "tool_mem": int(mean(3))})
    return out


@command()
async def usage_history(a):
    row = session(a) if a.get("id") is not None else None
    if a.get("range") not in RANGES:
        raise RpcError(BAD)
    step, long = RANGES[a["range"]]
    now = int(time.time())
    first = max(now - long, cleared, BEGAN.get(row["id"]) or OPENED.get(row["id"], now) if row else 0)
    times = range(now - now % step - long + step, now - now % step + 1, step)
    points = [point(row, t, step) for t in times if t >= first and not was_off(t)]
    return {"step": step, "cores": fake.CORES, "ram": fake.MEM_TOTAL, "points": points}


@command()
async def usage_clear(a):
    global cleared
    cleared = time.time()


@command()
async def session_detail(a):
    row, now = session(a), int(time.time())
    chat = CHATS.get(row["id"])
    out = {"id": row["id"], "kind": "chat" if chat else "terminal", "name": row.get("custom") or row.get("title") or row["label"],
           "ws": row["ws"], "cwd": folder_of(row), "opened": chat.t0 if chat else OPENED.get(row["id"], now) * 1000,
           "status": row["status"], "since": row["since"]}
    if row["ws"] in fake.BRANCH:
        out["branch"] = fake.BRANCH[row["ws"]]
    if chat:
        m = chat.meta()
        about = {"session_id": chat.sid, "model": m["modelName"], "mode": m["mode"], "context_used": m["tok"], "context_size": m["ctx"],
                 "input": m["in"], "output": m["out"], "cost_usd": m["cost"]}
        out.update({"agent": {**about, **who(chat)}} if who(chat) else {"claude": about})
    elif claude_in(row):
        m = fake.agent_meters({"ids": [row["id"]]})[0]
        out["claude"] = {"session_id": claude_in(row), "model": m["model"], "context_used": m["context_used"], "context_size": m["context_size"],
                         "cost_usd": m["cost_usd"]}
    cpu, mem, tool_cpu, tool_mem = load(row, now - now % 5)
    out["now"] = {"cpu": round(cpu, 3), "mem": mem}
    pid = 20_000 + zlib.crc32(row["id"].encode()) % 9000
    line = lambda pid, name, cpu, mem, started: {"pid": pid, "started": started, "name": name, "app": None, "cpu": round(cpu, 3), "mem": mem, "own": False}
    top = [line(pid, "claude" if has_claude(row) else "opencode" if chat else "zsh", cpu - tool_cpu, mem - tool_mem, out["opened"] // 1000)]
    if has_claude(row):
        out["now"].update({"tool_cpu": round(tool_cpu, 3), "tool_mem": tool_mem})
    tools = [p for p in fake.PROCS if p[0] in TOOLS.get(row["id"], [])] if tool_cpu else []
    for p in tools:
        part = p[3] / sum(x[3] for x in tools)
        top.append(line(p[0], p[1], tool_cpu * part, int(tool_mem * part), fake.STARTED[p[0]]))
    out["top"] = sorted(top, key=lambda p: -p["cpu"])[:5]
    return out


# ---- keep awake (group `awake`) --------------------------------------------------

awake = {"mode": "off", "display": False, "until": None}
awake_told = None


def awake_now():
    if awake["until"] and awake["until"] <= time.time():
        awake.update(mode="off", until=None)
    working = any(r["status"] == "working" for r in fake.all_sessions())
    held = working if awake["mode"] == "agents" else awake["mode"] != "off"
    return {**awake, "held": held}


async def awake_changed():
    global awake_told
    now = awake_now()
    if now != awake_told:
        awake_told = now
        await fake.to_all({"ev": "awake", "state": now})


@command()
async def keep_awake_get(a):
    return awake_now()


@command(then=awake_changed)
async def keep_awake_set(a):
    mode, display = a.get("mode"), arg(a, "display", bool, None)
    minutes = isinstance(mode, int) and not isinstance(mode, bool) and 1 <= mode <= 24 * 60
    if not (minutes or mode in (None, "off", "agents", "until-off")) or (mode is None and display is None):
        raise RpcError(BAD)
    if mode is not None:
        awake.update(mode=mode, until=int(time.time()) + mode * 60 if minutes else None)
    if display is not None:
        awake["display"] = display
    return awake_now()


# ---- files (group `files`) and a page's own files (group `preview`) --------------

@command()
async def path_info(a):
    path, base = arg(a, "path", str).strip(), arg(a, "base", str, None)
    if path == "~" or path.startswith("~/"):
        path = DIR + path[1:]
    if not os.path.isabs(path):
        if not path or not base:
            return None
        path = os.path.join(base, path)
    path = os.path.normpath(path)
    return {"path": path, "dir": os.path.isdir(path)} if os.path.exists(path) and own(path) else None


@command()
async def copy_into(a):
    src, folder = must_be_own(arg(a, "src", str)), must_be_own(arg(a, "dir", str))
    if not os.path.isdir(folder):
        raise RpcError("no such folder")
    if not os.path.isfile(src):
        raise RpcError("no such file")
    to = fake.unique_path(folder, os.path.basename(src))
    with open(src, "rb") as f, open(to, "wb") as t:
        t.write(f.read())
    return to


PAGE_FILES = {
    "html": "text/html", "htm": "text/html", "css": "text/css", "js": "text/javascript", "mjs": "text/javascript", "json": "application/json",
    "map": "application/json", "svg": "image/svg+xml", "png": "image/png", "jpg": "image/jpeg", "jpeg": "image/jpeg", "gif": "image/gif",
    "webp": "image/webp", "avif": "image/avif", "ico": "image/x-icon", "bmp": "image/bmp", "woff": "font/woff", "woff2": "font/woff2",
    "ttf": "font/ttf", "otf": "font/otf", "txt": "text/plain", "csv": "text/plain", "md": "text/plain"}
PAGE_FILE_MOST = 10 * MiB


@command()
async def html_preview_file(a):
    page, path = must_be_own(arg(a, "page", str)), arg(a, "path", str)
    if not os.path.isfile(page) or not page.lower().endswith((".html", ".htm")):
        raise RpcError("no such page")
    folder = os.path.realpath(os.path.dirname(page))
    real = os.path.realpath(os.path.join(folder, path))
    if os.path.isabs(path) or not real.startswith(folder + os.sep):
        raise RpcError("outside the folder of the page")
    if not os.path.isfile(real):
        raise RpcError("no such file")
    mime = PAGE_FILES.get(os.path.splitext(real)[1][1:].lower())
    if mime is None:
        raise RpcError("not a file for a page")
    if os.path.getsize(real) > PAGE_FILE_MOST:
        raise RpcError("too large")
    with open(real, "rb") as f:
        return {"mime": mime, "dataBase64": base64.b64encode(f.read()).decode()}


def make_page():
    """A page with files of its own, in the last project."""
    at = f"{list(ROOTS.values())[-1]}/site"
    put_file(f"{at}/index.html", '<!doctype html>\n<html>\n<head>\n<title>Shop</title>\n<link rel="stylesheet" href="css/shop.css">\n</head>\n<body>\n'
             '<h1>Shop</h1>\n<img src="logo.svg" alt="">\n<p id="sum">...</p>\n<script src="shop.js"></script>\n</body>\n</html>\n')
    put_file(f"{at}/css/shop.css", "body { font: 16px/1.5 sans-serif; margin: 40px; }\nh1 { color: #9a3b00; }\n")
    put_file(f"{at}/shop.js", 'document.getElementById("sum").textContent = "Total: " + [12, 30].reduce((a, b) => a + b);\n')
    put_file(f"{at}/logo.svg", '<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48"><circle cx="24" cy="24" r="20" fill="#9a3b00"/></svg>\n')


# ---- the quota of accounts (group `quota`) ---------------------------------------

QUOTA_VERSION = "0.1.74"
PROVIDERS = [("claude", "Claude Code"), ("codex", "Codex"), ("cursor", "Cursor"), ("copilot", "GitHub Copilot"), ("grok", "Grok"), ("kimi", "Kimi")]
AUTH = {"claude": "found", "codex": "found", "cursor": "keychain", "copilot": "expired"}
KEYCHAIN = ("claude", "cursor", "copilot")
FOLDER_OF = {"claude": ".claude", "codex": ".codex"}
quota = {"installed": None, "granted": set()}
quota_jobs = {"install": Job(), "node": Job()}


@command()
async def quota_status(a):
    return {"version": QUOTA_VERSION, "installed": quota["installed"], "node": "24.11.0", "node_ok": True, "brew": True,
            "installing": quota_jobs["install"].running(), "node_installing": quota_jobs["node"].running(),
            "providers": [{"id": i, "name": n} for i, n in PROVIDERS]}


@command()
async def quota_install(a):
    await quota_jobs["install"].run(2)
    quota["installed"] = QUOTA_VERSION
    return QUOTA_VERSION


@command()
async def quota_install_node(a):
    await quota_jobs["node"].run(2)
    return "24.11.0"


@command()
async def quota_setup_stop(a):
    job = quota_jobs.get(arg(a, "job", str))
    if job is None:
        raise RpcError(BAD)
    job.stop()


@command()
async def quota_uninstall(a):
    quota.update(installed=None, granted=set())


def need_quota():
    if quota["installed"] is None:
        raise RpcError("quota-axi is not installed")


def accounts(pid):
    """The default account of a provider, and the folders of others."""
    return [None] + setting("agentFolders", {}).get(pid, [])


def auth_state(pid, folder):
    state = AUTH.get(pid, "none")
    return "found" if state == "keychain" and (pid, folder) in quota["granted"] else state


@command()
async def quota_auth(a):
    need_quota()
    await asyncio.sleep(0.5)
    return [{"id": p, "name": n, "state": auth_state(p, f), "folder": f} for p, n in PROVIDERS for f in accounts(p)]


def quota_window(name, label, kind, used, left_s, long_s):
    time_left = left_s / long_s
    return {"id": name, "label": label, "kind": kind, "left": round(1 - used, 3), "used": round(used, 3), "resets_at": int(time.time()) + left_s,
            "time_left": round(time_left, 3), "pace": "ahead" if used > 1 - time_left else "behind", "spend": None}


def quota_row(pid, folder):
    name, state = dict(PROVIDERS)[pid], auth_state(pid, folder)
    row = {"key": f"{pid}:{os.path.basename(folder)}" if folder else pid, "id": pid, "name": name, "plan": None, "account": None, "status": "fresh",
           "reason": None, "auth": "usable", "error": None, "refreshed_at": int(time.time()), "windows": [], "credits": None, "folder": folder,
           "not_set_up": state == "none"}
    if state != "found":
        why = {"keychain": "keychain_access_required", "expired": "login_expired"}.get(state)
        return {**row, "status": "auth_required", "reason": why, "auth": "expired_refreshable" if state == "expired" else "unusable", "refreshed_at": None}
    more = 0.15 if folder else 0.0
    row.update(plan="max" if pid == "claude" else "plus", account="work@example.com" if folder else "dev@example.com",
               windows=[quota_window("five_hour", "5 hours", "session", 0.28 + more, 2 * HOUR, 5 * HOUR),
                        quota_window("seven_day", "7 days", "weekly", 0.61 + more, 3 * DAY, 7 * DAY)])
    if pid == "codex":
        row["credits"] = "$12.40 left"
    return row


@command()
async def quota_read(a):
    need_quota()
    await asyncio.sleep(0.8)
    wanted = setting("meterProviders", [])
    return [quota_row(p, f) for p, _ in PROVIDERS if p in wanted for f in accounts(p)]


@command()
async def quota_allow_keychain(a):
    need_quota()
    pid, folder = arg(a, "provider", str), arg(a, "folder", str, None)
    if pid not in KEYCHAIN:
        raise RpcError("this provider keeps nothing in the Keychain")
    if folder not in accounts(pid):
        raise RpcError("no such account folder")
    await asyncio.sleep(1)  # the person answers macOS
    quota["granted"].add((pid, folder))
    return [quota_row(pid, folder)]


@command()
async def agent_folder_add(a):
    pid, given = arg(a, "provider", str), arg(a, "input", str).strip()
    if pid not in FOLDER_OF:
        raise RpcError("this provider has one account only")
    if given.startswith("~/"):
        path = DIR + given[1:]
    elif given.startswith("/"):
        path = given
    elif re.fullmatch(r"[A-Za-z0-9_-][A-Za-z0-9._-]{0,39}", given):
        path = os.path.join(DIR, FOLDER_OF[pid] + "-" + given)
    else:
        raise RpcError(
            "a short name (letters, digits, - and _), or the full path of a folder"
        )
    path = must_be_own(os.path.normpath(path))
    if path in (DIR, os.path.join(DIR, FOLDER_OF[pid])):
        raise RpcError("this is the default account")
    if os.path.exists(path) and not os.path.isdir(path):
        raise RpcError("not a folder")
    os.makedirs(path, exist_ok=True)
    return path


@command()
async def agent_folders_found(a):
    return {"claude": [f"{DIR}/.claude-work"], "codex": []}


@command()
async def claude_meter_connect(a):
    fake.CONNECTED["claude"] = arg(a, "on", bool)
    return [fake.provider()]


# ---- skills, rules and subagents of the agents (group `setup`) -------------------

# id, name, whether it is here, its folder, its file of rules in there
AGENTS = [("claude", "Claude Code", True, ".claude", "CLAUDE.md"), ("codex", "Codex", True, ".codex", "AGENTS.md"),
          ("opencode", "OpenCode", True, ".config/opencode", "AGENTS.md"), ("copilot", "Copilot CLI", False, ".copilot", "copilot-instructions.md"),
          ("antigravity", "Antigravity", False, ".gemini", "GEMINI.md")]
AGENT_IDS = [x[0] for x in AGENTS]
NAME_OF = {x[0]: x[1] for x in AGENTS}
SUBAGENTS = [{"name": "code-reviewer", "about": "Reads a change and says what is wrong with it", "in": ["claude"]},
             {"name": "explorer", "about": "Finds where something is in the code", "in": ["claude", "opencode"]}]
CHANGED = "changed-on-disk"


def mark(text):
    return f"{zlib.crc32(text.encode()):08x}"


def show(path):
    return "~" + path[len(DIR):] if path.startswith(DIR + "/") else path


class Scope:
    """What the person has everywhere, or what one project has."""
    def __init__(self, root):
        self.root = root
        # A skill: which agent reads which of its `texts`. A rule: which file
        # has which text. In a project every agent but Claude Code reads AGENTS.md.
        self.state = {"skills": [], "rules": [], "linked": False}

    def rule_file(self, agent):
        if self.root:
            return f"{self.root}/{'CLAUDE.md' if agent == 'claude' else 'AGENTS.md'}"
        _, _, _, folder, name = AGENTS[AGENT_IDS.index(agent)]
        return f"{DIR}/{folder}/{name}"

    def skill_dir(self, skill, agent=None, state=None):
        """Where a skill is: the main one, or the one that an agent reads."""
        base = self.root or DIR
        if skill["plugin"]:
            return f"{base}/.claude/plugins/{skill['plugin']}/skills/{skill['name']}"
        if agent is None:
            return f"{base}/.agents/skills/{skill['name']}"
        return f"{base}/{AGENTS[AGENT_IDS.index(agent)][3]}/skills/{skill['name']}"

    def reads(self, rule, agent):
        """The text of a rule that an agent gets, if any."""
        text = rule["in"].get(self.rule_file(agent))
        if text is None and agent == "claude" and self.state["linked"]:
            text = rule["in"].get(self.rule_file("codex"))
        return text

    def files(self):
        """What all this is on the disk: text, or where a link leads."""
        out = {}
        for s in self.state["skills"]:
            for i, text in enumerate(s["texts"]):
                holders = [g for g, v in s["in"].items() if v == i]
                at = self.skill_dir(s) if i == 0 else self.skill_dir(s, holders[0]) if holders else None
                if at:
                    out[f"{at}/SKILL.md"] = ("text", f"---\nname: {s['name']}\ndescription: {s['about']}\n---\n\n{text}\n")
                if i == 0 and not s["plugin"]:
                    out.update({self.skill_dir(s, g): ("link", at) for g in holders})
        for path in {self.rule_file(g) for g in AGENT_IDS}:
            rules = [f"## {r['title']}\n\n{r['in'][path]}\n" for r in self.state["rules"] if path in r["in"]]
            head = ["@AGENTS.md\n"] if self.state["linked"] and path.endswith("/CLAUDE.md") else []
            if head or rules:
                out[path] = ("text", "\n".join(head + rules))
        return out

    def write(self, before=None):
        now = self.files()
        for path in before or {}:
            if path not in now and os.path.lexists(path):
                os.remove(path)
        for path, (kind, what) in now.items():
            if kind == "text":
                put_file(path, what)
            elif not os.path.lexists(path):
                os.makedirs(os.path.dirname(path), exist_ok=True)
                os.symlink(what, path)

    # -- what the table shows

    def row(self, ident, name, about, cells, places, source=None, read_only=None, body=None):
        return {"id": ident, "name": name, "description": about, "cells": cells, "places": places, "source": source, "read_only": read_only, "body": body}

    def place(self, path, link_to=None, variant=0, line=None, of=None):
        return {"path": path, "link_to": link_to, "broken": False, "variant": variant, "line": line, "note": None, "mark": of}

    def skill_row(self, s):
        why = f"It comes with the plugin {s['plugin']}." if s["plugin"] else None
        cells = [{"state": "off" if g not in s["in"] else "differs" if s["in"][g] else "on", "via": None, "locked": why} for g in AGENT_IDS]
        places = [self.place(self.skill_dir(s))]
        for g, v in s["in"].items():
            if not s["plugin"]:
                places.append(self.place(self.skill_dir(s, g), None if v else self.skill_dir(s), v))
        source = {"kind": "plugin", "label": s["plugin"]} if s["plugin"] else {"kind": "repo", "label": s["from"]} if s["from"] else None
        return self.row(f"skill:{s['name']}", s["name"], s["about"], cells, places, source, why)

    def main_text(self, r):
        held = list(r["in"].values())
        return max(held, key=held.count)

    def rule_row(self, r):
        main, cells = self.main_text(r), []
        others = [t for t in dict.fromkeys(r["in"].values()) if t != main]
        for g in AGENT_IDS:
            text = self.reads(r, g)
            cells.append({"state": "off" if text is None else "on" if text == main else "differs", "via": None, "locked": None})
        files = self.files()
        line = lambda path: files[path][1].split("\n").index(f"## {r['title']}") + 1
        places = [self.place(p, None, 0 if t == main else 1 + others.index(t), line(p), mark(t)) for p, t in r["in"].items()]
        return self.row(f"rule:{r['title']}", r["title"], "", cells, places, None, None, main)

    def scan(self):
        notes = []
        if self.root and not self.state["linked"] and any(self.rule_file("codex") in r["in"] for r in self.state["rules"]):
            notes.append({"kind": "rules", "agent": "claude", "text": "Claude Code does not read AGENTS.md by itself.", "fix": "link_agents_md"})
        if not self.root:
            notes.append({"kind": "skills", "agent": "opencode", "text": "OpenCode also reads the skills of Claude Code.", "fix": None})
        subagents = [] if self.root else [
            self.row(f"subagent:{s['name']}", s["name"], s["about"],
                     [{"state": "on" if g in s["in"] else "off", "via": None, "locked": None} for g in AGENT_IDS],
                     [self.place(f"{DIR}/{AGENTS[AGENT_IDS.index(g)][3]}/agents/{s['name']}.md") for g in s["in"]],
                     None, "Subagents are only shown.", f"You are the {s['name']}.") for s in SUBAGENTS]
        extras = [] if self.root else [{"kind": "rules", "agent": "claude", "text": "Rules that a project adds", "path": f"{DIR}/.claude/rules"}]
        return {"supported": True, "sandbox": None, "home": DIR, "root": self.root,
                "agents": [{"id": i, "name": n, "present": there, "dir": f"{DIR}/{folder}", "rules_locked": None} for i, n, there, folder, _ in AGENTS],
                "skills": [self.skill_row(s) for s in self.state["skills"]], "rules": [self.rule_row(r) for r in self.state["rules"]],
                "subagents": subagents, "notes": notes, "extras": extras}

    # -- changes

    def readers(self, what, name):
        if what == "skills":
            return {g for s in self.state["skills"] if s["name"] == name for g in s["in"]}
        return {g for r in self.state["rules"] if r["title"] == name for g in AGENT_IDS if self.reads(r, g) is not None}

    def plan(self, intent):
        """What a change would do: the plan, and the scope as it would be."""
        do = intent.get("do") if isinstance(intent, dict) else None
        if do not in CHANGES:
            raise RpcError(BAD)
        new = Scope(self.root)
        new.state = copy.deepcopy(self.state)
        what, name = CHANGES[do](new, intent)
        new.state["rules"] = [r for r in new.state["rules"] if r["in"]]
        old_files, files = self.files(), new.files()
        before, after = self.readers(what, name), new.readers(what, name)
        steps, writes, trash = [], [], False
        for path in sorted(set(old_files) | set(files)):
            was, now = old_files.get(path), files.get(path)
            if was == now:
                continue
            if now and now[0] == "link":
                steps.append(f"Add a link at {show(path)} to {show(now[1])}")
            elif was and was[0] == "link":
                steps.append(f"Remove the link {show(path)}")
            elif now is None:
                trash = True
                steps.append(f"Move {show(os.path.dirname(path) if path.endswith('SKILL.md') else path)} to the Trash")
            else:
                writes.append(path)
                steps.append(f"{show(path)}{'' if was else ' (new)'}: change \"{name}\"")
        names = lambda ids: [NAME_OF[g] for g in AGENT_IDS if g in ids]
        clicked = intent.get("agent")
        return {"steps": steps, "after": names(after), "lost": names(before - after), "warnings": [], "blocked": None, "destructive": trash,
                "simple": not trash and len(steps) == 1 and before ^ after == {clicked}, "ok": "Move to Trash" if trash else "Continue",
                "writes": writes, "token": mark(fake.dumps([self.state, intent]))}, new

    def apply(self, intent, token):
        plan, new = self.plan(intent)
        if plan["token"] != token:
            raise RpcError(CHANGED)
        before = self.files()
        if plan["writes"]:
            now = max(int(time.time() * 1000), BACKUPS[0]["when"] + 1 if BACKUPS else 0)
            BACKUPS.insert(0, {"id": str(now), "when": now, "what": "; ".join(s for s in plan["steps"] if ": change" in s),
                               "files": plan["writes"], "scope": self, "state": copy.deepcopy(self.state)})
        self.state = new.state
        self.write(before)
        return {"scan": self.scan(), "message": "Done. Some agents only notice in a new session.", "touched": plan["writes"]}

    def restore(self, backup):
        """Everything as it was then: more than the engine does, which only knows the files."""
        at, before = backup["scope"], backup["scope"].files()
        if at.state == backup["state"]:
            raise RpcError("Those files are as they were then.")
        at.state = copy.deepcopy(backup["state"])
        at.write(before)
        files = at.files()
        return {"scan": self.scan(), "message": f"Restored {', '.join(show(f) for f in backup['files'])}.",
                "touched": [f for f in backup["files"] if f in files]}

    def skill(self, name):
        found = next((s for s in self.state["skills"] if s["name"] == name), None)
        if found is None:
            raise RpcError("That skill is not there any more.")
        if found["plugin"]:
            raise RpcError(f"It comes with the plugin {found['plugin']}.")
        return found

    def rule(self, title):
        found = next((r for r in self.state["rules"] if r["title"] == title), None)
        if found is None:
            raise RpcError("That rule is not there any more.")
        return found

    def text_of(self, rule, of):
        text = next((t for t in rule["in"].values() if mark(t) == of), None)
        if text is None:
            raise RpcError("That text is not there any more.")
        return text


def an_agent(i, key="agent"):
    if i.get(key) not in AGENT_IDS:
        raise RpcError("No such agent.")
    return i[key]


def skill_set(at, i):
    s, g = at.skill(arg(i, "name", str)), an_agent(i)
    if arg(i, "on", bool):
        s["in"].setdefault(g, 0)
    else:
        s["in"].pop(g, None)
    return "skills", s["name"]


def skill_keep(at, i):
    s, keep = at.skill(arg(i, "name", str)), arg(i, "keep", int)
    if not 0 <= keep < len(s["texts"]):
        raise RpcError("That copy is not there any more.")
    s["texts"], s["in"] = [s["texts"][keep]], {g: 0 for g in s["in"]}
    return "skills", s["name"]


def skill_delete(at, i):
    s = at.skill(arg(i, "name", str))
    at.state["skills"].remove(s)
    return "skills", s["name"]


def skill_adopt(at, i):
    s = next((s for s in at.state["skills"] if f"skill:{s['name']}" == i.get("row") and s["plugin"]), None)
    if s is None:
        raise RpcError("That skill is not there any more.")
    s.update(plugin=None)
    s["in"] = {g: 0 for g in AGENT_IDS[:3]}
    return "skills", s["name"]


def rule_set(at, i):
    r, g = at.rule(arg(i, "title", str)), an_agent(i)
    of = arg(i, "text", str, None)
    if arg(i, "on", bool):
        r["in"][at.rule_file(g)] = at.text_of(r, of) if of else at.main_text(r)
    else:
        r["in"].pop(at.rule_file(g), None)
    return "rules", r["title"]


def rule_keep(at, i):
    r = at.rule(arg(i, "title", str))
    text = at.text_of(r, arg(i, "text", str))
    r["in"] = {path: text for path in r["in"]}
    return "rules", r["title"]


def rule_put(at, i):
    title, body, agents = arg(i, "title", str).strip(), arg(i, "body", str).strip(), texts(i, "agents")
    if not title or "\n" in title or not body:
        raise RpcError(BAD)
    if not agents:
        raise RpcError("Choose at least one agent.")
    r = next((r for r in at.state["rules"] if r["title"] == title), None)
    if r is None:
        at.state["rules"].append(r := {"title": title, "in": {}})
    for g in agents:
        r["in"][at.rule_file(an_agent({"agent": g}))] = body
    return "rules", title


def rule_delete(at, i):
    r = at.rule(arg(i, "title", str))
    at.state["rules"].remove(r)
    return "rules", r["title"]


def rule_link_agents_md(at, i):
    if not at.root:
        raise RpcError("Open the project first.")
    if at.state["linked"]:
        raise RpcError("Claude Code already reads AGENTS.md here.")
    at.state["linked"] = True
    return "rules", "@AGENTS.md"


CHANGES = {f.__name__: f for f in (skill_set, skill_keep, skill_delete, skill_adopt, rule_set, rule_keep, rule_put, rule_delete, rule_link_agents_md)}


def a_skill(name, about, texts, readers, plugin=None, origin=None):
    return {"name": name, "about": about, "texts": texts, "in": readers, "plugin": plugin, "from": origin}


USER = Scope(None)
USER.state["skills"] = [
    a_skill("code-review", "Review a change before it is merged", ["Read the diff. Say what is wrong, most important first."],
            {"claude": 0, "codex": 0}, origin="example/skills"),
    a_skill("release-check", "What to look at before a release", ["Run the tests. Read the changelog.", "Run the tests twice."],
            {"claude": 0, "opencode": 1}),
    a_skill("make-slides", "Turn notes into slides", ["One idea on each slide."], {"claude": 0}, plugin="office"),
]
USER.state["rules"] = [
    {"title": "Style", "in": {USER.rule_file("claude"): "Use plain words.", USER.rule_file("codex"): "Use plain words."}},
    {"title": "Commits", "in": {USER.rule_file("claude"): "One change, one commit.", USER.rule_file("opencode"): "Small commits."}},
]
PROJECTS = {}
# What was there before each change, the newest first.
BACKUPS = []


def scope(a):
    root = arg(a, "root", str, None)
    if root is None:
        return USER
    if not os.path.isdir(must_be_own(root)):
        raise RpcError("The project folder is not there any more.")
    return PROJECTS.setdefault(root, Scope(root))


@command()
async def agentcfg_scan(a):
    return scope(a).scan()


@command()
async def agentcfg_plan(a):
    return scope(a).plan(a.get("intent"))[0]


@command()
async def agentcfg_apply(a):
    return scope(a).apply(a.get("intent"), arg(a, "token", str))


@command()
async def agentcfg_rule_diff(a):
    at = scope(a)
    rule, out = at.rule(arg(a, "title", str)), []
    for n, key in enumerate("ab", 1):
        text = at.text_of(rule, arg(a, key, str))
        out.append(f"{DIR}/.playdown/compare/{mark(rule['title'])} - {n}.md")
        put_file(out[-1], text + "\n")
    return out


@command()
async def agentcfg_backups(a):
    return [{key: b[key] for key in ("id", "when", "what", "files")} for b in BACKUPS[:50]]


@command()
async def agentcfg_restore(a):
    at, ident = scope(a), arg(a, "id", str)
    found = next((b for b in BACKUPS if b["id"] == ident), None)
    if found is None:
        raise RpcError("That backup is not there any more.")
    return at.restore(found)


fetching = Job()
# What was fetched: the folder it was fetched for, and the skills.
FETCHED = {}


@command()
async def agentcfg_repo_fetch(a):
    at, source = scope(a), arg(a, "source", str).strip()
    if "/" not in source:
        raise RpcError("Enter a repository: owner/repo, or a git address.")
    await fetching.run(2)
    if source.endswith("/empty"):
        raise RpcError("No skill was found there: no folder with a SKILL.md.")
    ident = f"{len(FETCHED) + 1:016x}"
    skills = [a_skill("code-review", "Review a change before it is merged", ["Read the diff twice."], {}, origin=source),
              a_skill("release-notes", "Write the notes of a release", ["List what changed, for people who use it."], {}, origin=source)]
    FETCHED[ident] = (at.root, skills)
    out = []
    for s in skills:
        folder = f"{DIR}/.playdown/fetched/{ident}/{s['name']}"
        text = f"---\nname: {s['name']}\ndescription: {s['about']}\n---\n\n{s['texts'][0]}\n"
        put_file(f"{folder}/SKILL.md", text)
        there = any(x["name"] == s["name"] for x in at.state["skills"])
        out.append({"name": s["name"], "description": s["about"], "dir": folder, "more": 0, "blocked": None,
                    "files": [{"path": "SKILL.md", "size": len(text), "script": False, "link": False}],
                    "installed": {"dir": at.skill_dir(s), "changed": ["SKILL.md"], "added": [], "removed": []} if there else None})
    out.append({"name": "deploy", "description": "Put a release on the servers", "dir": f"{DIR}/.playdown/fetched/{ident}/deploy", "more": 0,
                "blocked": "It is larger than 20 MB.", "files": [], "installed": None})
    return {"session": ident, "url": source if "://" in source else f"https://github.com/{source}", "commit": "3f9c2ab", "skills": out}


@command()
async def agentcfg_repo_install(a):
    at, ident, picks, replace = scope(a), arg(a, "session", str), texts(a, "picks"), arg(a, "replace", bool, False)
    if ident not in FETCHED:
        raise RpcError("That list is not there any more. Fetch again.")
    root, skills = FETCHED[ident]
    if root != at.root:
        raise RpcError("That list was fetched for another folder. Fetch again.")
    if not picks:
        raise RpcError("Nothing was chosen.")
    chosen = [s for s in skills if s["name"] in picks]
    if len(chosen) != len(set(picks)):
        raise RpcError("That skill cannot be installed.")
    there = {s["name"] for s in at.state["skills"]}
    if not replace and there & set(picks):
        raise RpcError(f"{sorted(there & set(picks))[0]} is installed already.")
    before = at.files()
    at.state["skills"] = [s for s in at.state["skills"] if s["name"] not in picks] + [{**s, "in": {g: 0 for g in AGENT_IDS[:3]}} for s in chosen]
    at.write(before)
    del FETCHED[ident]
    return {"scan": at.scan(), "message": f"Installed {', '.join(picks)}.", "touched": []}


@command()
async def agentcfg_repo_cancel(a):
    ident = arg(a, "session", str, None)
    if ident is None:
        fetching.stop()
    else:
        FETCHED.pop(ident, None)


# ---- voice input (group `voice`) and updates (group `update`) --------------------

MODEL, MODEL_BYTES, MODEL_TAKES = "ggml-large-v3-turbo-q5_0.bin", 574_041_195, 5
voice = {"cli": None, "models": []}
voice_jobs = {"install": Job(), "download": Job()}
transcribing = Job()


@command()
async def voice_status(a):
    return {**voice, "models_dir": f"{DIR}/.playdown/models", "installing": voice_jobs["install"].running(),
            "downloading": voice_jobs["download"].running(), "brew": True}


@command()
async def voice_install_cli(a):
    await voice_jobs["install"].run(2)
    voice["cli"] = "/opt/homebrew/bin/whisper-cli"
    return voice["cli"]


@command()
async def voice_download_model(a):
    await voice_jobs["download"].run(MODEL_TAKES)
    voice["models"] = [MODEL]
    return MODEL


@command()
async def voice_download_progress(a):
    job = voice_jobs["download"]
    part = min(1.0, (time.time() - job.began) / MODEL_TAKES) if job.running() else 0.0
    return {"done": int(MODEL_BYTES * part), "total": MODEL_BYTES}


@command()
async def voice_setup_stop(a):
    job = voice_jobs.get(arg(a, "job", str))
    if job is None:
        raise RpcError(BAD)
    job.stop()


@command()
async def voice_remove(a):
    what, model = arg(a, "what", str), arg(a, "model", str, MODEL)
    if what == "cli":
        voice["cli"] = None
    elif what != "model":
        raise RpcError(BAD)
    elif model not in voice["models"]:
        raise RpcError("no such model")
    else:
        voice["models"].remove(model)


def is_recording(data):
    """16 kHz, mono, 16 bits, 8 MB at most: what whisper takes."""
    if not 44 <= len(data) <= 8 * MiB or data[:4] != b"RIFF" or data[8:16] != b"WAVEfmt ":
        return False
    kind, channels, rate, _, _, bits = struct.unpack("<HHIIHH", data[20:36])
    return (kind, channels, rate, bits) == (1, 1, 16000, 16)


@command()
async def voice_transcribe(a):
    model, lang = arg(a, "model", str), arg(a, "lang", str, "auto")
    try:
        data = base64.b64decode(arg(a, "dataBase64", str), validate=True)
    except ValueError:
        raise RpcError(BAD)
    if not lang.isalpha() or not is_recording(data):
        raise RpcError("not a recording of 16 kHz, mono, 16 bits" if lang.isalpha() else BAD)
    if voice["cli"] is None:
        raise RpcError("whisper-cli is not installed")
    if model not in voice["models"]:
        raise RpcError("no such model")
    await transcribing.run(0.5)
    return "Run the tests and fix what fails." if any(data[44:]) else ""


NEWER = "9.9.9"
updating = Job()


@command()
async def app_update_check(a):
    await asyncio.sleep(0.8)
    return {"latest": NEWER, "newer": True, "way": "install"}


@command()
async def app_update_install(a):
    await updating.run(3)
    return NEWER


# ---- after a crash (group `lost`) ------------------------------------------------

# What was open when the engine ended, and whether it crashed. FAKE_LOST=1: all
# that the demo has otherwise.
lost = {"crashed": False, "sessions": []}
KEPT = {}


def lose_all():
    for row in fake.all_sessions():
        sid, chat = row["id"], CHATS.get(row["id"])
        KEPT[sid] = chat or (next(x for x in SESS if x["id"] == sid), TERMS[sid])
        talk = chat.sid if chat else claude_in(row)
        lost["sessions"].append({
            "id": sid, "kind": "chat" if chat else "terminal", "name": row.get("custom") or row.get("title") or row["label"],
            "ws": row["ws"], "cwd": folder_of(row), **({"session_id": talk} if talk else {})})
    lost["crashed"] = True
    for gone in (SESS, TERMS, CHATS):
        gone.clear()


@command()
async def sessions_lost(a):
    return lost


@command(then=fake.lists_changed)
async def sessions_reopen(a):
    ids = texts(a, "ids")
    if not set(ids) <= {s["id"] for s in lost["sessions"]}:
        raise RpcError("no such session")
    await asyncio.sleep(0.5)
    for s in lost["sessions"]:
        if s["id"] not in ids:
            continue
        if s["kind"] == "chat":
            CHATS[s["id"]] = chat = KEPT[s["id"]]
            chat.busy, chat.pending, chat.bg_on = False, [], False
        else:
            row, _ = KEPT[s["id"]]
            SESS.append({**row, "status": "idle"})
            screen = f"claude --resume {s['session_id']}\r\n> " if "session_id" in s else "$ "
            TERMS[s["id"]] = fake.Term(s["id"], screen.encode())
    lost.update(crashed=False, sessions=[])


# ---- by itself -------------------------------------------------------------------

def info(row):
    """What the list says of a session besides its row (`session_info`)."""
    chat, out = CHATS.get(row["id"]), {"ev": "session_info", "id": row["id"]}
    if chat:
        m = chat.meta()
        if who(chat):
            out["agent"] = who(chat)
        steps = [r for r in chat.turns[-1]["rows"] if r.get("s") == "run"] if chat.turns else []
        if steps and (chat.busy or chat.pending):
            out["now"] = {key: steps[-1][key] for key in ("n", "v", "d")}
        out.update({"model": m["modelName"], "context_left": round(1 - m["tok"] / m["ctx"], 3)})
        if chat.err:
            out["failed"] = True
        if chat.id in QUEUED:
            out["queued"] = queued(chat.id)
            if not (chat.busy or chat.pending or chat.done):
                out["queued"]["held"] = True
    elif claude_in(row):
        m = fake.agent_meters({"ids": [row["id"]]})[0]
        out.update({"model": m["model"], "context_left": round(1 - m["context_used"] / m["context_size"], 3)})
    return out


async def infos():
    """The engine has the last one of each session for who comes later. One that
    connects anew has none."""
    told, conns = {}, set()
    while True:
        try:
            if conns != fake.CONNS:
                told, conns = {}, set(fake.CONNS)
            await send_queued()
            for row in fake.all_sessions():
                new = info(row)
                if told.get(row["id"], {"ev": "session_info", "id": row["id"]}) != new:
                    told[row["id"]] = new
                    await fake.to_all(new)
        except Exception:
            traceback.print_exc()
        await asyncio.sleep(0.5)


async def tick():
    """Every 5 seconds: a sample of the CPU and memory of everything, and whether
    the Mac is still kept awake. The engine sends a sample on to who watches it."""
    while True:
        await asyncio.sleep(5 - time.time() % 5)
        try:
            now, rows = int(time.time()), fake.all_sessions()
            for row in rows:
                OPENED.setdefault(row["id"], now)
            for row in [None] + rows:
                of = {"id": row["id"]} if row else {}
                swap = {} if row else {"swap": 1_288_490_189}
                await fake.to_all({"ev": "usage", **of, "point": {**point(row, now - now % 5, 5), **swap}})
            await awake_changed()
        except Exception:
            traceback.print_exc()


CHATS["c3"] = long_chat()
fake.next_id["c"] = max(fake.next_id["c"], 4)
OPENED.update({c.id: c.t0 // 1000 for c in CHATS.values()})
awake_told = awake_now()
make_page()
USER.write()
if os.environ.get("FAKE_LOST") == "1":
    lose_all()
