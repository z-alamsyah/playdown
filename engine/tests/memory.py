#!/usr/bin/env python3
"""How much memory the engine takes, held against the limits it may not pass.

    cargo build --release --features demo && tests/memory.py <playdown-engine> [U1 ...]
    tests/memory.py <playdown-engine> --limit U1=1     has to fail: the gate works

Highest value of the engine's own process, release build (with the demo in it,
as only that one can be told of a made-up Tailscale); the programs in its
sessions are not counted. On macOS the kernel keeps it (what Activity Monitor
calls memory), on Linux it is read while the test runs (Pss: pages shared with
other programs are counted in part). No zombies may be left, and an engine with
nothing to do may not use more than 0.5 % of a core.

The limits are a promise (PLAN 5.1): what does not fit is made smaller, the
limit is not raised. Everything is in a temporary folder; ~/.playdown* is not
touched. Standard library only.

U10, a day of work, is in long_run.py.

U6, U7 and U12 are of the icon in the menu bar, which is built from the source in
app/desktop (Xcode's command line tools): on macOS only. It is in the menu bar
for as long as that takes, and tells nothing.
"""
import base64, concurrent.futures, ctypes, json, os, shutil, signal, socket, subprocess, sys, tempfile, threading, time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.realpath(__file__)), "..", "..", "contract"))
from check import Ws, free_port, tailscale, upgrade

MB = 1 << 20
DONE_WITHIN = 15.0      # what was asked for last may take so long, in seconds
IDLE_FOR = 5.0          # how long it is left alone to see what it does then, in seconds
IDLE_CPU = 0.5          # percent of a core


# ---- what the system says of a process ---------------------------------------

class Usage(ctypes.Structure):
    """rusage_info_v4 of macOS, as far as it is read here."""
    _fields_ = [("uuid", ctypes.c_uint8 * 16)] + [(name, ctypes.c_uint64) for name in (
        "user_time", "system_time", "pkg_idle_wkups", "interrupt_wkups", "pageins", "wired_size", "resident_size",
        "phys_footprint", "proc_start_abstime", "proc_exit_abstime", "child_user_time", "child_system_time",
        "child_pkg_idle_wkups", "child_interrupt_wkups", "child_pageins", "child_elapsed_abstime",
        "diskio_bytesread", "diskio_byteswritten", "cpu_time_qos_default", "cpu_time_qos_maintenance",
        "cpu_time_qos_background", "cpu_time_qos_utility", "cpu_time_qos_legacy", "cpu_time_qos_user_initiated",
        "cpu_time_qos_user_interactive", "billed_system_time", "serviced_system_time", "logical_writes",
        "lifetime_max_phys_footprint", "instructions", "cycles", "billed_energy", "serviced_energy",
        "interval_max_phys_footprint", "runnable_time")]


class Mac:
    def __init__(self, pid):
        self.pid, self.lib = pid, ctypes.CDLL("/usr/lib/libproc.dylib", use_errno=True)

        class Timebase(ctypes.Structure):
            _fields_ = [("numer", ctypes.c_uint32), ("denom", ctypes.c_uint32)]
        base = Timebase()
        ctypes.CDLL(None).mach_timebase_info(ctypes.byref(base))
        self.tick = base.numer / base.denom / 1e9

    def read(self):
        usage = Usage()
        if self.lib.proc_pid_rusage(self.pid, 4, ctypes.byref(usage)):
            raise OSError(ctypes.get_errno(), "the engine is gone")
        return usage

    def now(self):
        return self.read().phys_footprint

    def highest(self):
        return self.read().lifetime_max_phys_footprint

    def cpu(self):
        usage = self.read()
        return (usage.user_time + usage.system_time) * self.tick

    def close(self):
        pass


