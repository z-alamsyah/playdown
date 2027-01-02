#!/usr/bin/env python3
"""A chat with the real OpenCode, through the engine, as a client sees it.

    try_it.py <playdown-engine with the demo in it> <model> [chats|rest|ends|memory ...]

By hand only, before a release or when OpenCode has a new version: it asks a real
model. The engine and the agent have folders of their own, which are removed. Of
the person's OpenCode only the login is used, through a link.
"""
import json, os, shutil, signal, subprocess, sys, tempfile, threading, time
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent.parent.parent / "contract"))
import check  # noqa: E402

ASKS = {"permission": {"edit": "ask", "bash": "ask"}}


def until(done, what, seconds=120):
    end = time.time() + seconds
    while time.time() < end:
        found = done()
        if found:
            return found
        time.sleep(0.05)
    raise SystemExit(f"waited in vain: {what}")


def processes():
    """pid: (parent, rss in KB, command)"""
    said = subprocess.run(["ps", "-axo", "pid=,ppid=,rss=,command="], capture_output=True, text=True).stdout
    rows = [line.split(None, 3) for line in said.splitlines()]
    return {int(r[0]): (int(r[1]), int(r[2]), r[3]) for r in rows if len(r) == 4}


class Engine:
    def __init__(self, program, model, **more):
        self.program, self.model = os.path.abspath(program), model
        self.folder = Path(os.path.realpath(tempfile.mkdtemp(prefix="pdt.", dir="/tmp")))
        own = {f"XDG_{kind}_HOME": self.folder / kind.lower() for kind in ("CONFIG", "DATA", "STATE")}
        # The list of models comes later the first time.
        own["XDG_CACHE_HOME"] = Path.home() / ".cache"
        (self.folder / "data/opencode").mkdir(parents=True)
        (self.folder / "data/opencode/auth.json").symlink_to(Path.home() / ".local/share/opencode/auth.json")
        self.work = self.folder / "home/work"
        self.work.mkdir(parents=True)
        (self.work / "opencode.json").write_text(json.dumps(ASKS))
        # Agents have what the shell of the person has.
        said = {"PATH": os.environ["PATH"], **own}
        (self.folder / "home/.profile").write_text("".join(f'export {name}="{value}"\n' for name, value in said.items()))
        port = check.free_port()
        (self.folder / "net").mkdir()
        check.tailscale(str(self.folder / "net"), port)
        self.env = {"PATH": os.environ["PATH"], "HOME": str(self.folder / "home"), "SHELL": "/bin/sh",
                    "PLAYDOWN_ENGINE_HOME": str(self.folder / "engine"), "PLAYDOWN_ENGINE_PORT": str(port),
                    "PLAYDOWN_ENGINE_TAILNET": str(self.folder / "net"), "PLAYDOWN_ENGINE_UPDATES": "http://127.0.0.1:9", **more}
        subprocess.run([self.program, "start"], env=self.env, check=True, capture_output=True, timeout=30)
        sock = check.socket.socket(check.socket.AF_UNIX)
        sock.connect(str(self.folder / "engine/engine.sock"))
        check.upgrade(sock, "/ws?engine=1")
        self.ws, self.rid = check.Ws(sock), 0
        self.answers, self.rows, self.infos, self.chats = {}, {}, {}, {}
        threading.Thread(target=self.listen, daemon=True).start()
        said = subprocess.run([self.program, "status", "--json"], env=self.env, capture_output=True, text=True, timeout=30).stdout
        self.pid = json.loads(said)["pid"]
        self.place = self.ask("workspace_open", path=str(self.work))["ws"]

    def listen(self):
        while True:
            try:
                said = json.loads(self.ws.recv(time.time() + 3600))
            except (OSError, EOFError, ValueError, TypeError):
                return
            kind, id = said["ev"], said.get("id")
            if kind == "rpc_result":
                self.answers[said["rid"]] = said
            elif kind == "sessions":
                self.rows = {row["id"]: row for row in said["sessions"]}
            elif kind == "session_info":
                self.infos[id] = said
            elif kind == "ui":
                chat = self.chats.setdefault(id, {"meta": {}, "turns": {}, "pending": []})
                chat["meta"].update(said.get("meta") or {})
                chat["pending"] = said.get("pending", chat["pending"])
                first = said.get("offset", 0) + said.get("from", 0)
                if "turns" in said:
                    chat["turns"] = {ix: t for ix, t in chat["turns"].items() if ix < first}
                    chat["turns"].update({first + at: turn for at, turn in enumerate(said["turns"])})

    def say(self, **what):
        self.ws.send(json.dumps(what).encode())

    def ask(self, cmd, **args):
        self.rid += 1
        rid = self.rid
        self.say(op="rpc", rid=rid, cmd=cmd, args=args)
        said = until(lambda: self.answers.pop(rid, None), cmd)
        if not said["ok"]:
            raise SystemExit(f"{cmd}: {said['error']}")
        return said["result"]

    def chat(self, **more):
        began = time.time()
        id = self.ask("chat_open", ws=self.place, agent="opencode", **more)["id"]
        self.say(op="ui_attach", id=id)
        until(lambda: self.chats.get(id, {}).get("meta", {}).get("models") and self.rests(id), "what it offers")
        return id, time.time() - began

    def rests(self, id):
        chat = self.chats[id]
        turns = chat["turns"]
        return chat["meta"]["st"] in ("idle", "done") and (not turns or turns[max(turns)]["d"])

    def sends(self, id, text):
        count = len(self.chats[id]["turns"])
        self.say(op="ui_send", id=id, text=text)
        until(lambda: len(self.chats[id]["turns"]) > count, "the turn")

    def talks(self, id, text, answer="ui_allow"):
        """The rows of the turn. Everything that it asks for gets `answer`."""
        self.sends(id, text)
        done = set()

        def over():
            for ask in self.chats[id]["pending"]:
                if ask["r"] not in done:
                    done.add(ask["r"])
                    self.say(op=answer, id=id, req=ask["r"])
            return self.rests(id)
        until(over, f"the answer to {text!r}")
        turns = self.chats[id]["turns"]
        return turns[max(turns)]["rows"], len(done)

    def family(self):
        """What runs of agents: all below the engine."""
        all, found = processes(), {self.pid}
        while True:
            more = {pid for pid, (parent, *_) in all.items() if parent in found} - found
            if not more:
                return {pid: all[pid] for pid in found - {self.pid} if pid in all}
            found |= more

    def end(self):
        subprocess.run([self.program, "stop"], env=self.env, capture_output=True, timeout=30)
        shutil.rmtree(self.folder, ignore_errors=True)


