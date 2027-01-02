#!/usr/bin/env python3
"""The browser page in a real Chrome, let in by a computer that leads a group.

  page.py <playdown-engine> [folder for pictures of what it saw]

Two engines run in folders of their own, with a made-up Claude Code, and one
joins the other. The page has to show both, and do on each what it is asked to.
Chrome gets a profile of its own too. Without a Chrome this fails.
"""
import base64
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import threading
import time
import urllib.request

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "..", "contract"))
import check  # noqa: E402

CHROMES = ["/Applications/Google Chrome.app/Contents/MacOS/Google Chrome", "google-chrome", "chromium"]
SOON = 20


def until(done, what):
    end = time.time() + SOON
    while time.time() < end:
        said = done()
        if said:
            return said
        time.sleep(0.05)
    raise SystemExit(f"waited for {what() if callable(what) else what} in vain")


class Computer:
    """An engine, and a Desktop at its socket."""

    def __init__(self, program, folder, name):
        self.program, self.folder, self.name = program, f"{folder}/{name.split()[0].lower()}", name
        self.home, self.port = f"{self.folder}/home", check.free_port()
        for sub in ("home/programs", "home/work", "net"):
            os.makedirs(f"{self.folder}/{sub}")
        for agent, made_up in (("claude", "claude.py"), ("opencode", "acp.py")):
            shutil.copy(f"{HERE}/{made_up}", f"{self.home}/programs/{agent}")
            os.chmod(f"{self.home}/programs/{agent}", 0o755)
        with open(f"{self.home}/.profile", "w") as f:
            f.write('export PATH="$HOME/programs:$PATH"\n')
        with open(f"{self.home}/work/about.md", "w") as f:
            f.write(f"# This is {name}\n")
        check.tailscale(f"{self.folder}/net", self.port)
        with open(f"{self.folder}/net/addresses", "w") as f:
            f.write("127.0.0.1\n")
        self.env = {
            "HOME": self.home, "PATH": "/usr/bin:/bin", "SHELL": "/bin/sh", "TERM": "xterm-256color",
            "PLAYDOWN_ENGINE_HOME": f"{self.folder}/engine", "PLAYDOWN_ENGINE_PORT": str(self.port),
            "PLAYDOWN_ENGINE_TAILNET": f"{self.folder}/net", "PLAYDOWN_ENGINE_TELEGRAM": "http://127.0.0.1:9",
            "PLAYDOWN_ENGINE_UPDATES": "http://127.0.0.1:9", "PLAYDOWN_ENGINE_OPEN": "/usr/bin/false",
            "PLAYDOWN_ENGINE_BROWSER": f"{self.folder}/no-browser",
        }
        self.start()

    def run(self, *args):
        done = subprocess.run([self.program, *args], env=self.env, capture_output=True, text=True, timeout=30)
        if done.returncode:
            raise SystemExit(f"{args}: {done.stdout}{done.stderr}")
        return done.stdout

    def start(self):
        self.run("start")
        self.events, self.answers, self.rid = [], {}, 0
        sock = check.socket.socket(check.socket.AF_UNIX)
        sock.connect(f"{self.folder}/engine/engine.sock")
        check.upgrade(sock, "/ws?engine=1")
        self.desktop = check.Ws(sock)
        threading.Thread(target=self.listen, args=(self.desktop,), daemon=True).start()

    def listen(self, desktop):
        while True:
            try:
                said = json.loads(desktop.recv(time.time() + 3600))
            except (OSError, EOFError, ValueError, TypeError):
                return
            if said["ev"] == "rpc_result":
                self.answers[said["rid"]] = said
            else:
                self.events.append(said)

    def ask(self, cmd, **args):
        self.rid += 1
        rid = self.rid
        self.desktop.send(json.dumps({"op": "rpc", "rid": rid, "cmd": cmd, "args": args}).encode())
        said = until(lambda: self.answers.pop(rid, None), f"{cmd} on {self.name}")
        if not said["ok"]:
            raise SystemExit(f"{cmd} on {self.name}: {said['error']}")
        return said["result"]

    def heard(self, find, what):
        return until(lambda: next((found for found in map(find, list(self.events)) if found), None), what)