class Linux:
    """The kernel does not keep the highest Pss, so it is read all the time."""

    def __init__(self, pid):
        self.pid, self.top, self.on = pid, 0, True
        self.now()
        self.reader = threading.Thread(target=self.watch, daemon=True)
        self.reader.start()

    def watch(self):
        while self.on:
            try:
                self.now()
            except OSError:
                return
            time.sleep(0.02)

    def now(self):
        with open(f"/proc/{self.pid}/smaps_rollup", encoding="ascii") as f:
            pss = next(int(line.split()[1]) for line in f if line.startswith("Pss:")) * 1024
        self.top = max(self.top, pss)
        return pss

    def highest(self):
        self.now()
        return self.top

    def cpu(self):
        with open(f"/proc/{self.pid}/stat", encoding="utf-8") as f:
            fields = f.read().rpartition(")")[2].split()
        return (int(fields[11]) + int(fields[12])) / os.sysconf("SC_CLK_TCK")

    def close(self):
        self.on = False
        self.reader.join()


# ---- an engine ---------------------------------------------------------------

class Engine:
    """A child of this program, with nothing in its environment but what it
    needs: `start` would hand it to launchd."""

    def __init__(self, program, *how, env=None):
        self.folder = os.path.realpath(tempfile.mkdtemp(prefix="pdm.", dir="/tmp"))
        self.home, own = f"{self.folder}/home", f"{self.folder}/engine"
        os.mkdir(self.home)
        os.mkdir(own, 0o700)
        self.sock = f"{own}/engine.sock"
        self.program, self.port, tailnet = program, free_port(), f"{self.folder}/tailnet"
        os.mkdir(tailnet)
        tailscale(tailnet, self.port)
        with open(f"{tailnet}/addresses", "w", encoding="ascii") as f:
            f.write("127.0.0.1\n")
        self.env = {"HOME": self.home, "PATH": os.environ["PATH"], "PLAYDOWN_ENGINE_HOME": own, "SHELL": "/bin/sh",
                    "PLAYDOWN_ENGINE_PORT": str(self.port), "PLAYDOWN_ENGINE_TAILNET": tailnet, **(env or {})}
        # What it took before that which is measured, and the others it needs.
        self.before, self.others, self.icon = 0, [], None
        self.start(*how)

    def start(self, *how):
        self.child = subprocess.Popen([self.program, "run", *how], env=self.env, stdout=subprocess.PIPE, text=True)
        said = self.child.stdout.readline().strip()
        if said != "ready":
            raise SystemExit(f"the engine did not start: {said}")
        self.pid = self.child.pid
        self.process = (Mac if sys.platform == "darwin" else Linux)(self.pid)
        self.counted = [self.process]

    def ends(self):
        self.process.close()
        self.child.terminate()
        self.child.wait(20)
        self.child.stdout.close()

    def connect(self, path="/ws?engine=1", port=None):
        """A client that was greeted: on the socket, or over the port."""
        if port:
            sock = socket.create_connection(("127.0.0.1", port), 10)
        else:
            sock = socket.socket(socket.AF_UNIX)
            sock.settimeout(10)
            sock.connect(self.sock)
        upgrade(sock, path)
        ws = Ws(sock)
        assert json.loads(ws.recv(time.time() + 10))["ev"] == "hello"
        return ws

    def run(self, *args):
        return subprocess.run([self.program, *args], env=self.env, capture_output=True, text=True, check=True).stdout

    def children(self):
        """What it started and is still there: [(pid, state, command)]."""
        rows = subprocess.run(["ps", "-axo", "pid=,ppid=,stat=,command="], capture_output=True, text=True, check=True).stdout
        found = [row.split(None, 3) for row in rows.splitlines()]
        return [(int(r[0]), r[2], r[3] if len(r) > 3 else "") for r in found if int(r[1]) == self.pid]

    def another(self):
        self.others.append(Engine(self.program))
        return self.others[-1]

    def stop(self):
        for other in self.others:
            other.stop()
        self.ends()
        if self.icon:
            self.icon.ends()
        shutil.rmtree(self.folder)


