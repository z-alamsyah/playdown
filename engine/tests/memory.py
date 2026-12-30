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
"""
import base64, ctypes, json, os, shutil, socket, subprocess, sys, tempfile, threading, time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.realpath(__file__)), "..", "..", "contract"))
from check import Ws, free_port, tailscale, upgrade

MB = 1 << 20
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

    def __init__(self, program, *how):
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
                    "PLAYDOWN_ENGINE_PORT": str(self.port), "PLAYDOWN_ENGINE_TAILNET": tailnet}
        self.child = subprocess.Popen([program, "run", *how], env=self.env, stdout=subprocess.PIPE, text=True)
        said = self.child.stdout.readline().strip()
        if said != "ready":
            raise SystemExit(f"the engine did not start: {said}")
        self.pid = self.child.pid
        # What it took before that which is measured, and the others it needs.
        self.before, self.others = 0, []
        self.process = (Mac if sys.platform == "darwin" else Linux)(self.pid)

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
        self.process.close()
        self.child.terminate()
        self.child.wait(20)
        self.child.stdout.close()
        shutil.rmtree(self.folder)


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
    """The address of a connection over the port."""
    lines = desktop.ask("remote_state")["lines"]
    urls = next(line for line in lines if line["event"] == "urls")["urls"]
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
    readers = [threading.Thread(target=ended, args=(ws, terms, mark)) for ws in clients]
    all_of(readers)


def all_of(threads):
    for thread in threads:
        thread.start()
    for thread in threads:
        thread.join()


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
        mine.append(client)
    mine = []
    all_of([threading.Thread(target=work, args=(n,)) for n in range(4)])
    assert len(mine) == 4
    return mine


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


def u8(engine):
    """More as a Master: 5 Members, 10 phones."""
    engine.run("remote", "on")
    desktop = Client(engine.connect())
    link = for_phones(desktop) + "&engine=1"
    phones = [Client(engine.connect(link, engine.port)) for _ in range(10)]
    for phone in phones:
        phone.ask("nodes_watch", on=True)
    engine.before = engine.process.highest()
    members = [Terminals(engine.another()) for _ in range(5)]
    terms = [(join(desktop, member), member.open()) for member in members]
    for phone in phones:
        phone.until(lambda e: e["ev"] == "nodes" and sum(n["status"] == "online" for n in e["nodes"]) == 6)
        for node, term in terms:
            phone.say({"op": "attach", "id": term}, node)
    # Half of them never read, as in U3.
    for member, (_, term) in zip(members, terms):
        member.much(term, 12)
    all_read([phone.ws for phone in phones[:5]], terms, b"END\r\n")
    return desktop, phones, members


def u9(engine):
    """More as a Member, with a terminal open from the Master."""
    terminals = Terminals(engine)
    term = terminals.open()
    terminals.say({"op": "attach", "id": term})
    terminals.much(term, 24, "BEFORE")
    ended(terminals.ws, [term], b"BEFORE\r\n")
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
    return desktop, terminals


def u11(engine):
    """As U3, and as a Master, with files of a Member."""
    engine.run("remote", "on")
    desktop = Client(engine.connect())
    other = engine.another()
    member = Client(other.connect())
    node = join(desktop, member)
    return desktop, member, u3(engine, (node, other.home))


CONDITIONS = {"U1": (u1, 15), "U2": (u2, 15), "U3": (u3, 100), "U8": (u8, 15), "U9": (u9, 3), "U11": (u11, 115)}


def measure(name, program, limit):
    condition = CONDITIONS[name][0]
    engine = Engine(program)
    try:
        # What it gives back stays connected while the engine is looked at.
        clients = condition(engine)
        time.sleep(0.5)
        before, start = engine.process.cpu(), time.time()
        time.sleep(IDLE_FOR)
        cpu = 100 * (engine.process.cpu() - before) / (time.time() - start)
        now, top = (is_ - engine.before for is_ in (engine.process.now(), engine.process.highest()))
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
    results = [measure(name, os.path.abspath(args[0]), limits[name]) for name in args[1:] or CONDITIONS]
    sys.exit(0 if all(results) else 1)
