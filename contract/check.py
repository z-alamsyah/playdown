#!/usr/bin/env python3
"""Hold a program against the conversations in this folder.

    contract/check.py remote <playdown-remote> [example ...]   0.12.1, the reference
    contract/check.py engine <playdown-engine> [example ...]   the demo mode (--features demo)
    contract/check.py real <playdown-engine> [example ...]     the engine itself, as far as it is there
    contract/check.py frozen                                   no frozen example was changed

Every example gets a program of its own, in a temporary folder; ~/.playdown*,
Tailscale and the running Playdown are not touched. An example the program
cannot have (it has no port, or not that group of commands) is left out, and
said so (SKIP).

With --record the answers of the program are written into the examples named,
in place of what stands there. That is how the frozen ones were made, from
0.12.1. README.md has the format. Standard library only.
"""
import base64, hashlib, json, os, re, shutil, signal, socket, struct, subprocess, sys, tempfile, threading, time
from concurrent.futures import ThreadPoolExecutor

HERE = os.path.dirname(os.path.realpath(__file__))
CHATS = os.path.join(HERE, "frozen", "chat")
FAKE = os.path.join(HERE, "..", "engine", "tests", "fake_bridge.py")
NAME = "demo-mac"                       # the computer, in the examples
SITE = "demo-mac.example.ts.net"        # its HTTPS address
AT_ONCE = 4                             # examples side by side
SOON = 10.0                             # how long an answer may take, in seconds
QUIET = 1.0                             # how long "nothing" is listened for

# Events that Playdown sends when something happens there, not as an answer.
# An example passes over them; anything else it does not name is a failure.
BY_ITSELF = {"sessions", "workspaces", "output", "ui", "fs_change", "session_info"}
# These too, whole every time: a device or a computer comes, goes or is changed,
# an address is there, a session is at something else.
# Where an example names one, it waits for the one that is as described.
LISTS = {"remote devices", "remote urls", "remote network", "remote telegram", "group state", "nodes", "session_info"}


def kind_of(message):
    """Its `ev`, for pairing, devices and the group also which one, and the
    computer it comes from when that is another one."""
    kind = message.get("ev")
    if kind == "remote":
        kind += f" {message['line'].get('event')}"
    if kind == "group":
        kind += "".join(f" {key}" for key in message if key != "ev")
    return f"{kind} of {message['node']}" if "node" in message else kind


def comes_by_itself(message):
    return message.get("ev") in BY_ITSELF or kind_of(message) in LISTS


# ---- what a changing value looks like: "${name:kind}" ------------------------

TEXT_KINDS = {
    "text": r"(?s:.+)",
    "output": r"[A-Za-z0-9+/]*={0,2}",
    "digits": r"\d{6}",
    "code": r"[A-HJKMNP-Z2-9]{4}-[A-HJKMNP-Z2-9]{4}",
    "id": r"[0-9a-f]{16}",
    "key": r"[0-9a-f]{16}\.[A-Za-z0-9_-]{43}",
    "version": r"\d+\.\d+\.\d+",
}


def is_int(v):
    return isinstance(v, int) and not isinstance(v, bool)


def is_number(v):
    return isinstance(v, (int, float)) and not isinstance(v, bool)


def is_addrs(v):
    return isinstance(v, list) and len(v) <= 6 and all(
        isinstance(a, dict) and set(a) == {"addr", "kind"} and a["kind"] in ("tailscale", "lan", "https")
        and re.fullmatch(r"[^/\s]+:\d+", a["addr"]) for a in v)


OTHER_KINDS = {
    "int": is_int,
    "num": is_number,
    "bool": lambda v: isinstance(v, bool),
    "time": lambda v: is_int(v) and abs(v - time.time()) < 86400,   # Unix seconds, about now
    "list": lambda v: isinstance(v, list),
    "object": lambda v: isinstance(v, dict),
    "addrs": is_addrs,
}
HOLE = re.compile(r"\$\{([a-z_]+)(?::([a-z]+)(\?)?)?\}")


class Differs(Exception):
    pass


class NotThere(Exception):
    """The program does not have what the example is about."""


def fits(kind, value):
    if kind in TEXT_KINDS:
        return isinstance(value, str) and re.fullmatch(TEXT_KINDS[kind], value) is not None
    if kind in OTHER_KINDS:
        return OTHER_KINDS[kind](value)
    raise SystemExit(f"there is no kind of value called {kind!r}")


def match_text(want, got, known, where):
    whole = HOLE.fullmatch(want)
    if whole:
        name, kind, may_be_null = whole.groups()
        if name in known:
            if known[name] != got:
                raise Differs(f"{where}: {got!r}, and ${{{name}}} was {known[name]!r}")
        elif kind is None:
            raise Differs(f"{where}: ${{{name}}} is not known here")
        elif not (got is None and may_be_null) and not fits(kind, got):
            raise Differs(f"{where}: {got!r} is no {kind}")
        else:
            known[name] = got
        return
    if not isinstance(got, str):
        raise Differs(f"{where}: {got!r} instead of the text {want!r}")
    # Text with holes in it: the parts between them are to be the same.
    pattern, at, new = "", 0, []
    for hole in HOLE.finditer(want):
        name, kind, _ = hole.groups()
        pattern += re.escape(want[at:hole.start()])
        at = hole.end()
        if name in known:
            pattern += re.escape(str(known[name]))
        elif kind in TEXT_KINDS:
            pattern += f"({TEXT_KINDS[kind]})"
            new.append(name)
        else:
            raise Differs(f"{where}: ${{{name}}} cannot stand inside a text")
    found = re.fullmatch(pattern + re.escape(want[at:]), got)
    if not found:
        raise Differs(f"{where}: {got!r} instead of {want!r}")
    known.update(zip(new, found.groups()))