class Page:
    """A tab of a Chrome that nobody sees, as large as a phone."""

    def __init__(self, folder):
        chrome = next(filter(None, map(shutil.which, CHROMES)), None)
        if not chrome:
            raise SystemExit("there is no Chrome here")
        self.profile, self.wrong, self.at = f"{folder}/chrome", [], 0
        self.process = subprocess.Popen(
            [chrome, "--headless=new", "--use-mock-keychain", "--no-first-run", "--disable-gpu", "--disable-extensions",
             "--disable-background-networking", "--remote-debugging-port=0", f"--user-data-dir={self.profile}", "about:blank"],
            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)

    def connect(self):
        def port():
            try:
                return open(f"{self.profile}/DevToolsActivePort").read().split()[0]
            except (OSError, IndexError):
                return None
        port = until(port, "Chrome")
        tabs = json.load(urllib.request.urlopen(f"http://127.0.0.1:{port}/json"))
        path = next(tab["webSocketDebuggerUrl"] for tab in tabs if tab["type"] == "page").split(port, 1)[1]
        sock = check.socket.create_connection(("127.0.0.1", int(port)))
        # Chrome answers only who calls it by its address.
        sock.sendall(f"GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: Upgrade\r\nUpgrade: websocket\r\n"
                     "Sec-WebSocket-Version: 13\r\nSec-WebSocket-Key: AAAAAAAAAAAAAAAAAAAAAA==\r\n\r\n".encode())
        if " 101 " not in check.read_head(sock):
            raise SystemExit("Chrome does not talk")
        self.tab = check.Ws(sock)
        self.call("Runtime.enable")
        self.call("Page.enable")
        self.call("Emulation.setDeviceMetricsOverride", width=390, height=844, deviceScaleFactor=2, mobile=True)

    def call(self, method, **params):
        self.at += 1
        self.tab.send(json.dumps({"id": self.at, "method": method, "params": params}).encode())
        while True:
            said = json.loads(self.tab.recv(time.time() + SOON))
            if said.get("method") == "Runtime.exceptionThrown":
                about = said["params"]["exceptionDetails"]
                self.wrong.append(about.get("exception", {}).get("description") or about["text"])
            if said.get("method") == "Page.javascriptDialogOpening":
                self.tab.send(json.dumps({"id": 0, "method": "Page.handleJavaScriptDialog", "params": {"accept": True}}).encode())
            if said.get("id") == self.at:
                if "error" in said:
                    raise SystemExit(f"{method}: {said['error']}")
                return said["result"]

    def js(self, code):
        """What a line of JavaScript says in the page."""
        done = self.call("Runtime.evaluate", expression=code, returnByValue=True, awaitPromise=True)
        if "exceptionDetails" in done:
            raise SystemExit(f"{code}: {done['exceptionDetails'].get('exception', {}).get('description')}")
        return done["result"].get("value")

    def shows(self, text, where="body"):
        """Until this is to be read there."""
        look = f"[...document.querySelectorAll({json.dumps(where)})].some((e) => e.getClientRects().length && e.innerText.includes({json.dumps(text)}))"
        # Looked at when it did not come: before that there may be no page yet.
        until(lambda: self.js(look), lambda: f"{text!r} in {where}; it shows "
              f"{self.js('document.body && document.body.innerText')!r:.900}, wrong: {self.wrong}")

    def tap(self, text, where="button, .row, .mrow", nth=0):
        """What can be tapped and has this in it."""
        find = f"[...document.querySelectorAll({json.dumps(where)})].filter((e) => e.getClientRects().length && e.innerText.includes({json.dumps(text)}))[{nth}]"
        until(lambda: self.js(f"!!({find})"), f"{text!r} to tap")
        self.js(f"({find}).click()")

    def picture(self, name):
        if len(sys.argv) > 2:
            time.sleep(0.3)
            with open(f"{sys.argv[2]}/{name}.png", "wb") as f:
                f.write(base64.b64decode(self.call("Page.captureScreenshot")["data"]))

    def close(self):
        self.process.terminate()
        self.process.wait(10)


# How far a list is: the heading of each computer, and what is under it.
PARTS = """(() => { const parts = {}; let at = null;
  for (const e of document.getElementById('viewList').children) {
    if (e.className === 'comp') parts[at = e.querySelector('.nm').textContent] = e.innerText.split('\\n').slice(1).join(' ') + '|';
    else if (at) parts[at] += e.innerText + '|';
  } return parts; })()"""


