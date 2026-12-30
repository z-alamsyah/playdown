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

    def stop(self):
        self.process.close()
        self.child.terminate()
        self.child.wait(20)
        self.child.stdout.close()
        shutil.rmtree(self.folder)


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
    desktop = engine.connect()

    def ask(cmd, args):
        desktop.send(json.dumps({"op": "rpc", "rid": cmd, "cmd": cmd, "args": args}).encode())
        while True:
            said = json.loads(desktop.recv(time.time() + 10))
            if said["ev"] == "rpc_result" and said["rid"] == cmd:
                assert said["ok"], said
                return said["result"]
    ask("remote_pair", {"open": True})
    urls = next(line for line in ask("remote_state", {})["lines"] if line["event"] == "urls")["urls"]
    link = "/ws?token=" + urls[0]["url"].partition("#t=")[2]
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


class Terminals:
    """Terminals of one engine, as a client on this computer opens them."""

    def __init__(self, engine):
        self.ws, self.asked = engine.connect(), 0
        folder = f"{engine.home}/work"
        os.mkdir(folder)
        self.folder = self.ask("workspace_open", path=folder)["ws"]

    def ask(self, cmd, **args):
        self.asked += 1
        self.ws.send(json.dumps({"op": "rpc", "rid": self.asked, "cmd": cmd, "args": args}).encode())
        while True:
            said = json.loads(self.ws.recv(time.time() + 10))
            if said["ev"] == "rpc_result" and said["rid"] == self.asked:
                assert said["ok"], said
                return said["result"]

    def open(self):
        return self.ask("term_open", ws=self.folder)["id"]

    def type(self, term, text):
        self.ws.send(json.dumps({"op": "input", "id": term, "data": base64.b64encode(text.encode()).decode()}).encode())

    def close(self, term):
        self.ws.send(json.dumps({"op": "close", "id": term}).encode())


def ended(ws, terms, mark):
    """Read until each of the terminals has written this."""
    left, tail = set(terms), dict.fromkeys(terms, b"")
    while left:
        said = json.loads(ws.recv(time.time() + 30))
        if said["ev"] in ("output", "scrollback") and said["id"] in left:
            tail[said["id"]] = tail[said["id"]][-len(mark):] + base64.b64decode(said["data"])
            if mark in tail[said["id"]]:
                left.discard(said["id"])


def u3(engine):
    """6 terminals, full, with 12 that watch."""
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
        terminals.type(term, "i=0; while [ $i -lt 24 ]; do head -c 200000 /dev/zero | tr '\\0' x; echo; i=$((i+1)); done;"
                             " echo EN''D\r")
    readers = [threading.Thread(target=ended, args=(ws, six, b"END\r\n")) for ws in watch[:6]]
    for reader in readers:
        reader.start()
    for reader in readers:
        reader.join()
    # And someone new, who gets all there is of every one.
    late = engine.connect()
    for term in six:
        late.send(json.dumps({"op": "attach", "id": term}).encode())
    ended(late, six, b"END\r\n")
    left = [child for child in engine.children()]
    assert len(left) == 6, f"six terminals, but {left}"
    return watch, late, terminals


CONDITIONS = {"U1": (u1, 15), "U2": (u2, 15), "U3": (u3, 100)}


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
        now, top = engine.process.now(), engine.process.highest()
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