def match(want, got, known, more=False, where="the message"):
    """`got` is what the example says. Every field has to be there and no other
    may, unless `more`. Holes that are filled go into `known`."""
    if isinstance(want, str):
        return match_text(want, got, known, where)
    if isinstance(want, dict):
        if not isinstance(got, dict):
            raise Differs(f"{where}: {got!r} instead of an object")
        gone, extra = set(want) - set(got), set(got) - set(want)
        if gone:
            raise Differs(f"{where}: without {', '.join(sorted(gone))}")
        if extra and not more:
            raise Differs(f"{where}: with {', '.join(sorted(extra))}, which is not in the example")
        for key in want:
            match(want[key], got[key], known, more, f"{where}.{key}")
    elif isinstance(want, list):
        if not isinstance(got, list) or len(want) != len(got):
            raise Differs(f"{where}: {short(got)} instead of a list of {len(want)}")
        for i, (a, b) in enumerate(zip(want, got)):
            match(a, b, known, more, f"{where}[{i}]")
    elif want != got or type(want) is not type(got):
        raise Differs(f"{where}: {got!r} instead of {want!r}")


def fill(value, known):
    """What an example sends, with its holes filled."""
    if isinstance(value, dict):
        return {k: fill(v, known) for k, v in value.items()}
    if isinstance(value, list):
        return [fill(v, known) for v in value]
    if not isinstance(value, str):
        return value

    def one(hole):
        if hole.group(1) not in known:
            raise Differs(f"${{{hole.group(1)}}} is not known here")
        return known[hole.group(1)]
    whole = HOLE.fullmatch(value)
    return one(whole) if whole else HOLE.sub(lambda h: str(one(h)), value)


def short(value):
    text = value if isinstance(value, str) else json.dumps(value, ensure_ascii=False)
    return text if len(text) <= 600 else text[:600] + " ..."


# ---- the examples ------------------------------------------------------------

LINE = re.compile(r"([a-z]+) (→|←) (.*)")


class Step:
    def __init__(self, number, who, sent, text):
        self.number, self.who, self.sent, self.text = number, who, sent, text


class Example:
    """One conversation: comments, what it needs, and its lines."""

    def __init__(self, path):
        self.path = path
        self.name = os.path.relpath(path, HERE)[:-len(".txt")]
        self.head, self.steps, self.needs, self.before = [], [], set(), []
        self.groups, self.start = set(), []
        with open(path, encoding="utf-8") as f:
            lines = f.read().splitlines()
        for number, line in enumerate(lines, 1):
            step = LINE.fullmatch(line)
            if step:
                self.steps.append(Step(number, step[1], step[2] == "→", step[3]))
            elif line.startswith("    ") and self.steps and self.steps[-1] is not None:
                self.steps[-1].text += "\n" + line[4:]
            elif line == "" or line.startswith("#"):
                if line.startswith("# needs: "):
                    self.needs = set(line[len("# needs: "):].split())
                elif line.startswith("# group: "):
                    self.groups = set(line[len("# group: "):].split())
                elif line.startswith("# start: "):
                    self.start = line[len("# start: "):].split()
                elif line.startswith("# file: "):
                    name, text = re.fullmatch(r'(.+?) (["{].*)', line[len("# file: "):]).groups()
                    self.before.append((name, json.loads(text)))
                elif line.startswith("# commit: "):
                    self.before.append((line[len("# commit: "):], None))
                (self.steps if self.steps else self.head).append(None if self.steps and not line else line)
            else:
                raise SystemExit(f"{path}:{number}: not a line of a conversation: {line}")

    def prepare(self, home):
        """The files it starts from; those of a folder that was committed are
        in its git, later ones are changes."""
        for name, text in self.before:
            path = os.path.join(home, name)
            if text is None:
                git = ["git", "-C", path, "-c", "user.name=demo", "-c", "user.email=demo@example.com",
                       "-c", "init.defaultBranch=main", "-c", "commit.gpgsign=false"]
                for args in (["init", "-q"], ["add", "-A"], ["commit", "-q", "-m", "first"]):
                    subprocess.run(git + args, check=True, env={**os.environ, "GIT_CONFIG_GLOBAL": os.devnull})
                continue
            os.makedirs(os.path.dirname(path), exist_ok=True)
            with open(path, "wb") as f:
                f.write(text.encode() if isinstance(text, str) else base64.b64decode(text["base64"]))

    def uses(self, name):
        return any(isinstance(s, Step) and f"${{{name}}}" in s.text for s in self.steps)

    def write(self):
        out = list(self.head)
        for step in self.steps:
            if isinstance(step, Step):
                first, *rest = step.text.split("\n")
                out.append(f"{step.who} {'→' if step.sent else '←'} {first}")
                out += ["    " + line for line in rest]
            else:
                out.append(step or "")
        with open(self.path, "w", encoding="utf-8") as f:
            f.write("\n".join(out) + "\n")


def http_parts(text):
    """The lines after the first of a request or an answer: headers, then a body."""
    lines, headers = text.split("\n"), {}
    while lines and re.match(r"[A-Za-z-]+: ", lines[0]):
        name, value = lines.pop(0).split(": ", 1)
        headers[name.lower()] = value
    return headers, "\n".join(lines).strip()


# ---- chats -------------------------------------------------------------------
# What a program makes of a chat is not in the examples: it depends on what
# Claude said. frozen/chat/ has what v0.41.1 made of made-up conversations;
# whatever chat comes along here has to have the same fields as those.