def look(master, member, page):
    """All of what the page has to do."""
    # One computer: as it always was.
    page.js(f"location.href = {json.dumps(master.link)}")
    page.shows("+ agent", ".actions")
    page.shows("Resume a Claude session")
    assert not page.js("document.querySelector('.comp')")
    page.picture("1-alone")

    # Another one joins. Both have a terminal.
    for computer in (master, member):
        ws = computer.ask("workspace_open", path=f"{computer.home}/work")["ws"]
        computer.ask("term_open", ws=ws)
    master.ask("remote_pair", open=True)
    line = master.heard(lambda e: e["ev"] == "remote" and e["line"].get("open") and e["line"], "pairing to open")
    member.ask("group_join", link=line["computer"]["link"])
    request = master.heard(lambda e: e["ev"] == "group" and e.get("request"), "the request")
    master.ask("group_decide", req=request["req"], approve=True)
    page.shows(member.name, ".comp")
    parts = until(lambda: (lambda p: p if p.get(member.name, "").count("sh") else None)(page.js(PARTS)), "both lists")
    assert list(parts) == [master.name, member.name], parts
    page.picture("2-group")

    # Typing reaches the one that is on screen, and no other.
    text = "Array.from({length: term.buffer.active.length}, (_, i) => term.buffer.active.getLine(i).translateToString(true)).join('\\n')"
    for computer in (member, master):
        page.js(f"[...document.querySelectorAll('.comp')].filter((e) => e.innerText.includes({json.dumps(computer.name)}))[0].nextSibling.querySelector('.row').click()")
        page.shows(computer.name, "#hdrWhere")
        until(lambda: page.js("!!term && here()"), "the terminal")
        page.js("sendData('echo in $HOME; stty size\\r')")
        until(lambda: f"in {computer.home}\n" in page.js(text).replace("\r", ""), f"the answer of {computer.name}")
        cols = page.js("term.cols")
        until(lambda: page.js("sendData('stty size\\r')") or re.search(rf"^\d+ {cols}$", page.js(text), re.M), "the size of the page")
        page.picture("3-terminal-" + computer.name.split()[0])
        page.js("goBack()")

    # A chat there: a message, a question, a fork.
    page.js(f"startOn({json.dumps(member.name)} && computers[1].key)")
    page.shows("New on " + member.name)
    page.picture("4-new")
    page.tap("Claude chat")
    page.shows("UI", "#hdrBadge")
    page.shows(member.name, "#hdrWhere")
    until(lambda: page.js("!chat.wait && here()"), "the chat")
    send = "(() => { document.getElementById('cin').value = %s; sendChat(); })()"
    page.js(send % json.dumps("good morning"))
    page.shows("good morning", "#chatScroll")
    until(lambda: page.js("chat.turns.length === 1 && !chat.meta.busy && Object.keys(mail).length === 0"), "the answer")
    page.js(send % json.dumps("run pwd > made-here"))
    page.tap("Yes", "#pend button")
    until(lambda: os.path.exists(f"{member.home}/work/made-here"), "the command to run")
    assert not os.path.exists(f"{master.home}/work/made-here")
    until(lambda: page.js("chat.turns.length === 2 && !chat.meta.busy"), "the end of the turn")
    page.picture("5-chat")
    was = page.js("chat.id")
    page.js("fork(chat.turns[1])")
    until(lambda: page.js(f"chat.id !== {json.dumps(was)} && nodeOf(chat.id) === nodeOf({json.dumps(was)}) && document.getElementById('cin').value"), "the fork")
    page.js("document.getElementById('cin').value = ''; goBack()")

    # One with another agent is called by its name, and has what that offers.
    other = member.ask("chat_open", agent="opencode", ws=member.ask("workspace_open", path=f"{member.home}/work")["ws"])["id"]
    page.shows("OpenCode", ".row")
    page.js(f"openChat(sessions.filter((s) => s.id.endsWith({json.dumps(other)}))[0].id)")
    page.shows("Made / Up", "#modelBtn")
    page.shows("Say something to OpenCode", "#chatEmpty")
    assert page.js("document.getElementById('cin').placeholder") == "Message OpenCode\u2026"
    page.js(send % json.dumps("run pwd > made-by-another"))
    page.tap("Yes", "#pend button")
    until(lambda: os.path.exists(f"{member.home}/work/made-by-another"), "the command to run")
    until(lambda: page.js("chat.turns.length === 1 && !chat.meta.busy"), "the end of the turn")
    page.picture("5-other")
    page.js("openModels()")
    page.shows("EFFORT", "#sheetBody")
    page.tap("Made / Other", ".mrow")
    page.shows("Made / Other", "#modelBtn")
    page.js("goBack()")
    member.desktop.send(json.dumps({"op": "close", "id": other}).encode())

    # Its past sessions.
    page.js("startOn(computers[1].key)")
    page.tap("Resume a Claude session")
    page.shows("good morning", ".hrow")
    page.tap("Open now", ".hrow .mrow", 0)
    until(lambda: page.js("view === 'chat' && nodeOf(chat.id) === computers[1].key"), "the chat that is open already")

    # It goes away while its chat is open, and what is typed stays.
    page.js(f"openChat({json.dumps(was)})")
    until(lambda: page.js("!chat.wait && chat.turns.length === 2"), "the chat again")
    member.run("stop")
    page.shows(member.name + ", offline", "#hdrWhere")
    page.js(send % json.dumps("are you there"))
    page.shows("is offline: your message was kept", "#cst")
    page.picture("6-away")
    assert page.js("document.getElementById('cin').value") == "are you there"
    page.js("goBack()")
    page.shows("Offline", ".comp")
    page.shows("good morning", ".gone")
    page.picture("7-list-away")
    # The other one goes on.
    assert page.js("reached('') && !reached(computers[1].key)")
    member.start()
    page.shows("+ New", ".comp:nth-of-type(n+2)")
    until(lambda: not page.js("document.querySelector('.gone')"), "it to be back")

    # Folders and meters of each.
    page.js("showTab('files')")
    page.shows(member.name, "#viewFiles .comp")
    for computer in (member, master):
        computer.ws = computer.ask("workspace_open", path=f"{computer.home}/work")["ws"]
        at = [master, member].index(computer)
        until(lambda: page.js(f"places.some((p) => p.node === computers[{at}].key)"), "its folder")
        page.js(f"(() => {{ const p = places.filter((p) => p.node === computers[{at}].key)[0]; placeRow(p).click(); }})()")
        page.shows("~/work", ".crumb")
        page.shows(computer.name, "#hdrWhere")
        page.tap("about.md")
        page.shows("This is " + computer.name, "#viewFiles")
        page.picture("8-file-" + computer.name.split()[0])
        page.js("filesUp(); filesUp()")
        assert page.js("files.dir === '' && files.node === ''")
    page.picture("9-folders")
    page.js("showTab('meters')")
    page.shows("CPU", "#viewMeters")
    page.tap(member.name, ".which button")
    until(lambda: page.js("meters.node === computers[1].key && !!meters.sys"), "its meters")
    page.shows("COMPUTER", "#viewMeters")
    page.picture("10-meters")

    # It lets its Master only look: nothing to start, nothing to type.
    page.js("showTab('list')")
    member.ask("term_open", ws=member.ws)
    until(lambda: page.js("lists[computers[1].key].length"), "its new terminal")
    member.run("group", "access", "view")
    page.shows("Look only", ".comp")
    until(lambda: "sh" in page.js(PARTS)[member.name], "its terminal")
    assert "\u2715" not in page.js(PARTS)[member.name], "it can be closed"
    page.js("openSession(lists[computers[1].key][0].id)")
    until(lambda: page.js("here() && term.buffer.active.getLine(0).translateToString(true)"), "the terminal to look at")
    page.js("sendData('exit\\r'); goBack()")
    until(lambda: page.js("document.querySelectorAll('.comp button').length") == 1, "one computer to start something on")
    page.picture("11-look-only")

    # And it leaves: one computer again.
    member.run("group", "leave")
    page.shows("+ agent", ".actions")
    assert not page.js("document.querySelector('.comp')")
    assert not page.wrong, page.wrong


