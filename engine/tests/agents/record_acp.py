#!/usr/bin/env python3
"""Records a real agent that speaks ACP, for the tests to play.

    record_acp.py <folder for the recordings> <model> [scenario ...] -- <program> [word ...]

By hand only, never in CI: it runs a real agent, which asks a real model. It works
in a folder of its own, where the agent keeps all that it writes down, and removes
that folder. What names the person or the computer is replaced
before anything is written.

A recording has one JSON object in each line: `{"ms", "to" or "from", "line"}`.
"""

import json
import os
import re
import shutil
import signal
import subprocess
import sys
import threading
import time
from pathlib import Path

ASKS = {"permission": {"edit": "ask", "bash": "ask"}}
# What everyone has.
FREE = ["opencode/deepseek-v4.1-flash-free"]
COMMANDS = ["init", "review", "compact"]


class Agent:
    def __init__(self, words, cwd, own):
        kinds = ("CONFIG", "DATA", "STATE")
        env = dict(os.environ, **{f"XDG_{kind}_HOME": str(own / kind.lower()) for kind in kinds})
        self.began = time.time()
        self.lines, self.number, self.answers = [], 0, []
        self.new = threading.Condition()
        self.child = subprocess.Popen(
            words, cwd=cwd, env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL, start_new_session=True)
        threading.Thread(target=self.read, daemon=True).start()

    def note(self, way, line):
        self.lines.append({"ms": round((time.time() - self.began) * 1000), way: "agent", "line": line})

    def read(self):
        for raw in self.child.stdout:
            line = json.loads(raw)
            with self.new:
                self.note("from", line)
                self.new.notify_all()
            if line.get("method") == "session/request_permission":
                self.permit(line)

    def write(self, line):
        line = {"jsonrpc": "2.0", **line}
        with self.new:
            self.note("to", line)
        self.child.stdin.write((json.dumps(line) + "\n").encode())
        self.child.stdin.flush()

    def permit(self, line):
        """`answers`: the kind of option for each request, the last one for all others."""
        kind = self.answers.pop(0) if len(self.answers) > 1 else (self.answers or ["allow_once"])[0]
        if kind == "nothing":
            return
        option = next(o for o in line["params"]["options"] if o["kind"] == kind)
        outcome = {"outcome": "selected", "optionId": option["optionId"]}
        self.write({"id": line["id"], "result": {"outcome": outcome}})

    def ask(self, method, params):
        self.number += 1
        self.write({"id": self.number, "method": method, "params": params})
        return self.number

    def until(self, is_it, seconds=180):
        end = time.time() + seconds
        with self.new:
            while True:
                for one in self.lines:
                    if "from" in one and is_it(one["line"]):
                        return one["line"]
                if not self.new.wait(max(0, end - time.time())):
                    raise SystemExit("it does not answer")

    def call(self, method, params, seconds=180):
        number = self.ask(method, params)
        said = self.until(lambda l: l.get("id") == number and "method" not in l, seconds)
        if "error" in said:
            print(f"  {method}: {json.dumps(said['error'])[:300]}")
        return said.get("result")

    def end(self):
        self.child.stdin.close()
        try:
            self.child.wait(10)
        except subprocess.TimeoutExpired:
            os.killpg(self.child.pid, signal.SIGKILL)


def begin(agent, folder, model):
    agent.call("initialize", {
        "protocolVersion": 1,
        "clientCapabilities": {"fs": {"readTextFile": False, "writeTextFile": False}, "terminal": False},
        "clientInfo": {"name": "playdown", "version": "0"},
    })
    session = agent.call("session/new", {"cwd": str(folder), "mcpServers": []})["sessionId"]
    agent.call("session/set_config_option", {"sessionId": session, "configId": "model", "value": model})
    return session


def say(agent, session, text):
    return agent.call("session/prompt", {"sessionId": session, "prompt": [{"type": "text", "text": text}]})


def plain(agent, session, _):
    say(agent, session, "Answer with two short sentences about the sea. Use no tools.")
    say(agent, session, "Now with one word.")


def tools(agent, session, _):
    agent.answers = ["allow_once"]
    say(agent, session, "Do these steps one by one with your tools, then say done: 1. write the file notes.txt "
        "with the lines one, two, three. 2. read it. 3. change the line two to TWO. 4. run `wc -l notes.txt`. "
        "5. search for TWO in this folder. 6. run `ls /does-not-exist`.")


def permits(agent, session, _):
    agent.answers = ["reject_once"]
    say(agent, session, "Run `echo first` with your shell tool. If it is refused, do not try again, say so.")
    agent.answers = ["allow_always"]
    say(agent, session, "Run `echo second` with your shell tool, then `echo third` in another call. Then say done.")


def todos(agent, session, _):
    say(agent, session, "Use your todo tool: make a list of three short steps, mark each one as done in turn "
        "without doing anything else, then say done.")