class Shape:
    """What was seen in one place: kinds of values, fields, and which of them
    were there every time."""
    KINDS = {dict: "an object", list: "a list", str: "text", bool: "true or false", int: "a number",
             float: "a number", type(None): "null"}

    def __init__(self):
        self.kinds, self.always, self.fields, self.items = set(), None, {}, {}

    @staticmethod
    def sort(v):
        """Rows of a chat are of several sorts, each with fields of its own."""
        return v["t"] if isinstance(v, dict) and v.get("t") in ("text", "think", "note", "compact", "tl", "tool") else ""

    def learn(self, v, whole=True):
        self.kinds.add(self.KINDS[type(v)])
        if isinstance(v, dict):
            for key, x in v.items():
                self.fields.setdefault(key, Shape()).learn(x)
            if whole:
                self.always = set(v) if self.always is None else self.always & set(v)
        if isinstance(v, list):
            for x in v:
                self.items.setdefault(self.sort(x), Shape()).learn(x)

    def hold(self, v, where):
        if self.KINDS[type(v)] not in self.kinds:
            raise Differs(f"{where}: {short(v)} instead of {' or '.join(sorted(self.kinds))}")
        if isinstance(v, dict):
            if gone := (self.always or set()) - set(v):
                raise Differs(f"{where}: without {', '.join(sorted(gone))}")
            if extra := set(v) - set(self.fields):
                raise Differs(f"{where}: with {', '.join(sorted(extra))}, which v0.41.1 does not send")
            for key, x in v.items():
                self.fields[key].hold(x, f"{where}.{key}")
        if isinstance(v, list):
            for i, x in enumerate(v):
                if self.sort(x) not in self.items:
                    raise Differs(f"{where}[{i}]: {short(x)}, which v0.41.1 does not send")
                self.items[self.sort(x)].hold(x, f"{where}[{i}]")


class Chats:
    """The recorded chats, and whether an event is like them."""

    def __init__(self):
        self.shapes = {name: Shape() for name in ("meta", "pending", "turns", "cmds", "pv", "wf")}
        for name in sorted(os.listdir(CHATS)):
            for step in Example(os.path.join(CHATS, name)).steps:
                if not isinstance(step, Step) or step.sent or step.who not in ("chat", "row"):
                    continue
                whole = step.text.startswith("all ")
                said = json.loads(step.text[4:] if whole else step.text)
                for key, value in said.items():
                    if key in self.shapes:
                        # Of `meta` only what changed is written down, but for the first time.
                        self.shapes[key].learn(value, whole or key != "meta")

    def hold(self, event):
        if event.get("ev") == "sessions":
            for row in event["sessions"]:
                if "pv" in row:
                    self.shapes["pv"].hold(row["pv"], "pv")
                if "wf" in row:
                    # How long it runs instead of when it began.
                    wf = {("t0" if k == "el" else k): v for k, v in row["wf"].items()}
                    self.shapes["wf"].hold(wf, "wf")
        elif event.get("ev") in ("ui", "ui_page"):
            keys = {"ev", "id", "from", "n", "turns"} | \
                ({"before"} if event["ev"] == "ui_page" else {"meta", "pending", "offset", "win"})
            if set(event) - {"cmds"} != keys:
                raise Differs(f"{event['ev']} has {', '.join(sorted(event))}")
            for turn in event["turns"]:
                if not is_int(turn.get("ix")) or not isinstance(turn.get("h"), str):
                    raise Differs(f"a turn without `ix` and `h`: {short(turn)}")
            self.shapes["turns"].hold([{k: v for k, v in t.items() if k not in ("ix", "h")} for t in event["turns"]], "turns")
            for key in ("meta", "pending", "cmds"):
                if key in event:
                    self.shapes[key].hold(event[key], key)


# ---- connections -------------------------------------------------------------

