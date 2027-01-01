#!/usr/bin/env python3
"""U10: a day of work with remote access on. The engine may not take more and
more: at the end at most 5 MB more than after the first hour.

    cargo build --release --features demo
    tests/long_run.py <playdown-engine>                          24 hours, a round every minute
    tests/long_run.py <playdown-engine> --hours 1 --every 0      shorter, one round after the other

Not in CI: it is for a computer of one's own (PLAN 5.3). A round is what people
do: terminals that print much, chats that answer and that rest, phones that come
and go or fall asleep, files, and two Members of which one starts again now and
then. After each round everything of it is closed, and the engine is read when
it has nothing to do: its memory, its open files and what it has started.

The time is cut in 24 parts, and the last one is held against the first: the
middle value of each. Before the first one every chat is made as long as what is
kept of one (100 turns), or it would still grow for hours. The Master may take what U5 and U8 may together, and the
Member that stays what U5 and U9 may. A shorter run does more in an hour than a
person does in a day, but does not show what only time does.

Everything is in a temporary folder, with a made-up Claude Code and a made-up
Tailscale. Standard library only.
"""
import json, os, signal, socket, statistics, subprocess, sys, time

from memory import IDLE_CPU, MB, Chats, Client, Engine, all_of, ended, for_phones, join, used

PARTS = 24
MORE = 5 * MB               # how much more at the end than after the first part
MORE_FILES = 3              # the same for open files
LIMITS = {"master": 115 * MB, "member": 103 * MB}
RESTS_AFTER = 60            # seconds until a chat's process is stopped: 30 minutes in real life
STARTS_AGAIN = 10           # rounds between two starts of the other Member
TURNS = 100                 # that are kept of a chat


def open_files(pid):
    if sys.platform != "darwin":
        return len(os.listdir(f"/proc/{pid}/fd"))
    rows = subprocess.run(["lsof", "-n", "-P", "-p", str(pid), "-Ff"], capture_output=True, text=True).stdout
    return sum(row[1:].isdigit() for row in rows.splitlines())


class Watcher(Client):
    """A client that stays, and knows how long each chat is."""

    def __init__(self, ws):
        super().__init__(ws)
        self.long = {}

    def read(self):
        said = super().read()
        if said["ev"] == "ui" and "n" in said:
            self.long[said.get("node"), said["id"]] = said["n"]
        return said

    def looks_at(self, chat, node=None):
        self.say({"op": "ui_attach", "id": chat, "v": 2, "have": []}, node)
        self.until(lambda e: e["ev"] == "ui" and e["id"] == chat)

    def answered(self, chat, turns):
        """Read until the chat has so many turns, and the last one is over."""
        self.until(lambda e: e["ev"] == "ui" and e["id"] == chat and e.get("n") == turns and any(
            turn["ix"] == turns - 1 and turn["d"] for turn in e["turns"]))