def stop(agent, session, _):
    agent.answers = ["allow_once"]
    number = agent.ask("session/prompt", {"sessionId": session, "prompt": [
        {"type": "text", "text": "Run `sleep 60` with your shell tool, in the foreground."}]})
    agent.until(lambda l: l.get("params", {}).get("update", {}).get("status") == "in_progress")
    time.sleep(2)
    agent.write({"method": "session/cancel", "params": {"sessionId": session}})
    agent.until(lambda l: l.get("id") == number and "method" not in l, 30)
    say(agent, session, "Say only: still here.")


def stop_asked(agent, session, _):
    """Stopped while it waits for an answer."""
    agent.answers = ["nothing"]
    number = agent.ask("session/prompt", {"sessionId": session, "prompt": [
        {"type": "text", "text": "Run `echo waits` with your shell tool."}]})
    asked = agent.until(lambda l: l.get("method") == "session/request_permission")
    agent.write({"method": "session/cancel", "params": {"sessionId": session}})
    agent.write({"id": asked["id"], "result": {"outcome": {"outcome": "cancelled"}}})
    agent.until(lambda l: l.get("id") == number and "method" not in l, 30)


def subagent(agent, session, _):
    say(agent, session, "Start one subagent with your task tool that lists the files of this folder and reports "
        "how many there are. Then tell me its answer.")
    # It may go on by itself, when the subagent has reported.
    time.sleep(45)


def settings(agent, session, _):
    agent.call("session/set_config_option", {"sessionId": session, "configId": "mode", "value": "plan"})
    say(agent, session, "Say only: plan.")
    agent.call("session/set_config_option", {"sessionId": session, "configId": "mode", "value": "nonsense"})
    agent.call("session/set_config_option", {"sessionId": session, "configId": "mode", "value": "build"})


SCENARIOS = {f.__name__: f for f in (plain, tools, permits, todos, stop, stop_asked, subagent, settings)}


def without_own(value, model):
    """Without the models that the person pays for, and their own commands."""
    if isinstance(value, list):
        return [without_own(one, model) for one in value]
    if not isinstance(value, dict):
        return value
    value = {key: without_own(one, model) for key, one in value.items()}
    if value.get("category") == "model":
        value["options"] = [o for o in value["options"] if o["value"] == model or o["value"] in FREE]
        if value["currentValue"] not in [o["value"] for o in value["options"]]:
            value["currentValue"] = FREE[0]
    if "availableCommands" in value:
        value["availableCommands"] = [c for c in value["availableCommands"] if c["name"] in COMMANDS]
    return value


def cleaned(lines, names, model):
    lines = [without_own(line, model) for line in lines]
    text = "\n".join(json.dumps(line, ensure_ascii=False) for line in lines) + "\n"
    for name, instead in names:
        text = text.replace(name, instead)
    return text


def main():
    at = sys.argv.index("--")
    (out, model, *wanted), words = sys.argv[1:at], sys.argv[at + 1:]
    words[0] = shutil.which(words[0]) or words[0]
    out = Path(out).resolve()
    out.mkdir(parents=True, exist_ok=True)
    home = str(Path.home())
    for name in wanted or [*SCENARIOS, "load"]:
        # Always there: an answer comes in parts, and a path in it may be cut anywhere.
        base = Path("/tmp/playdown-record")
        base.mkdir()
        base = base.resolve()
        folder, own = base / "project", base / "own"
        folder.mkdir()
        # "Always allow" is kept for ever, and so is each folder that it was in: not
        # among what the person has. Of theirs it gets the login, and no copy of it.
        (own / "data" / "opencode").mkdir(parents=True)
        login = Path.home() / ".local/share/opencode/auth.json"
        (own / "data" / "opencode" / "auth.json").symlink_to(login)
        (folder / "a.txt").write_text("alpha\nbeta\n")
        if name != "subagent":
            (folder / "opencode.json").write_text(json.dumps(ASKS))
        names = [(str(folder), "/work/project"), (str(base), "/work"), ("/tmp/playdown-record", "/work"), (home, "/home/person"),
                 (os.environ.get("USER") or home, "person"), (os.uname().nodename, "computer")]
        print(name)
        agent = Agent(words, folder, own)
        session = None
        try:
            session = begin(agent, folder, model)
            if name == "load":
                tools(agent, session, folder)
                agent.end()
                # The same conversation, in a new process.
                agent = Agent(words, folder, own)
                agent.call("initialize", {"protocolVersion": 1, "clientCapabilities": {}})
                agent.call("session/load", {"sessionId": session, "cwd": str(folder), "mcpServers": []})
                say(agent, session, "Say only: back.")
                agent.call("session/list", {"cwd": str(folder)})
            else:
                SCENARIOS[name](agent, session, folder)
            time.sleep(1)
        finally:
            # Before the conversation goes: that is not part of it.
            lines = list(agent.lines)
            if session:
                agent.call("session/delete", {"sessionId": session}, 20)
            agent.end()
            (out / f"{name}.ndjson").write_text(cleaned(lines, names, model))
            shutil.rmtree(base)
        print(f"  {len(lines)} lines")
    left = re.findall(r"/Users/\w+|/private/\S+", "".join(p.read_text() for p in out.glob("*.ndjson")))
    print("left to clean:", sorted(set(left))[:10])


if __name__ == "__main__":
    main()
