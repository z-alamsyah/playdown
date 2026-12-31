#!/usr/bin/env python3
"""How long the engine takes for what a person waits for.

    engine/tests/speed.py <playdown-engine, a release build with --features demo>

All on this computer: what a network adds is not in it, and has to be measured
with a real phone. Not in CI, where other programs share the computer."""
import base64, os, pty, statistics, subprocess, sys, time

from memory import MB, Chats, Client, Engine, for_phones, join

ECHO = "stty raw -echo; echo RE''ADY; exec cat"
KEYS = 300


def row(what, times, limit=None):
    times = sorted(1000 * t for t in times)
    middle, most = statistics.median(times), times[int(0.95 * (len(times) - 1))]
    result = "" if limit is None else "ok" if middle <= limit else "TOO SLOW"
    print(f"{what:58}{middle:9.1f}{most:9.1f}{limit or '':>8}  {result}", flush=True)
    return result != "TOO SLOW"


def took(what):
    start = time.perf_counter()
    what()
    return time.perf_counter() - start


def starts(program):
    """From its start until a client was greeted."""
    times = []
    for _ in range(20):
        engine = Engine.__new__(Engine)
        try:
            Engine.__init__(engine, program)
            engine.ends()
            times.append(took(lambda: (engine.start(), engine.connect())))
        finally:
            engine.stop()
    return times


def bare_keys():
    """A terminal without an engine: what the computer itself takes."""
    ours, its = pty.openpty()
    child = subprocess.Popen(["/bin/sh", "-c", ECHO], stdin=its, stdout=its, stderr=its)
    said = b""
    while b"READY" not in said:
        said += os.read(ours, 100)
    time.sleep(0.2)
    times = []
    for _ in range(KEYS):
        times.append(took(lambda: (os.write(ours, b"k"), os.read(ours, 100))))
        time.sleep(0.005)
    child.kill()
    child.wait()
    os.close(ours)
    os.close(its)
    return times


def keys(client, term, node=None):
    def out(mark):
        return lambda e: (e["ev"] == "output" and e["id"] == term and e.get("node") == node
                          and mark in base64.b64decode(e["data"]))

    def key():
        client.say({"op": "input", "id": term, "data": "aw=="}, node)
        client.until(out(b"k"))

    client.say({"op": "attach", "id": term}, node)
    client.say({"op": "input", "id": term, "data": base64.b64encode(f"{ECHO}\r".encode()).decode()}, node)
    client.until(out(b"READY"))
    time.sleep(0.2)
    times = []
    for _ in range(KEYS):
        times.append(took(key))
        time.sleep(0.005)
    return times


def main(program):
    good = []
    print(f"{'':58}{'middle':>9}{'95 %':>9}{'limit':>8}  (ms)")
    good.append(row("The engine starts, until it answers", starts(program), 500))
    master = Engine(program)
    try:
        master.run("remote", "on")
        desktop = Client(master.connect())
        link = for_phones(desktop) + "&engine=1"
        chats = Chats(master, 1500, 20_000, 2)
        far = Chats(master.another(), 5, 20_000, 1)
        node = join(desktop, far)
        desktop.ask("nodes_watch", on=True)
        desktop.until(lambda e: e["ev"] == "nodes" and any(n["node"] == node and n["status"] == "online" for n in e["nodes"]))

        bare = bare_keys()
        own = keys(desktop, chats.open())
        over = keys(desktop, far.open(), node)
        row("A key in a terminal without an engine", bare)
        middle = statistics.median
        good.append(row("  what the engine adds", [t - middle(bare) for t in own], 5))
        good.append(row("  what the way over a Master adds", [t - middle(own) for t in over], 10))

        phone = Client(master.connect(link, master.port))

        def opens(chat, have):
            phone.say({"op": "ui_attach", "id": chat, "v": 2, "have": have})
            phone.until(lambda e: e["ev"] == "ui" and e["id"] == chat)
            phone.say({"op": "ui_detach", "id": chat})

        good.append(row("A chat is opened, over the port", [took(lambda: opens(chat, [])) for _ in range(10) for chat in chats.ids], 300))

        def page(chat, before):
            phone.say({"op": "ui_page", "id": chat, "before": before, "n": 50})
            phone.until(lambda e: e["ev"] == "ui_page" and e["id"] == chat)

        for chat in chats.ids:
            phone.say({"op": "ui_attach", "id": chat, "v": 2, "have": []})
        kept = next(os.path.join(at, f) for at, _, names in os.walk(f"{master.home}/.claude/projects") for f in names)
        size = os.path.getsize(kept) / MB
        times = [took(lambda: page(chat, before)) for before in range(100, 1400, 100) for chat in chats.ids]
        good.append(row(f"50 old turns, from a file of {size:.0f} MB", times, 200))
    finally:
        master.stop()
    return 0 if all(good) else 1


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    sys.exit(main(os.path.abspath(sys.argv[1])))