class Icon:
    """The icon in the menu bar, as it is while the windows are closed. It ends
    with its engine. With the main.swift of the Desktop's test: it can be told to
    open its menu, and to start another one in its place."""
    built = None

    def __init__(self, engine):
        app = f"{engine.folder}/Playdown.app/Contents"
        if not Icon.built:
            Icon.built = tempfile.mkdtemp(prefix="pdm.", dir="/tmp")
            desktop = os.path.join(os.path.dirname(os.path.realpath(__file__)), "../../app/desktop")
            subprocess.run(["sh", f"{desktop}/macos/MenuBar/build.sh", Icon.built,
                            f"{desktop}/test/engine/menu_bar/main.swift"], check=True, capture_output=True)
        shutil.copytree(Icon.built, app)
        settings = f"{engine.folder}/app/settings.json"
        os.mkdir(os.path.dirname(settings))
        with open(settings, "w", encoding="ascii") as f:
            json.dump({"set.notify.ask": False, "set.notify.done": False}, f)
        self.child = subprocess.Popen([f"{app}/Helpers/PlaydownMenuBar.app/Contents/MacOS/playdown-menubar",
                                       engine.sock, settings], env=engine.env, stdin=subprocess.PIPE,
                                      stdout=subprocess.PIPE, text=True)
        self.process, engine.icon, self.name = Mac(self.child.pid), self, f"playdown-menubar {engine.sock}"
        # What it leaves in the person's own folder for such files (MenuBar.swift).
        temporary = os.confstr(65537)   # _CS_DARWIN_USER_TEMP_DIR
        self.lock = f"{temporary}playdown-menubar{engine.sock.replace('/', '-')}.lock"

    def told(self, what):
        self.child.stdin.write(what + "\n")
        self.child.stdin.flush()
        return list(iter(lambda: self.child.stdout.readline().strip(), ""))

    def all(self):
        found = subprocess.run(["pgrep", "-f", self.name], capture_output=True, text=True, check=False).stdout
        return [int(pid) for pid in found.split()]

    def hands_over(self):
        """The one that is there instead."""
        self.told("hand over")
        self.child.wait(20)
        [other] = self.all()
        return Mac(other)

    def ends(self):
        end = time.time() + 5
        try:
            while self.child.poll() is None or self.all():
                if time.time() > end:
                    for pid in self.all():
                        os.kill(pid, signal.SIGKILL)
                    self.child.wait()
                    raise SystemExit("the icon stayed after its engine")
                time.sleep(0.05)
        finally:
            self.child.stdin.close()
            self.child.stdout.close()
            if os.path.exists(self.lock):
                os.remove(self.lock)

    @staticmethod
    def forget():
        if Icon.built:
            shutil.rmtree(Icon.built)


class Client:
    """A connection to an engine that asks, and waits for the answer."""

    def __init__(self, ws):
        self.ws, self.asked, self.early = ws, 0, []

    def ask(self, cmd, node=None, **args):
        self.asked += 1
        self.say({"op": "rpc", "rid": self.asked, "cmd": cmd, "args": args}, node)
        while True:
            said = self.read()
            if said["ev"] == "rpc_result" and said["rid"] == self.asked:
                assert said["ok"], said
                return said["result"]
            self.early.append(said)

    def say(self, what, node=None):
        self.ws.send(json.dumps({**what, "node": node} if node else what).encode())

    def read(self):
        return json.loads(self.ws.recv(time.time() + 30))

    def until(self, found):
        """The first event for which `found` has something."""
        while True:
            said = self.early.pop(0) if self.early else self.read()
            got = found(said)
            if got:
                return got


# ---- the conditions (PLAN 5.1) -----------------------------------------------

def u1(engine):
    """No sessions; clients come and go."""
    many = [engine.connect() for _ in range(12)]
    for ws in many:
        ws.sock.close()
    for _ in range(300):
        ws = engine.connect()
        ws.send(b'{"op":"ping"}')
        ws.recv(time.time() + 10)
        ws.sock.close()


def u2(engine):
    """No sessions, remote access on, 12 phones that stay."""
    engine.run("remote", "on")
    if f":{engine.port}/" not in engine.run("remote", "https", "on"):
        raise SystemExit("U2: no port was opened: is it a build with --features demo?")
    desktop = Client(engine.connect())
    desktop.ask("remote_pair", open=True)
    link = for_phones(desktop)
    phones = [engine.connect(link, engine.port) for _ in range(12)]
    # Others come and go meanwhile, and the browser page is asked for.
    for _ in range(100):
        ws = engine.connect(link, engine.port)
        ws.send(b'{"op":"ping"}')
        ws.recv(time.time() + 10)
        ws.sock.close()
        with socket.create_connection(("127.0.0.1", engine.port), 10) as sock:
            sock.sendall(b"GET / HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n")
            while sock.recv(65536):
                pass
    for ws in phones:
        ws.send(b'{"op":"ping"}')
        while json.loads(ws.recv(time.time() + 10))["ev"] != "pong":
            pass
    return desktop, phones