class Ws:
    """A WebSocket, by hand: no package to install."""

    def __init__(self, sock):
        self.sock, self.first = sock, True

    def send(self, data, binary=False):
        mask, n = os.urandom(4), len(data)
        size = bytes([0x80 | n]) if n < 126 else bytes([0xFE]) + struct.pack(">H", n) if n < 65536 \
            else bytes([0xFF]) + struct.pack(">Q", n)
        key = int.from_bytes((mask * (n // 4 + 1))[:n], "big")
        body = (int.from_bytes(data, "big") ^ key).to_bytes(n, "big")
        self.sock.sendall(bytes([0x82 if binary else 0x81]) + size + mask + body)

    def _read(self, n):
        out = bytearray(n)
        rest = memoryview(out)
        while rest:
            got = self.sock.recv_into(rest)
            if not got:
                raise EOFError
            rest = rest[got:]
        return bytes(out)

    def recv(self, until):
        """The next message (str or bytes); None when `until` passes, EOFError
        when the connection is closed."""
        whole = b""
        while True:
            left = until - time.time()
            if left <= 0:
                return None
            self.sock.settimeout(left)
            try:
                a, b = self._read(2)
            except socket.timeout:
                return None
            except ConnectionError:
                raise EOFError from None
            self.sock.settimeout(SOON)
            n = b & 0x7F
            n = struct.unpack(">H", self._read(2))[0] if n == 126 else struct.unpack(">Q", self._read(8))[0] if n == 127 else n
            data = self._read(n)
            kind = a & 0x0F
            if kind == 8:
                raise EOFError
            if kind in (9, 10):
                continue
            opcode = kind or opcode
            whole += data
            if a & 0x80:
                return whole.decode() if opcode == 1 else whole


class Echo:
    """A program on this computer that sends back what it gets, for /tunnel."""

    def __init__(self):
        self.server = socket.create_server(("127.0.0.1", 0))
        self.address = "127.0.0.1:%d" % self.server.getsockname()[1]
        threading.Thread(target=self.run, daemon=True).start()

    def run(self):
        while True:
            try:
                sock, _ = self.server.accept()
            except OSError:
                return
            threading.Thread(target=self.serve, args=(sock,), daemon=True).start()

    def serve(self, sock):
        with sock:
            while data := sock.recv(65536):
                sock.sendall(data)


# ---- the programs ------------------------------------------------------------

def tailscale(folder, port):
    """A made-up `tailscale`: it says that the HTTPS address is there already,
    and changes nothing."""
    status = {"BackendState": "Running", "CertDomains": [SITE], "TailscaleIPs": ["127.0.0.1"]}
    serve = {"TCP": {"443": {"HTTPS": True}},
             "Web": {f"{SITE}:443": {"Handlers": {"/": {"Proxy": f"http://127.0.0.1:{port}"}}}}}
    with open(f"{folder}/tailscale", "w") as f:
        f.write("#!/bin/sh\ncase \"$*\" in\n"
                f"'status --json') echo '{json.dumps(status)}' ;;\n"
                f"'serve status --json') echo '{json.dumps(serve)}' ;;\n"
                "*) echo \"not in the examples: $*\" >&2; exit 1 ;;\nesac\n")
    os.chmod(f"{folder}/tailscale", 0o755)


def free_port():
    with socket.create_server(("127.0.0.1", 0)) as s:
        return s.getsockname()[1]


class Remote:
    """playdown-remote with the fake Playdown behind it. It has a port, devices
    can pair, and the computer's side goes through its stdin and stdout (the
    "Supervisor protocol" in its README)."""
    has = {"port", "https"}

    def __init__(self, program, folder, example):
        self.folder, self.home, self.lines, self.programs = folder, folder, [], []
        self.port = free_port()
        os.mkdir(f"{folder}/bin")
        tailscale(f"{folder}/bin", self.port)
        env = {"HOME": folder, "PATH": f"{folder}/bin:/usr/bin:/bin", "FAKE_DIR": folder, "FAKE_ONLY_OWN": "1"}
        sock = f"{folder}/b.sock"
        self.start([sys.executable, "-B", FAKE, sock], env, "fake.log", stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL)
        until(lambda: os.path.exists(sock), "the fake Playdown")
        args = [program, "--json", "--socket", sock, "--port", str(self.port), "--devices", f"{folder}/devices.json",
                "--name", NAME, "--parent-pid", str(os.getpid())]
        if "https" in example.needs:
            args.append("--https")
        self.program = self.start(args, env, "remote.log", stdin=subprocess.PIPE, stdout=subprocess.PIPE)
        threading.Thread(target=self.listen, daemon=True).start()
        ready = self.line(lambda e: e["event"] == "ready")
        self.known = {"computer": NAME, "home": folder, "site": SITE,
                      "run": re.search(r"#t=([0-9a-f]+)", ready["urls"][0]["url"])[1]}
        if "https" in example.needs:
            self.line(lambda e: e["event"] == "https" and e["state"] == "ready")
        # The lists of the fake have to be there before anyone comes in.
        time.sleep(0.3)

    def start(self, args, env, log, **pipes):
        with open(f"{self.folder}/{log}", "wb") as err:
            self.programs.append(subprocess.Popen(args, env=env, stderr=err, **pipes))
        return self.programs[-1]

    def listen(self):
        for line in self.program.stdout:
            self.lines.append(json.loads(line))

    def line(self, pred):
        """The first line of the computer's side that is as asked, taken out."""
        found = []

        def look():
            for i, line in enumerate(self.lines):
                if pred(line):
                    found.append(self.lines.pop(i))
                    return True
        until(look, "a line of the computer's side")
        return found[0]

    def tell(self, line):
        self.program.stdin.write(json.dumps(line).encode() + b"\n")
        self.program.stdin.flush()

    def connect(self):
        return socket.create_connection(("127.0.0.1", self.port), timeout=SOON)

    def pair(self, access):
        """An app that is paired already when the example begins."""
        self.tell({"cmd": "pair", "open": True})
        code = self.line(lambda e: e["event"] == "pairing" and e["open"])["app"]["code"]
        body = json.dumps({"code": code, "deviceName": "Phone" if access == "full" else "Tablet",
                           "platform": "Android 14", "nonce": os.urandom(16).hex()}).encode()
        sock = self.connect()
        sock.sendall(b"POST /pair HTTP/1.1\r\nHost: x\r\nConnection: close\r\nContent-Length: %d\r\n\r\n" % len(body) + body)
        pid = self.line(lambda e: e["event"] == "request" and "confirm" in e)["pid"]
        self.tell({"cmd": "decide", "pid": pid, "approve": True, "access": access})
        token = json.loads(read_http(sock)[2])["token"]
        self.tell({"cmd": "pair", "open": False})
        self.line(lambda e: e["event"] == "pairing" and not e["open"])
        return token

    def open(self, example):
        """Once its files are there."""

    def stop(self):
        for program in reversed(self.programs):
            program.terminate()
        for program in self.programs:
            try:
                program.wait(5)
            except subprocess.TimeoutExpired:
                program.kill()
                program.wait()


class Engine:
    """playdown-engine in its demo mode: through its own socket, where whoever
    comes is the computer's owner. No port, so nobody pairs."""
    has = {"socket", "demo", "playdown"}
    name = NAME
    sock, pid = "", None

    def __init__(self, program, folder, example):
        self.program = program
        self.begin(folder, example)
        self.pid = json.loads(self.run("status", "--json"))["pid"]
        self.known = {"computer": self.name, "home": self.home, **self.learn()}
        if example.groups:
            lacks = example.groups - self.groups()
            if lacks:
                raise NotThere(f"has no group {' and '.join(sorted(lacks))}")

    def begin(self, folder, example):
        self.sock, self.home = f"{folder}/engine.sock", f"{folder}/demo"
        if "--scenario" in example.start:
            self.home = f"{folder}/scenario/demo"
        self.env = {"HOME": os.environ["HOME"], "PATH": os.environ["PATH"], "PLAYDOWN_ENGINE_HOME": folder}
        self.run("start", "--demo", *example.start)

    def learn(self):
        return {}

    def open(self, example):
        """Once its files are there."""

    def groups(self):
        """What `hello` says is there, for a client that asks (K6)."""
        sock = self.connect()
        upgrade(sock, "/ws?engine=1")
        hello = json.loads(Ws(sock).recv(time.time() + SOON) or "{}")
        sock.close()
        return set(hello.get("engine", {}).get("caps", []))

    def act(self, line):
        """Have something happen in the made-up Playdown, or with `group ...` in
        the made-up group, and wait until the line was taken. What there is:
        engine/tests/fake_bridge.py and engine/README.md."""
        path = f"{self.home}/cmd"
        if line.startswith("group "):
            path, line = f"{self.home}/group", line[len("group "):]
        with open(path + ".new", "w", encoding="utf-8") as f:
            f.write(line)
        os.rename(path + ".new", path)
        until(lambda: not os.path.exists(path), "the demo to act")

    def run(self, *args):
        done = subprocess.run([self.program, *args], env=self.env, capture_output=True, text=True, timeout=30)
        if done.returncode:
            raise Differs(f"{' '.join(args)}: {done.stderr.strip() or done.stdout.strip()}")
        return done.stdout

    def connect(self):
        sock = socket.socket(socket.AF_UNIX)
        sock.settimeout(SOON)
        sock.connect(self.sock)
        return sock

    def pair(self, access):
        return None

    def stop(self):
        if os.path.exists(self.sock):
            try:
                self.run("stop")
            except Differs as e:
                print(e, file=sys.stderr)
        if not self.pid:
            return
        # One that ends by itself (`engine_quit`) may need a moment more.
        end = time.time() + 2
        while time.time() < end:
            try:
                os.kill(self.pid, 0)
            except ProcessLookupError:
                return
            time.sleep(0.02)
        os.kill(self.pid, signal.SIGKILL)
        raise Differs(f"the engine (pid {self.pid}) was still there after stop")


class Real(Engine):
    """playdown-engine itself, for a person whose home folder is empty. Its
    terminals have a real shell in them. What the app and the browser page rely
    on goes over its port, as from a phone; the computer's side is then a
    Playdown Desktop on the socket (K6: the group `remote`)."""
    has = {"socket", "port", "https", "playdown", "fresh"}
    # As `computer_name` in the engine: without the domain, 40 characters at most.
    name = socket.gethostname().split(".")[0][:40].strip()
    line, pair, port = Remote.line, Remote.pair, None
    # Recorded on a Mac, which says more of its memory.
    of_a_mac = {"frozen/rpc/computer"}

    def begin(self, folder, example):
        self.sock, self.home = f"{folder}/engine/engine.sock", f"{folder}/home"
        os.mkdir(self.home)
        self.env = {"HOME": self.home, "PATH": os.environ["PATH"], "SHELL": "/bin/sh",
                    "PLAYDOWN_ENGINE_HOME": f"{folder}/engine",
                    # Not the real one: nobody listens there.
                    "PLAYDOWN_ENGINE_TELEGRAM": "http://127.0.0.1:9",
                    "PLAYDOWN_ENGINE_UPDATES": "http://127.0.0.1:9", "PLAYDOWN_ENGINE_OPEN": "/usr/bin/false"}
        if example.name in self.of_a_mac and sys.platform != "darwin":
            raise NotThere("as a Mac says it")
        if "fresh" in example.needs:
            self.claude()
        self.on_socket = "socket" in example.needs
        if not example.name.startswith("frozen/"):
            return self.run("start", *example.start)
        self.port, self.lines, self.asked, self.is_open = free_port(), [], 0, False
        os.mkdir(f"{folder}/tailnet")
        tailscale(f"{folder}/tailnet", self.port)
        with open(f"{folder}/tailnet/addresses", "w") as f:
            f.write("127.0.0.1\n")
        self.env.update({"PLAYDOWN_ENGINE_PORT": str(self.port), "PLAYDOWN_ENGINE_TAILNET": f"{folder}/tailnet"})
        self.run("start")
        self.run("remote", "on")
        if "https" in example.needs:
            self.run("remote", "https", "on")
        port, self.port = self.port, None
        self.desktop = Ws(self.connect("/ws?engine=1"))
        self.port = port
        threading.Thread(target=self.listen, daemon=True).start()
        self.tell({"cmd": "state"})

    def claude(self):
        """Claude Code is there, and nobody has logged in."""
        if any(os.path.exists(f"{at}/codex") for at in ("/opt/homebrew/bin", "/usr/local/bin", "/usr/bin")):
            raise NotThere("Codex is installed on this computer")
        os.makedirs(f"{self.home}/.local/bin")
        self.env["PATH"] = f"{self.home}/.local/bin:/usr/bin:/bin"
        with open(os.open(f"{self.home}/.local/bin/claude", os.O_CREAT | os.O_WRONLY, 0o755), "w") as f:
            f.write("""#!/bin/sh\n[ "$*" = "auth status --json" ] && echo '{"loggedIn":false}'\n""")

    def open(self, example):
        """Whoever may only look does so in a folder that is open."""
        if "playdown" in example.needs:
            self.desktop.send(json.dumps({"op": "rpc", "rid": 0, "cmd": "workspace_open",
                                          "args": {"path": f"{self.home}/made"}}).encode())
            until(lambda: self.is_open, "the folder to open")

    def listen(self):
        """What the computer's side is told, as the lines of the "Supervisor
        protocol"."""
        while True:
            try:
                said = json.loads(self.desktop.recv(time.time() + 3600))
            except (OSError, EOFError, ValueError, TypeError):
                return
            if said["ev"] == "remote":
                self.lines.append(said["line"])
            elif said["ev"] == "rpc_result" and said["rid"] == 0:
                self.is_open = True
            elif said["ev"] == "rpc_result" and isinstance(said.get("result"), dict):
                self.lines += said["result"]["lines"]

    def tell(self, line):
        line, self.asked = dict(line), self.asked + 1
        cmd = f"remote_{line.pop('cmd')}"
        self.desktop.send(json.dumps({"op": "rpc", "rid": self.asked, "cmd": cmd, "args": line}).encode())

    def learn(self):
        """What the examples call by a name."""
        if not self.port:
            return {}
        # Without an address until the port is open.
        urls = self.line(lambda e: e["event"] == "urls" and e["urls"])["urls"]
        return {"site": SITE, "run": re.search(r"#t=([0-9a-f]+)", urls[0]["url"])[1]}

    def connect(self, path=None):
        if self.port and not self.on_socket:
            return Remote.connect(self)
        sock = super().connect()
        if path:
            upgrade(sock, path)
        return sock


def until(done, what):
    end = time.time() + SOON
    while not done():
        if time.time() > end:
            raise Differs(f"waited in vain for {what}")
        time.sleep(0.02)


def read_head(sock):
    head = b""
    while not head.endswith(b"\r\n\r\n"):
        byte = sock.recv(1)
        if not byte:
            raise EOFError
        head += byte
    return head.decode()


def upgrade(sock, path):
    sock.sendall(f"GET {path} HTTP/1.1\r\nHost: x\r\nConnection: Upgrade\r\nUpgrade: websocket\r\n"
                 "Sec-WebSocket-Version: 13\r\n"
                 f"Sec-WebSocket-Key: {base64.b64encode(os.urandom(16)).decode()}\r\n\r\n".encode())
    if not read_head(sock).startswith("HTTP/1.1 101"):
        raise Differs(f"no connection on {path}")


def read_http(sock):
    """Status, headers and body of an answer, to the end of the connection."""
    data = b""
    while chunk := sock.recv(65536):
        data += chunk
    sock.close()
    head, _, body = data.partition(b"\r\n\r\n")
    status, *lines = head.decode().split("\r\n")
    headers = dict(line.split(": ", 1) for line in lines)
    return int(status.split()[1]), {k.lower(): v for k, v in headers.items()}, body


# ---- one conversation ----------------------------------------------------------

# The headers a client goes by. With the usual one of its body left out:
# JSON is `application/json` that no cache keeps, a text is `text/plain`.
HEADERS = ("content-type", "cache-control", "set-cookie", "etag", "accept-ranges", "content-range")


class Talk:
    chats = None                        # read when the first one comes

    def __init__(self, target, example, record):
        self.target, self.example, self.record = target, example, record
        self.known = dict(target.known)
        self.http, self.ws, self.cookies = {}, {}, {}

    def run(self):
        for step in self.example.steps:
            if not isinstance(step, Step):
                continue
            try:
                if step.who == "computer":
                    self.computer(step)
                elif step.who == "demo":
                    self.target.act(step.text)
                elif step.sent:
                    self.send(step)
                else:
                    self.answer(step)
            except (Differs, EOFError, OSError, ValueError) as e:
                what = "the connection was closed" if isinstance(e, EOFError) else e
                raise Differs(f"{self.example.path}:{step.number}: {what}") from None

    # What is sent.

    def send(self, step):
        first, _, rest = step.text.partition("\n")
        if request := re.fullmatch(r"(GET|POST|WS) (\S+)( .*)?", first):
            return self.request(step.who, request[1], request[2], f"{(request[3] or '').strip()}\n{rest}".strip("\n"))
        ws = self.ws[step.who]
        if step.text == "close":
            ws.sock.close()
            del self.ws[step.who]
        elif step.text.startswith("bytes "):
            ws.send(json.loads(step.text[len("bytes "):]).encode(), binary=True)
        elif step.text.startswith("text "):
            ws.send(json.loads(step.text[len("text "):]).encode())
        else:
            ws.send(json.dumps(fill(json.loads(step.text), self.known)).encode())

    def request(self, who, method, path, rest):
        headers, body = http_parts(rest)
        path = fill(path, self.known) if self.known.get("full") else fill(path.replace("?dt=${full}", ""), self.known)
        sent = {"Host": "localhost", "Connection": "close"}
        if who == "browser":
            # What a browser adds on the HTTPS address, and Tailscale after it.
            sent.update({"Host": SITE, "Origin": f"https://{SITE}", "X-Forwarded-Proto": "https"})
            if self.cookies:
                sent["Cookie"] = "; ".join(f"{k}={v}" for k, v in self.cookies.items())
        if method == "WS":
            sent.update({"Connection": "Upgrade", "Upgrade": "websocket", "Sec-WebSocket-Version": "13",
                         "Sec-WebSocket-Key": base64.b64encode(os.urandom(16)).decode()})
        data = b""
        if body:
            data = fill(json.loads(body), self.known) if body[0] in "{[" else json.loads(body)
            if path == "/pair" and isinstance(data, dict) and {"code", "nonce"} <= set(data):
                # The digits an app shows while it waits: it makes them itself.
                plain = re.sub(r"[^A-Z0-9]", "", data["code"].upper())
                digest = hashlib.sha256(f"{plain}:{data['nonce']}".encode()).digest()
                self.known["confirm"] = "%06d" % (int.from_bytes(digest[:4], "big") % 1_000_000)
            data = (data if isinstance(data, str) else json.dumps(data)).encode()
            sent.update({"Content-Type": "application/json"})
        if method == "POST":
            sent["Content-Length"] = str(len(data))
        sent = {**{k.lower(): v for k, v in sent.items()}, **{k: fill(v, self.known) for k, v in headers.items()}}
        sock = self.target.connect()
        sock.settimeout(SOON)
        sock.sendall("".join([f"{'GET' if method == 'WS' else method} {path} HTTP/1.1\r\n",
                              *(f"{k}: {v}\r\n" for k, v in sent.items()), "\r\n"]).encode() + data)
        self.http[who] = (sock, method == "WS")

    # What comes back.

    @classmethod
    def look(cls, event):
        """A chat in whatever came is like the recorded ones."""
        if event.get("ev") in ("ui", "ui_page", "sessions"):
            cls.chats = cls.chats or Chats()
            cls.chats.hold(event)

    def answer(self, step):
        if step.text in ("nothing", "closed"):
            return self.no_more(step)
        if step.text[0].isdigit():
            return self.status(step)
        ws = self.ws[step.who]
        if step.text.startswith("bytes "):
            want = json.loads(step.text[len("bytes "):])
            got = b""
            while len(got) < len(want.encode()):
                piece = ws.recv(time.time() + SOON)
                if not isinstance(piece, bytes):
                    raise Differs(f"{piece!r} instead of bytes")
                got += piece
            if got != want.encode():
                raise Differs(f"{got!r} instead of {want!r}")
            return
        # What `hello` has to say is in the examples about it.
        want = {"ev": "hello"} if step.text == "hello" else json.loads(step.text)
        kind = kind_of({**want, "node": fill(want["node"], self.known)} if "node" in want else want)
        end, near = time.time() + SOON, None
        while True:
            got = ws.recv(end)
            if got is None:
                raise near or Differs(f"waited in vain for {kind}")
            got = json.loads(got)
            self.look(got)
            first, ws.first = ws.first, False
            if got.get("ev") == "rpc_result" and "cid" not in want:
                # Playdown's own number for the connection that asked. It means
                # nothing to a client (CONTRACT.md, K4.2).
                got.pop("cid", None)
            if kind_of(got) == kind:
                if kind not in LISTS:
                    break
                known = dict(self.known)
                try:
                    match(want, got, known)
                    break
                except Differs as e:
                    near = e
            elif first or not comes_by_itself(got):
                raise Differs(f"{short(got)} instead of {kind}")
        if step.text != "hello":
            self.compare(step, want, got)

    def no_more(self, step):
        ws = self.ws[step.who]
        end = time.time() + (QUIET if step.text == "nothing" else SOON)
        while True:
            try:
                got = ws.recv(end)
            except EOFError:
                if step.text == "closed":
                    del self.ws[step.who]
                    return
                raise
            if got is None:
                if step.text == "closed":
                    raise Differs("the connection is still open")
                return
            if isinstance(got, bytes) or not comes_by_itself(json.loads(got)):
                raise Differs(f"{short(got)} instead of {step.text}")
            self.look(json.loads(got))

    def status(self, step):
        sock, is_ws = self.http.pop(step.who)
        first, _, rest = step.text.partition("\n")
        want_status, _, tail = first.partition(" ")
        want_headers, want_body = http_parts(f"{tail}\n{rest}".strip("\n"))
        if is_ws:
            head = read_head(sock)
            status = int(head.split()[1])
            if status == 101:
                if want_status != "101" and not self.record:
                    raise Differs(f"101 instead of {want_status}")
                step.text = "101"
                self.ws[step.who] = Ws(sock)
                return
            headers = {k.lower(): v for k, v in (l.split(": ", 1) for l in head.split("\r\n")[1:] if l)}
            body = b""
            while len(body) < int(headers.get("content-length", 0)):
                body += sock.recv(65536)
            sock.close()
        else:
            status, headers, body = read_http(sock)
        if step.who == "browser" and "set-cookie" in headers:
            name, _, value = headers["set-cookie"].split(";")[0].partition("=")
            self.cookies[name] = value
            if "Max-Age=0" in headers["set-cookie"]:
                del self.cookies[name]
        shown = {k: headers[k] for k in HEADERS if k in headers}
        kind = shown.get("content-type")
        if kind == "application/json" and shown.get("cache-control") == "no-store":
            del shown["content-type"], shown["cache-control"]
            got_body = json.loads(body)
        elif want_body == "(any)":
            got_body = None
        else:
            got_body = body.decode()
            if kind == "text/plain; charset=utf-8":
                del shown["content-type"]
        if self.record:
            lines = [f"{k}: {self.keep(want_headers.get(k), v)}" for k, v in shown.items()]
            if want_body == "(any)":
                lines.append("(any)")
            elif got_body != "":
                lines += dumps(self.keep(json.loads(want_body) if want_body else None, got_body)).split("\n")
            step.text = str(status) if not lines else f"{status} {lines[0]}" if len(lines) == 1 and not shown \
                else "\n".join([str(status), *lines])
            return
        if str(status) != want_status:
            raise Differs(f"{status} {short(body.decode(errors='replace'))} instead of {want_status}")
        match(want_headers, shown, self.known, where="the headers")
        if want_body == "(any)":
            if not body:
                raise Differs("without a body")
        else:
            match(json.loads(want_body) if want_body else "", got_body, self.known, where="the body")

    def computer(self, step):
        if step.sent:
            return self.target.tell(fill(json.loads(step.text), self.known))
        want, near = json.loads(step.text), []

        def is_it(line):
            if line["event"] != want["event"]:
                return False
            known = dict(self.known)
            try:
                # This side may grow (K6): what stands here has to be in it.
                match(want, line, known, more=True, where="the line")
            except Differs as e:
                near.append(str(e))
                return False
            self.known = known
            return True
        try:
            got = self.target.line(is_it)
        except Differs as e:
            raise Differs(near[-1] if near else e) from None
        if self.record:
            step.text = dumps(self.keep(want, got))

    # Recording.

    def compare(self, step, want, got):
        if self.record:
            step.text = dumps(self.keep(want, got))
        else:
            match(want, got, self.known)

    def keep(self, want, got):
        """What came, as it is written down: a hole stays a hole, and a value
        that is known by a name is written as that name."""
        if isinstance(want, str) and HOLE.search(want):
            match(want, got, self.known)
            return want
        if isinstance(got, dict):
            want = want if isinstance(want, dict) else {}
            first = [k for k in ("ev", "event") if k in got]
            return {k: self.keep(want.get(k), got[k]) for k in first + [k for k in got if k not in first]}
        if isinstance(got, list):
            want = want if isinstance(want, list) and len(want) == len(got) else [None] * len(got)
            return [self.keep(a, b) for a, b in zip(want, got)]
        if isinstance(got, str):
            for name, value in sorted(self.known.items(), key=lambda kv: -len(str(kv[1]))):
                if isinstance(value, str) and len(value) >= 6:
                    got = got.replace(value, f"${{{name}}}")
        return got


def dumps(value):
    line = json.dumps(value, ensure_ascii=False)
    return line if len(line) <= 110 else json.dumps(value, ensure_ascii=False, indent=2)


# ---- all of them -----------------------------------------------------------------

TARGETS = {"remote": Remote, "engine": Engine, "real": Real}


def started(kind, program, folder, example):
    """Nothing of it stays when it does not get to its end."""
    target = kind.__new__(kind)
    try:
        target.__init__(program, folder, example)
    except BaseException:
        target.stop()
        raise
    return target


def one(kind, program, example, record):
    lacks = example.needs - kind.has
    if lacks:
        return "SKIP", f"needs {' and '.join(sorted(lacks))}"
    folder = os.path.realpath(tempfile.mkdtemp(prefix="pdc.", dir="/tmp"))
    target = None
    try:
        try:
            target = started(kind, program, folder, example)
            for name, access in (("full", "full"), ("view", "view")):
                if example.uses(name):
                    target.known[name] = target.pair(access)
            if example.uses("echo"):
                target.known["echo"] = Echo().address
            example.prepare(target.home)
            target.open(example)
            Talk(target, example, record).run()
        finally:
            if target:
                target.stop()
    except NotThere as e:
        shutil.rmtree(folder)
        return "SKIP", str(e)
    except Differs as e:
        return "FAIL", f"{e}\n     its folder: {folder}"
    if record:
        example.write()
    shutil.rmtree(folder)
    return "PASS", ""


def check(kind, program, wanted, record):
    paths = sorted(os.path.join(at, f) for at, _, files in os.walk(HERE) for f in files
                   if f.endswith(".txt") and at != CHATS)
    if wanted:
        paths = [p for p in paths if any(os.path.abspath(w) == p for w in wanted)]
    if not paths or (wanted and len(paths) != len(set(wanted))):
        raise SystemExit("not an example: " + " ".join(wanted))
    examples = [Example(p) for p in paths]
    with ThreadPoolExecutor(AT_ONCE) as pool:
        results = list(pool.map(lambda e: one(kind, os.path.abspath(program), e, record), examples))
    for example, (result, why) in zip(examples, results):
        print(result, example.name + (f": {why}" if why else ""))
    count = lambda what: sum(r == what for r, _ in results)
    print(f"{count('PASS')} passed, {count('FAIL')} failed, {count('SKIP')} left out")
    return 1 if count("FAIL") else 0


def frozen():
    """Every frozen example is still what it was: as on `main`, or when it is
    not there yet, as it was first added."""
    def git(*args):
        return subprocess.run(["git", "-C", HERE, *args], capture_output=True, text=True, check=True).stdout
    where = os.path.relpath(os.path.join(HERE, "frozen"), os.path.realpath(git("rev-parse", "--show-toplevel").strip()))

    def files(ref):
        return {path: info.split()[2] for info, path in
                (line.split("\t") for line in git("ls-tree", "-r", "--full-tree", ref, "--", where).splitlines())}
    try:
        was, since = files("origin/main"), "origin/main..HEAD"
    except subprocess.CalledProcessError:
        print("origin/main is not here: held against the first version of each file")
        was, since = {}, "HEAD"
    added = {}
    # Newest first, so the last one seen of a file is where it was added.
    for line in git("log", "--no-renames", "--diff-filter=A", "--raw", "--no-abbrev", "--format=", since, "--", f":/{where}").splitlines():
        info, path = line.split("\t")
        added[path] = info.split()[3]
    was, now = {**added, **was}, files("HEAD")
    bad = [f"{path}: {'changed' if path in now else 'gone'}" for path in sorted(was) if now.get(path) != was[path]]
    print("\n".join(bad) or f"{len(now)} frozen examples, none changed")
    if bad:
        print("The app and the browser page that people have rely on these (CONTRACT.md, K9).")
    return 1 if bad else 0


if __name__ == "__main__":
    args = [a for a in sys.argv[1:] if a != "--record"]
    if args == ["frozen"]:
        sys.exit(frozen())
    if len(args) < 2 or args[0] not in TARGETS:
        sys.exit(__doc__)
    recording = "--record" in sys.argv
    if recording and len(args) < 3:
        sys.exit("--record needs the examples to write")
    sys.exit(check(TARGETS[args[0]], args[1], args[2:], recording))