def old_safari():
    """What Safari 12 does not know, and what a Chrome would not complain of."""
    for number, line in enumerate(open(f"{HERE}/../src/remote/page.html", encoding="utf-8"), 1):
        code = line.split("// ")[0]
        found = re.search(r"\?\.[\w(\[]|\?\?|[;{\s](row-|column-)?gap:|\binset:|\.replaceAll\(|\.at\(|\.flatMap\(", code)
        if found and not re.search(r"\?\.\d", found[0]):
            raise SystemExit(f"page.html:{number}: Safari 12 does not know {found[0]!r}")


def main():
    old_safari()
    # A socket's path has to be short.
    folder = os.path.realpath(tempfile.mkdtemp(prefix="pdp.", dir="/tmp"))
    computers, page = [], None
    try:
        for name in ("Mac mini", "Linux server"):
            computers.append(Computer(sys.argv[1], folder, name))
            computers[-1].run("group", "rename", "this", name)
        master, member = computers
        master.ask("settings_set", key="remoteAccess", value=True)
        lines = until(lambda: [l for l in master.ask("remote_state")["lines"] if l["event"] == "urls" and l["urls"]], "the address of the page")
        master.link = lines[-1]["urls"][0]["url"]
        page = Page(folder)
        page.connect()
        look(master, member, page)
        print("the page is fine")
    finally:
        if page:
            page.close()
        for computer in computers:
            subprocess.run([computer.program, "stop"], env=computer.env, capture_output=True, timeout=30)
        shutil.rmtree(folder, ignore_errors=True)


if __name__ == "__main__":
    sys.argv[1] = os.path.abspath(sys.argv[1])
    main()