def for_phones(desktop):
    """The address of a connection over the port. The port may still be in use
    by another program, for a moment."""
    end = time.time() + 20
    while True:
        lines = desktop.ask("remote_state")["lines"]
        urls = next(line for line in lines if line["event"] == "urls")["urls"]
        if urls or time.time() > end:
            break
        time.sleep(0.2)
    return "/ws?token=" + urls[0]["url"].partition("#t=")[2]


class Terminals(Client):
    """Terminals of one engine, as a client on this computer opens them."""

    def __init__(self, engine):
        super().__init__(engine.connect())
        folder = f"{engine.home}/work"
        os.mkdir(folder)
        self.folder = self.ask("workspace_open", path=folder)["ws"]

    def open(self):
        return self.ask("term_open", ws=self.folder)["id"]

    def type(self, term, text):
        self.say({"op": "input", "id": term, "data": base64.b64encode(text.encode()).decode()})

    def much(self, term, times, mark="END"):
        """That many times 200 KB, and then a word."""
        self.type(term, f"i=0; while [ $i -lt {times} ]; do head -c 200000 /dev/zero | tr '\\0' x; echo; i=$((i+1)); done;"
                        f" echo {mark[0]}''{mark[1:]}\r")

    def close(self, term):
        self.say({"op": "close", "id": term})


def ended(ws, terms, mark):
    """Read until each of the terminals has written this. One of another computer
    is (its ID, the terminal)."""
    left, tail = set(terms), dict.fromkeys(terms, b"")
    while left:
        said = json.loads(ws.recv(time.time() + 30))
        term = (said["node"], said.get("id")) if "node" in said else said.get("id")
        if said["ev"] in ("output", "scrollback") and term in left:
            tail[term] = tail[term][-len(mark):] + base64.b64decode(said["data"])
            if mark in tail[term]:
                left.discard(term)


def all_read(clients, terms, mark):
    all_of(lambda ws: ended(ws, terms, mark), clients)


def all_of(what, each):
    """For all of them at the same time. What goes wrong with one is raised."""
    with concurrent.futures.ThreadPoolExecutor(len(each)) as threads:
        return list(threads.map(what, each))


def u3(engine, member=None):
    """6 terminals, full, with 12 that watch, and files."""
    terminals = Terminals(engine)
    # Many that come and go first: nothing of them may stay.
    for _ in range(5):
        for term in [terminals.open() for _ in range(8)]:
            terminals.close(term)
    six = [terminals.open() for _ in range(6)]
    watch = [engine.connect() for _ in range(12)]
    for ws in watch:
        for term in six:
            ws.send(json.dumps({"op": "attach", "id": term}).encode())
    # Half of them read, and half never do, as a phone that went to sleep.
    for term in six:
        terminals.much(term, 24)
    all_read(watch[:6], six, b"END\r\n")
    # And someone new, who gets all there is of every one.
    late = engine.connect()
    for term in six:
        late.send(json.dumps({"op": "attach", "id": term}).encode())
    ended(late, six, b"END\r\n")
    asleep = files(engine, member)
    left = [child for child in engine.children()]
    assert len(left) == 6, f"six terminals, but {left}"
    return watch, late, terminals, asleep