def short(rows):
    return [(r["t"], r.get("n") or r.get("l") or "", (r.get("v") or "") + " " + str(r.get("d") or r.get("x") or "")[:70]) for r in rows]


def gone(pids, what):
    until(lambda: not [pid for pid in pids if pid in processes()], f"{what}: {[processes().get(p) for p in pids]}", 8)
    print(f"  {what}: nothing of {len(pids)} processes stays")


def chats(program, model):
    """Tools, a question, a stop, other settings, and going on with a past one."""
    e = Engine(program, model)
    try:
        print("  agents:", e.ask("agents_list"))
        id, took = e.chat(model=model)
        meta = e.chats[id]["meta"]
        print(f"  ready after {took:.1f} s; model {meta['modelName']!r}, mode {meta['mode']!r}, modes {[m[1] for m in meta['modes']]}, "
              f"levels {[l[1] for l in meta['levels']]}, {len(meta['models'])} models, {e.infos[id]}")
        assert e.rows[id]["label"] == "OpenCode" and meta["model"] == model and not meta["err"]
        rows, asked = e.talks(id, "Write the file notes.txt with the lines one, two, three. Then change two to TWO. Then run `wc -l notes.txt`. Then say done.")
        print("  asked", asked, "times:", *short(rows), sep="\n    ")
        assert asked >= 2 and "TWO" in (e.work / "notes.txt").read_text()
        rows, asked = e.talks(id, "Run `touch never.txt` with your shell tool. If it is refused, do not try again.", "ui_deny")
        print("  refused:", *short(rows), sep="\n    ")
        assert asked and not (e.work / "never.txt").exists()
        e.sends(id, "Count from 1 to 400 in words, one on each line. Use no tools.")
        until(lambda: any(r["t"] == "text" for r in e.chats[id]["turns"][2]["rows"]), "its first words")
        began = time.time()
        e.say(op="ui_interrupt", id=id)
        until(lambda: e.rests(id), "the stop")
        print(f"  stopped after {time.time() - began:.1f} s")
        e.say(op="ui_mode", id=id, mode="plan")
        e.say(op="ui_effort", id=id, level="high")
        until(lambda: e.chats[id]["meta"]["mode"] == "plan" and e.chats[id]["meta"]["effort"] == "high", "the settings")
        rows, _ = e.talks(id, "Answer with one word: what is the capital of France?")
        print("  in plan mode:", *short(rows), sep="\n    ")
        count, session = len(e.chats[id]["turns"]), e.chats[id]["meta"]["sid"]
        detail = e.ask("session_detail", id=id)
        print("  detail:", {k: v for k, v in detail["agent"].items() if k != "session_id"}, "title:", e.rows[id].get("title"))
        pids = set(e.family())
        e.say(op="close", id=id)
        gone(pids, "closed")
        past = e.ask("chat_past", agent="opencode", ws=e.place)
        print("  past:", [(one["title"], one["at"] and time.strftime("%F %T", time.localtime(one["at"] / 1000))) for one in past["items"]])
        assert past["items"][0]["id"] == session and not e.family()
        again, took = e.chat(resume=session, cwd=str(e.work))
        until(lambda: len(e.chats[again]["turns"]) == count, f"{count} turns, there are {len(e.chats[again]['turns'])}", 20)
        print(f"  there again after {took:.1f} s, with {count} turns; the first:", *short(e.chats[again]["turns"][0]["rows"]), sep="\n    ")
        rows, _ = e.talks(again, "Which file did I have you write first? Answer with its name only.")
        print("  it knows:", *short(rows), sep="\n    ")
        assert any("notes.txt" in str(r.get("x")) for r in rows)
    finally:
        e.end()