class Day:
    def __init__(self, program):
        self.rests = {"PLAYDOWN_ENGINE_REST_MS": str(RESTS_AFTER * 1000)}
        self.master = Engine(program, env=self.rests)
        try:
            self.prepare()
        except BaseException:
            self.master.stop()
            raise

    def prepare(self):
        master = self.master
        master.run("remote", "on")
        self.desktop = Watcher(master.connect())
        self.link = for_phones(self.desktop) + "&engine=1"
        self.chats = Chats(master, 5, 20_000, 4)
        self.member = Engine(master.program, env=self.rests)
        master.others.append(self.member)
        self.other = master.another()
        self.far = Chats(self.member, 5, 20_000, 1)
        self.node = join(self.desktop, self.far)
        self.other_node = join(self.desktop, Client(self.other.connect()))
        self.desktop.ask("nodes_watch", on=True)
        self.phone = self.new_phone()
        for client in (self.desktop, self.phone):
            for chat in self.chats.ids:
                client.looks_at(chat)
        self.phone.looks_at(self.far.ids[0], self.node)
        for engine in (master, self.member):
            os.makedirs(f"{engine.home}/files")
            for n in range(200):
                open(f"{engine.home}/files/{n}.txt", "w").close()
            with open(f"{engine.home}/files/a.png", "wb") as f:
                f.write(os.urandom(5 * MB))
        for number in range(TURNS):
            for chat in self.chats.ids:
                self.talk_in(chat, number)
            self.talk_there()
            self.catch_up()

    def catch_up(self):
        """Read what came for those that stay and that nobody asked for: whoever
        does not read is cut off."""
        for client in (self.desktop, self.phone, self.chats, self.far):
            client.say({"op": "ping"})
            client.until(lambda e: e["ev"] == "pong")
            client.early.clear()

    def someone(self, *where):
        """A client that sees the Members too: of a Desktop, or over the port."""
        client = Watcher(self.master.connect(*where))
        client.ask("nodes_watch", on=True)
        self.is_there(client, self.node)
        return client

    def new_phone(self):
        return self.someone(self.link, self.master.port)

    @staticmethod
    def is_there(client, node):
        client.until(lambda e: e["ev"] == "nodes" and any(
            n["node"] == node and n["status"] == "online" for n in e["nodes"]))

    # ---- a round -------------------------------------------------------------

    def round(self, number):
        asleep = self.new_phone()
        self.terminals(asleep)
        self.talk(number)
        self.look_back()
        self.files(None, self.master.home)
        self.files(self.node, self.member.home)
        self.come_and_go()
        self.catch_up()
        if number % STARTS_AGAIN == STARTS_AGAIN - 1:
            self.other.ends()
            self.other.start()
            self.is_there(self.desktop, self.other_node)
        asleep.ws.sock.close()
        self.catch_up()

    def terminals(self, asleep):
        """Three here and one on the Member, that print a few MB."""
        here = [self.chats.open() for _ in range(3)]
        far = self.far.open()
        watch = [self.new_phone() for _ in range(2)]
        for client in [*watch, asleep]:
            for term in here:
                client.say({"op": "attach", "id": term})
            client.say({"op": "attach", "id": far}, self.node)
        for term in here:
            self.chats.much(term, 8)
        self.far.much(far, 8)
        all_of(lambda client: ended(client.ws, [*here, (self.node, far)], b"END\r\n"), watch)
        for term in here:
            self.chats.close(term)
        self.far.close(far)
        for client in watch:
            client.ws.sock.close()

    def talk(self, number):
        """One chat in every round, one in turn (the others rest), and the one of the Member."""
        for chat in {self.chats.ids[0], self.chats.ids[1 + number % 3]}:
            self.talk_in(chat, number)
        self.talk_there()

    def talk_in(self, chat, number):
        turns = self.desktop.long[None, chat] + 1
        self.desktop.say({"op": "ui_send", "id": chat, "text": "write 100000" if number % 2 else "run echo hello"})
        if number % 2 == 0:
            self.allow(self.desktop, chat)
        for client in (self.desktop, self.phone):
            client.answered(chat, turns)

    def talk_there(self):
        chat = self.far.ids[0]
        turns = self.phone.long[self.node, chat] + 1
        self.phone.say({"op": "ui_send", "id": chat, "text": "write 100000"}, self.node)
        self.phone.answered(chat, turns)

    @staticmethod
    def allow(client, chat):
        def asks(said):
            return said["ev"] == "sessions" and "node" not in said and next(
                (row["pv"]["r"] for row in said["sessions"] if row["id"] == chat and row.get("pv")), None)
        client.say({"op": "ui_allow", "id": chat, "req": client.until(asks)})

    def look_back(self):
        """Someone new, who goes back to where the chats began."""
        client = self.new_phone()
        client.ask("client_limits", size="long")
        for chat in self.chats.ids:
            client.looks_at(chat)
            client.say({"op": "ui_page", "id": chat, "before": client.long[None, chat] - 5, "n": 50})
            client.until(lambda e: e["ev"] == "ui_page")
        client.ws.sock.close()

    def files(self, node, home):
        client, folder = self.someone(), f"{home}/files"
        client.ask("list_dir_tree", node, path=folder)
        client.ask("search_in_files", node, root=folder, query="nowhere")
        client.ask("read_image_data_url", node, path=f"{folder}/a.png")
        if not node:
            client.ask("fs_watch", path=folder)
            client.ask("write_file", path=f"{folder}/0.txt", contents="a line of a text\n" * 50_000)
            client.ask("read_file", path=f"{folder}/0.txt")
            client.ask("git_status", root=folder)
        client.ws.sock.close()

    def come_and_go(self):
        for _ in range(30):
            ws = self.master.connect(self.link, self.master.port)
            ws.send(b'{"op":"ping"}')
            ws.recv(time.time() + 10)
            ws.sock.close()
        with socket.create_connection(("127.0.0.1", self.master.port), 10) as sock:
            sock.sendall(b"GET / HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n")
            while sock.recv(65536):
                pass


