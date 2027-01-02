#!/usr/bin/env python3
"""A made-up Claude Code for the tests: it says what the real one would say, as
far as the engine listens, and keeps its conversations where the real one does.
No model, no network.

What a message makes it do:
  run <command>   ask whether it may, and run it
  wait            work until it is stopped
  write <n>       answer with that many characters
  crash           end with an error
  say <name>      answer with that variable of its environment
  name <text>     answer, and have that as the title when it is asked for one
  anything else   answer with what was said
"""
import json
import os
import queue
import signal
import subprocess
import sys
import threading
import time
import uuid

HOME = os.path.expanduser("~/.claude")
MODEL = "claude-opus-5-5"
ARGS = sys.argv[1:]


def after(name):
    return ARGS[ARGS.index(name) + 1] if name in ARGS else None


def stamp():
    return time.strftime("%Y-%m-%dT%H:%M:%S.000Z", time.gmtime())


class Kept:
    """The file of a conversation."""

    def __init__(self):
        cwd = os.path.realpath(os.getcwd())
        name = "".join(c if c.isascii() and c.isalnum() else "-" for c in cwd)
        self.folder = os.path.join(HOME, "projects", name)
        self.cwd, self.before = cwd, None
        os.makedirs(self.folder, exist_ok=True)
        resumed = after("--resume")
        self.id = resumed or str(uuid.uuid4())
        lines = []
        if resumed:
            with open(self.path(), encoding="utf-8") as f:
                lines = [json.loads(line) for line in f]
        if "--fork-session" in ARGS:
            self.id, until = str(uuid.uuid4()), after("--resume-session-at")
            ends = next(i for i, line in enumerate(lines) if line.get("uuid") == until)
            for line in lines[:ends + 1]:
                self.write({**line, "sessionId": self.id})
        if lines:
            self.before = lines[-1].get("uuid")

    def path(self):
        return os.path.join(self.folder, self.id + ".jsonl")

    def write(self, line):
        with open(self.path(), "a", encoding="utf-8") as f:
            f.write(json.dumps(line, separators=(",", ":")) + "\n")

    def add(self, kind, message):
        line = {"parentUuid": self.before, "isSidechain": False, "type": kind, "message": message,
                "uuid": str(uuid.uuid4()), "timestamp": stamp(), "cwd": self.cwd, "sessionId": self.id}
        self.before = line["uuid"]
        self.write(line)
        return {**line, "parent_tool_use_id": None, "session_id": self.id}


def say(line):
    sys.stdout.write(json.dumps(line) + "\n")
    sys.stdout.flush()


class Stopped(Exception):
    pass