def rest(program, model):
    """It is ended when there is nothing to do, and goes on with the next message."""
    e = Engine(program, model, PLAYDOWN_ENGINE_REST_MS="3000")
    try:
        id, _ = e.chat(model=model)
        e.talks(id, "Remember the number 4711. Answer with ok.")
        began = time.time()
        until(lambda: not e.family(), "it to rest", 30)
        print(f"  ended {time.time() - began:.1f} s after its last word")
        rows, _ = e.talks(id, "Which number? Answer with the number only.")
        print("  then:", *short(rows), sep="\n    ")
        assert any("4711" in str(r.get("x")) for r in rows) and len(e.chats[id]["turns"]) == 2
        # A command makes it start something more, which is its own.
        rows, asked = e.talks(id, "Run `echo 5` with your shell tool, then say done.")
        print("  a command:", *short(rows), sep="\n    ")
        began, family = time.time(), e.family()
        until(lambda: not e.family(), "it to rest again", 30)
        gone(set(family), f"ended after {time.time() - began:.1f} s")
    finally:
        e.end()


def ends(program, model):
    """The engine is stopped, and killed, while it works; the agent is killed."""
    for how in ("stop", "kill", "agent"):
        e = Engine(program, model)
        try:
            id, _ = e.chat(model=model)
            e.sends(id, "Run `sleep 300` with your shell tool, in the foreground.")
            ask = until(lambda: e.chats[id]["pending"], "its question")[0]
            e.say(op="ui_allow", id=id, req=ask["r"])
            until(lambda: any("sleep 300" in c for _, _, c in e.family().values()), "the command")
            family = e.family()
            if how == "stop":
                subprocess.run([e.program, "stop"], env=e.env, check=True, capture_output=True, timeout=30)
            elif how == "kill":
                os.kill(e.pid, signal.SIGKILL)
            else:
                os.kill(next(pid for pid, (parent, *_) in family.items() if parent == e.pid), signal.SIGKILL)
                until(lambda: e.infos[id].get("failed"), "that it is said")
                print("  ", short(e.chats[id]["turns"][0]["rows"])[-1])
            gone(set(family), {"stop": "engine stopped", "kill": "engine killed", "agent": "agent killed"}[how])
        finally:
            e.end()


def memory(program, model):
    """What one chat takes, and six."""
    e = Engine(program, model)
    try:
        for many in (1, 6):
            while len(e.chats) < many:
                e.chat(model=model)
            time.sleep(3)
            family = e.family()
            new = sum(rss for _, rss, _ in family.values()) / 1024
            for id in list(e.chats):
                e.talks(id, "Say ok. Use no tools.")
            family = e.family()
            print(f"  {many} chats: {new:.0f} MB before a message, {sum(rss for _, rss, _ in family.values()) / 1024:.0f} MB after, "
                  f"{len(family)} processes; the engine {processes()[e.pid][1] / 1024:.0f} MB")
    finally:
        e.end()


if __name__ == "__main__":
    if len(sys.argv) < 3:
        sys.exit(__doc__)
    for name in sys.argv[3:] or ("chats", "rest", "ends", "memory"):
        print(f"{name}: {globals()[name].__doc__}", flush=True)
        globals()[name](sys.argv[1], sys.argv[2])
    print("all of it is fine")