def files(engine, member=None):
    """The largest files there and back, for several at the same time, one of whom
    does not read; and changes in a folder of many. Half of it on the `member`."""
    places = [(None, engine.home), member or (None, engine.home)]
    for home in {home for _, home in places}:
        folder = f"{home}/files"
        for n in range(500):
            os.makedirs(f"{folder}/{n % 20}/{n}")
            open(f"{folder}/{n % 20}/{n}/a.txt", "w").close()
        with open(f"{folder}/a.png", "wb") as f:
            f.write(os.urandom(25 * MB))
    text = "a line of a text that is not short\n" * (10 * MB // 35)

    def client_of(node):
        client = Client(engine.connect())
        if node:
            client.ask("nodes_watch", on=True)
            client.until(lambda e: e["ev"] == "nodes" and any(n["node"] == node and n["status"] == "online" for n in e["nodes"]))
        return client
    for node, home in places:
        asleep = client_of(node)
        asleep.say({"op": "rpc", "rid": 9, "cmd": "read_image_data_url", "args": {"path": f"{home}/files/a.png"}}, node)
        time.sleep(0.5)
        asleep.ws.sock.close()

    def work(n):
        node, home = places[n % 2]
        client, folder = client_of(node), f"{home}/files"
        client.ask("fs_watch", node, path=folder)
        client.ask("write_file", node, path=f"{folder}/{n}.txt", contents=text)
        for _ in range(3):
            assert client.ask("read_file", node, path=f"{folder}/{n}.txt") == text
            assert len(client.ask("read_image_data_url", node, path=f"{folder}/a.png")) > 33 * MB
            client.ask("list_dir_tree", node, path=folder)
            client.ask("search_in_files", node, root=folder, query="nowhere")
        client.ask("git_status", node, root=folder)
        return client
    return all_of(work, range(4))


def join(master, member):
    """`member` becomes a Member of `master`, both a `Client`. Its ID there."""
    master.ask("remote_pair", open=True)
    lines = master.ask("remote_state")["lines"]
    link = next(line for line in lines if line["event"] == "pairing")["computer"]["link"]
    member.ask("group_join", link=link)
    master.ask("group_decide", req=master.until(lambda e: (e.get("request") or {}).get("req")), approve=True)
    node = member.ask("group_state")["computers"][0]["node"]
    master.until(lambda e: any(c["node"] == node and c["status"] == "online"
                               for c in e.get("state", {}).get("computers", [])))
    return node


class Chats(Terminals):
    """Chats of one engine, that go on with long conversations."""

    def __init__(self, engine, turns, answer, many=6, agent="claude"):
        super().__init__(engine)
        # The agents are made up, and found as real ones are.
        programs = f"{engine.home}/programs"
        os.mkdir(programs)
        for name, made_up in (("claude", "claude.py"), ("opencode", "acp.py")):
            shutil.copy(os.path.join(os.path.dirname(os.path.realpath(__file__)), made_up), f"{programs}/{name}")
            os.chmod(f"{programs}/{name}", 0o755)
        with open(f"{engine.home}/.profile", "w", encoding="ascii") as f:
            f.write('export PATH="$HOME/programs:$PATH"\n')
        folder = f"{engine.home}/work"
        kept = f"{engine.home}/.claude/projects/" + "".join(c if c.isalnum() else "-" for c in folder)
        os.makedirs(kept)
        self.turns, self.ids = turns, []
        if agent != "claude":
            os.mkdir(f"{engine.home}/.opencode")
            for chat in range(many):
                with open(f"{engine.home}/.opencode/ses_{chat}.json", "w", encoding="ascii") as f:
                    json.dump({"id": f"ses_{chat}", "cwd": folder, "turns": list(of_another(folder, turns, answer))}, f)
                self.ids.append(self.ask("chat_open", ws=self.folder, agent=agent, resume=f"ses_{chat}")["id"])
            return
        for chat in range(many):
            session = f"{chat:08d}-1111-4111-8111-{chat:012d}"
            with open(f"{kept}/{session}.jsonl", "w", encoding="ascii") as f:
                for line in conversation(session, folder, turns, answer):
                    f.write(json.dumps(line) + "\n")
            self.ids.append(self.ask("chat_open", ws=self.folder, resume=session)["id"])

    def shown_by(self, engine, link, many):
        """Clients that show all of them, every other one with long texts, over the
        port or on the socket."""
        clients = [Client(engine.connect(link, engine.port) if at % 4 > 1 else engine.connect()) for at in range(many)]
        for at, client in enumerate(clients):
            if at % 2:
                client.ask("client_limits", size="long")
            for id in self.ids:
                client.say({"op": "ui_attach", "id": id, "v": 2, "have": []})
        return clients

    def all_say(self, text):
        for id in self.ids:
            self.say({"op": "ui_send", "id": id, "text": text})


def conversation(session, folder, turns, answer):
    """The lines of one: in each turn a command and what it printed, a change to a
    file, and an answer that is so long."""
    before, number = None, 0

    def line(kind, content, **more):
        nonlocal before, number
        number += 1
        id = f"{number:08d}-2222-4222-8222-{session[-12:]}"
        message = {"role": kind, "content": content, **more}
        said = {"parentUuid": before, "isSidechain": False, "type": kind, "message": message, "uuid": id,
                "timestamp": f"2026-01-04T{number // 3600 % 24:02d}:{number // 60 % 60:02d}:{number % 60:02d}.000Z",
                "cwd": folder, "sessionId": session}
        before = id
        return said

    def claude(*content):
        return line("assistant", list(content), id=f"msg_{number}", model="claude-opus-5-5",
                    usage={"input_tokens": 1000, "output_tokens": 100})

    words = "word " * (answer // 5)
    for turn in range(turns):
        run, change = f"toolu_{turn}_1", f"toolu_{turn}_2"
        yield line("user", f"question {turn}")
        yield claude({"type": "tool_use", "id": run, "name": "Bash", "input": {"command": "npm test"}})
        yield line("user", [{"type": "tool_result", "tool_use_id": run, "content": words}])
        yield claude({"type": "tool_use", "id": change, "name": "Edit", "input": {
            "file_path": f"{folder}/a.ts", "old_string": "old\n" * 200, "new_string": "new\n" * 200}})
        yield line("user", [{"type": "tool_result", "tool_use_id": change, "content": "Done"}])
        yield claude({"type": "text", "text": f"answer {turn} {words}"})


def of_another(folder, turns, answer):
    """The same as `acp.py` keeps it."""
    words = "word " * (answer // 5)
    for turn in range(turns):
        run = {"sessionUpdate": "tool_call", "toolCallId": f"call_{turn}_1", "name": "shell", "title": "npm test", "kind": "execute",
               "status": "completed", "rawInput": {"command": "npm test"}, "content": [{"type": "content", "content": {"type": "text", "text": words}}]}
        change = {"sessionUpdate": "tool_call", "toolCallId": f"call_{turn}_2", "name": "edit", "title": "a.ts", "kind": "edit",
                  "status": "completed", "rawInput": {"filePath": f"{folder}/a.ts"},
                  "content": [{"type": "diff", "path": f"{folder}/a.ts", "oldText": "old\n" * 200, "newText": "new\n" * 200}]}
        yield [f"question {turn}", f"answer {turn} {words}", run, change]


def answered(client, ids, turns):
    """Read until each of the chats has so many turns, and the last one is over."""
    left = set(ids)
    while left:
        said = client.read()
        if said["ev"] == "ui" and said["id"] in left and said.get("n") == turns and any(
                turn["ix"] == turns - 1 and turn["d"] for turn in said["turns"]):
            left.discard(said["id"])


def all_answered(clients, chats):
    all_of(lambda client: answered(client, chats.ids, chats.turns), clients)


def u4a(engine):
    """As U4, with an agent that speaks ACP."""
    return u4(engine, "opencode")


def u5a(engine):
    """As U5, with an agent that speaks ACP."""
    return u5(engine, "opencode")


def u4(engine, agent="claude"):
    """6 long chats, 12 clients that show them."""
    engine.run("remote", "on")
    desktop = Client(engine.connect())
    link = for_phones(desktop) + "&engine=1"
    chats = Chats(engine, 100, 20_000, agent=agent)
    clients = chats.shown_by(engine, link, 12)
    for text in ("write 20000", "Hello", "write 200000"):
        chats.turns += 1
        chats.all_say(text)
        all_answered(clients, chats)
    # All of them go back to where it began.
    for before in (103, 53):
        for client in clients:
            for id in chats.ids:
                client.say({"op": "ui_page", "id": id, "before": before, "n": 50})

    def pages(client):
        for _ in range(2 * len(chats.ids)):
            client.until(lambda e: e["ev"] == "ui_page")

    all_of(pages, clients)
    return desktop, chats, clients


def u5(engine, agent="claude"):
    """More than is kept, and clients that do not read."""
    engine.run("remote", "on")
    desktop = Client(engine.connect())
    link = for_phones(desktop) + "&engine=1"
    chats = Chats(engine, 100, 200_000, agent=agent)
    clients = chats.shown_by(engine, link, 12)
    reading, others = clients[:8], clients[8:]
    chats.turns += 1
    chats.all_say("write 200000")
    all_answered(reading, chats)
    for client in clients:
        for id in chats.ids:
            client.say({"op": "ui_page", "id": id, "before": 100, "n": 100})
    # Pictures as large as one message may have, and everyone sees them.
    chats.turns += 1
    picture = base64.b64encode(os.urandom(5_700_000)).decode()
    files = [{"name": f"{n}.png", "mime": "image/png", "data": picture} for n in range(2)]
    chats.say({"op": "ui_send", "id": chats.ids[0], "text": "Look", "files": files})
    for id in chats.ids[1:]:
        chats.say({"op": "ui_send", "id": id, "text": "write 200000"})
    all_answered(reading, chats)
    return desktop, chats, reading, others


def u6(engine):
    """The icon in the menu bar, 6 chats that work."""
    engine.counted = [Icon(engine).process]
    chats = Chats(engine, 2, 1_000)
    for_the_icon(chats)
    return chats


def for_the_icon(chats):
    """Much that it hears of: turns, and sessions that come and go."""
    for id in chats.ids:
        chats.say({"op": "ui_attach", "id": id, "v": 2, "have": []})
    for _ in range(20):
        chats.turns += 1
        chats.all_say("Hello")
        answered(chats, chats.ids, chats.turns)
        for term in [chats.open() for _ in range(3)]:
            chats.close(term)


def u7(engine):
    """As U4, with the icon in the menu bar."""
    engine.counted.append(Icon(engine).process)
    return u4(engine)


def u12(engine):
    """The icon after its menu was open, 6 chats."""
    icon, chats = Icon(engine), Chats(engine, 2, 1_000)
    time.sleep(1)
    for _ in range(3):
        [said] = icon.told("open")
        assert json.loads(said)["seconds"] > 0.2, "the menu did not open"
    opened = icon.process.highest()
    engine.counted = [icon.hands_over()]
    for_the_icon(chats)
    print(f"     (with its menu open {opened / MB:.1f} MB)")
    return chats


def u8(engine):
    """More as a Master: 5 Members, 10 phones."""
    engine.run("remote", "on")
    desktop = Client(engine.connect())
    link = for_phones(desktop) + "&engine=1"
    phones = [Client(engine.connect(link, engine.port)) for _ in range(10)]
    for phone in phones:
        phone.ask("nodes_watch", on=True)
    engine.before = engine.process.highest()
    members = [Chats(engine.another(), 50, 20_000, 1) for _ in range(5)]
    terms = [(join(desktop, member), member.open()) for member in members]
    # The chat of each is shown beside its terminal.
    shown = [(node, member.ids[0]) for member, (node, _) in zip(members, terms)]
    for phone in phones:
        phone.until(lambda e: e["ev"] == "nodes" and sum(n["status"] == "online" for n in e["nodes"]) == 6)
        for node, term in terms:
            phone.say({"op": "attach", "id": term}, node)
        for node, chat in shown:
            phone.say({"op": "ui_attach", "id": chat, "v": 2, "have": []}, node)
    # Half of them never read, as in U3.
    for member, (_, term) in zip(members, terms):
        member.much(term, 12)
    all_read([phone.ws for phone in phones[:5]], terms, b"END\r\n")
    for node, chat in shown:
        phones[0].say({"op": "ui_send", "id": chat, "text": "write 200000"}, node)
    all_of(lambda phone: answered(phone, [chat for _, chat in shown], 51), phones[:5])
    return desktop, phones, members


def u9(engine):
    """More as a Member, with a terminal and a chat."""
    terminals = Chats(engine, 100, 20_000, 1)
    term = terminals.open()
    terminals.say({"op": "attach", "id": term})
    terminals.much(term, 24, "BEFORE")
    ended(terminals.ws, [term], b"BEFORE\r\n")
    terminals.say({"op": "ui_attach", "id": terminals.ids[0], "v": 2, "have": []})
    terminals.all_say("write 200000")
    answered(terminals, terminals.ids, 101)
    engine.before = engine.process.highest()
    master = engine.another()
    master.run("remote", "on")
    desktop = Client(master.connect())
    node = join(desktop, terminals)
    desktop.ask("nodes_watch", on=True)
    desktop.until(lambda e: e["ev"] == "sessions" and e.get("node") == node)
    desktop.say({"op": "attach", "id": term}, node)
    terminals.much(term, 24)
    ended(desktop.ws, [(node, term)], b"END\r\n")
    chat = terminals.ids[0]
    desktop.say({"op": "ui_attach", "id": chat, "v": 2, "have": []}, node)
    desktop.say({"op": "ui_send", "id": chat, "text": "write 200000"}, node)
    answered(desktop, [chat], 102)
    desktop.say({"op": "ui_page", "id": chat, "before": 100, "n": 50}, node)
    desktop.until(lambda e: e["ev"] == "ui_page")
    return desktop, terminals


def u11(engine):
    """As U3, and as a Master, with files of a Member."""
    engine.run("remote", "on")
    desktop = Client(engine.connect())
    other = engine.another()
    member = Client(other.connect())
    node = join(desktop, member)
    return desktop, member, u3(engine, (node, other.home))


CONDITIONS = {"U1": (u1, 15), "U2": (u2, 15), "U3": (u3, 100), "U4": (u4, 100), "U5": (u5, 100), "U4a": (u4a, 100), "U5a": (u5a, 100), "U6": (u6, 15),
              "U7": (u7, 115), "U8": (u8, 15), "U9": (u9, 3), "U11": (u11, 115), "U12": (u12, 15)}
if sys.platform != "darwin":
    del CONDITIONS["U6"], CONDITIONS["U7"], CONDITIONS["U12"]


def used(engine, seconds):
    """Percent of a core in that time."""
    before, start = sum(p.cpu() for p in engine.counted), time.time()
    time.sleep(seconds)
    return 100 * (sum(p.cpu() for p in engine.counted) - before) / (time.time() - start)


def measure(name, program, limit):
    condition = CONDITIONS[name][0]
    engine = Engine(program)
    try:
        # What it gives back stays connected while the engine is looked at.
        clients = condition(engine)
        end = time.time() + DONE_WITHIN
        while used(engine, 1) > IDLE_CPU and time.time() < end:
            pass
        cpu = used(engine, IDLE_FOR)
        now = sum(p.now() for p in engine.counted) - engine.before
        top = sum(p.highest() for p in engine.counted) - engine.before
        zombies = [child for child in engine.children() if "Z" in child[1]]
        del clients
    finally:
        engine.stop()
    wrong = [why for bad, why in (
        (top > limit * MB, f"takes more than {limit:g} MB"),
        (cpu > IDLE_CPU, f"uses more than {IDLE_CPU} % of a core with nothing to do"),
        (zombies, f"{len(zombies)} zombies: {zombies}")) if bad]
    print(f"{name:4} {condition.__doc__.split(chr(10))[0]:45} {top / MB:8.1f} {limit:8g} {now / MB:8.1f} {cpu:7.2f}  "
          f"{'; '.join(wrong) or 'ok'}", flush=True)
    return not wrong


if __name__ == "__main__":
    args, limits = sys.argv[1:], {name: limit for name, (_, limit) in CONDITIONS.items()}
    while "--limit" in args:
        at = args.index("--limit")
        key, _, value = args[at + 1].partition("=")
        limits[key] = float(value)
        del args[at:at + 2]
    if not args:
        sys.exit(__doc__)
    print(f"{'':4} {'':45} {'highest':>8} {'limit':>8} {'now':>8} {'CPU %':>7}  (MB)")
    try:
        results = [measure(name, os.path.abspath(args[0]), limits[name]) for name in args[1:] or CONDITIONS]
    finally:
        Icon.forget()
    sys.exit(0 if all(results) else 1)