class Print:
    """`-p`, spoken to in lines of JSON."""

    def __init__(self):
        self.kept, self.said, self.answers = Kept(), queue.Queue(), queue.Queue()
        self.stop, self.number = threading.Event(), 0
        self.mode = after("--permission-mode") or "default"
        threading.Thread(target=self.hear, daemon=True).start()

    def hear(self):
        for line in sys.stdin:
            line = json.loads(line)
            if line["type"] == "user":
                self.said.put(line["message"]["content"])
            elif line["type"] == "control_response":
                self.answers.put(line["response"])
            elif line["type"] == "control_request":
                self.asked(line["request_id"], line["request"])
        self.said.put(None)

    def asked(self, rid, request):
        known = {}
        if request["subtype"] == "initialize":
            known = {"commands": [{"name": "review", "description": "Review a change", "argumentHint": ""}],
                     "models": [{"value": "default", "displayName": "Default", "description": "Opus 5.5"}]}
        elif request["subtype"] == "interrupt":
            self.stop.set()
            self.answers.put(None)
        elif request["subtype"] == "set_permission_mode":
            self.mode = request["mode"]
        elif request["subtype"] == "generate_session_title":
            about = request["description"]
            named = [line[5:].title() for line in about.splitlines() if line.startswith("name ")]
            known = {"title": named[0] if named else None}
            if known["title"] and request["persist"]:
                self.kept.write({"type": "ai-title", "aiTitle": known["title"], "sessionId": self.kept.id})
        say({"type": "control_response", "response": {"subtype": "success", "request_id": rid, "response": known}})

    def assistant(self, block):
        self.number += 1
        used = {"input_tokens": 1000 * self.number, "output_tokens": 20}
        say(self.kept.add("assistant", {"id": f"msg_{uuid.uuid4().hex}", "role": "assistant", "model": MODEL,
                                        "content": [block], "usage": used}))

    def text(self, text):
        self.assistant({"type": "text", "text": text})

    def run(self, command):
        call = "toolu_" + uuid.uuid4().hex
        what = {"command": command, "description": "Run it"}
        self.assistant({"type": "tool_use", "id": call, "name": "Bash", "input": what})
        allowed = self.mode == "bypassPermissions"
        if not allowed:
            say({"type": "control_request", "request_id": f"ask-{call}", "request": {
                "subtype": "can_use_tool", "tool_name": "Bash", "input": what, "tool_use_id": call}})
            answer = self.answers.get()
            if answer is None:
                raise Stopped
            allowed = answer["response"]["behavior"] == "allow"
        if allowed:
            runs = subprocess.Popen(command, shell=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, start_new_session=True)
            while runs.poll() is None and not self.stop.is_set():
                time.sleep(0.02)
            if self.stop.is_set():
                os.killpg(runs.pid, signal.SIGTERM)
                runs.wait()
                raise Stopped
            out, bad = runs.stdout.read().decode(), runs.returncode != 0
        else:
            out, bad = answer["response"]["message"], True
        result = {"type": "tool_result", "tool_use_id": call, "content": out, "is_error": bad}
        say(self.kept.add("user", {"role": "user", "content": [result]}))
        self.text("It ran." if allowed else "Then not.")

    def turn(self, content):
        words = content if isinstance(content, str) else " ".join(b["text"] for b in content if b["type"] == "text")
        pictures = 0 if isinstance(content, str) else sum(b["type"] == "image" for b in content)
        self.kept.add("user", {"role": "user", "content": content})
        say({"type": "system", "subtype": "init", "session_id": self.kept.id, "model": MODEL,
             "permissionMode": self.mode, "cwd": self.kept.cwd})
        what, _, rest = words.partition(" ")
        if what == "run":
            self.run(rest)
        elif words == "wait":
            self.text("I wait.")
            self.stop.wait()
            raise Stopped
        elif what == "write":
            self.text(("words " * (int(rest) // 6 + 1))[:int(rest)])
        elif words == "crash":
            sys.stderr.write("something broke\n")
            sys.stderr.flush()
            os._exit(3)
        elif what == "say":
            self.text(f"{rest}={os.environ.get(rest)}")
        else:
            self.text(f"You said: {words}" + (f" ({pictures} pictures)" if pictures else ""))

    def go(self):
        while True:
            content = self.said.get()
            if content is None:
                return
            self.stop.clear()
            self.answers = queue.Queue()
            end = {"subtype": "success", "is_error": False}
            try:
                self.turn(content)
            except Stopped:
                self.kept.add("user", {"role": "user", "content": [{"type": "text", "text": "[Request interrupted by user]"}]})
                end = {"subtype": "error_during_execution", "is_error": True, "errors": ["[ede_diagnostic] x"]}
            say({"type": "result", **end, "duration_ms": 5, "total_cost_usd": 0.01, "session_id": self.kept.id,
                 "modelUsage": {MODEL: {"inputTokens": 10, "outputTokens": 20, "contextWindow": 200000}}})


def in_a_terminal():
    """What it writes about itself, and a prompt."""
    kept, folder = Kept(), os.path.join(HOME, "sessions")
    os.makedirs(folder, exist_ok=True)
    about = os.path.join(folder, f"{os.getpid()}.json")

    def is_at(status):
        with open(about, "w", encoding="utf-8") as f:
            json.dump({"pid": os.getpid(), "sessionId": kept.id, "cwd": kept.cwd, "kind": "interactive",
                       "startedAt": int(time.time() * 1000), "status": status}, f)

    def leave(*_):
        os.remove(about)
        os._exit(0)

    signal.signal(signal.SIGHUP, leave)
    print(f"Claude Code, {'going on' if '--resume' in ARGS else 'new'} {kept.id}", flush=True)
    is_at("idle")
    for line in sys.stdin:
        if line.strip() == "wait":
            is_at("busy")
        elif line.strip() == "rest":
            is_at("idle")
        else:
            kept.add("user", {"role": "user", "content": line.strip()})
            kept.add("assistant", {"id": "msg_1", "role": "assistant", "model": MODEL,
                                   "content": [{"type": "text", "text": f"You said: {line.strip()}"}]})
            print(f"You said: {line.strip()}", flush=True)
    leave()


if ARGS == ["--version"]:
    print("2.1.92 (Claude Code)")
elif ARGS == ["auth", "status", "--json"]:
    print(json.dumps({"loggedIn": True, "email": "me@example.com", "subscriptionType": "max"}))
elif "-p" in ARGS:
    Print().go()
else:
    in_a_terminal()