class Kept:
    """What was read of one engine after each round of a part."""

    def __init__(self, name, engine):
        self.name, self.engine, self.parts = name, engine, []
        self.memory, self.files, self.zombies = [], [], []

    def read(self):
        self.memory.append(self.engine.process.now())
        self.files.append(open_files(self.engine.pid))
        self.zombies += [child for child in self.engine.children() if "Z" in child[1]]

    def part_ends(self):
        self.parts.append((statistics.median(self.memory), statistics.median(self.files)))
        self.memory, self.files = [], []
        return f"{self.parts[-1][0] / MB:8.1f} {self.engine.process.highest() / MB:8.1f} {self.parts[-1][1]:6g}"

    def wrong(self):
        (memory, files), (memory_now, files_now) = self.parts[0], self.parts[-1]
        top, limit = self.engine.process.highest(), LIMITS[self.name]
        return [f"{self.name}: {why}" for bad, why in (
            (top > limit, f"takes {top / MB:.1f} MB, more than {limit / MB:g}"),
            (memory_now > memory + MORE, f"grew from {memory / MB:.1f} to {memory_now / MB:.1f} MB"),
            (files_now > files + MORE_FILES, f"has {files_now:g} open files, and had {files:g}"),
            (self.zombies, f"{len(self.zombies)} zombies: {self.zombies[:3]}")) if bad]


def at_rest(engines):
    """Wait until they have nothing to do."""
    end = time.time() + 15
    while any(used(engine, 0.5) > IDLE_CPU for engine in engines) and time.time() < end:
        pass


def run(program, hours, every):
    day = Day(program)
    try:
        kept = [Kept("master", day.master), Kept("member", day.member)]
        print(f"{'':10} {'Master, MB':>17} {'open':>6} {'Member, MB':>17} {'open':>6}")
        print(f"{'part':4} {'rounds':>5} {'at rest':>8} {'highest':>8} {'files':>6} {'at rest':>8} {'highest':>8} {'files':>6}", flush=True)
        start, rounds = time.time(), 0
        for part in range(1, PARTS + 1):
            ends, once = start + part * hours * 3600 / PARTS, False
            while time.time() < ends or not once:
                began, once = time.time(), True
                day.round(rounds)
                rounds += 1
                at_rest([one.engine for one in kept])
                for one in kept:
                    one.read()
                time.sleep(max(0, began + every - time.time()))
            print(f"{part:4} {rounds:5}  {' '.join(one.part_ends() for one in kept)}", flush=True)
        wrong = [why for one in kept for why in one.wrong()]
    finally:
        day.master.stop()
    print("; ".join(wrong) or "ok")
    return not wrong


if __name__ == "__main__":
    args, options = sys.argv[1:], {"--hours": 24.0, "--every": 60.0}
    for name in options:
        if name in args:
            at = args.index(name)
            options[name] = float(args[at + 1])
            del args[at:at + 2]
    if len(args) != 1:
        sys.exit(__doc__)
    # Ended from outside, it still ends what it started.
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(1))
    sys.exit(0 if run(os.path.abspath(args[0]), options["--hours"], options["--every"]) else 1)
