#!/usr/bin/env python3
"""A made-up OpenCode for the tests. It speaks the Agent Client Protocol as the
real one does (the recordings in `agents/opencode`), as far as the engine listens.
No model, no network.

As the real one it has a second process, in a group of its own, and a third one from
the first command on.

What a message makes it do:
  run <command>   ask whether it may, and run it
  wait            work until it is stopped
  write <n>       answer with that many characters
  crash           end with an error
  say <name>      answer with that variable of its environment
  serve <name>    leave a program running, which has that in its name
  anything else   answer with what was said
"""
import json
import os
import signal
import subprocess
import sys
import threading
import time

KEPT = os.path.expanduser("~/.opencode")
MODELS = [("made/up", "Made / Up"), ("made/other", "Made / Other")]
LEVELS = [("high", "High"), ("max", "Max"), ("default", "Default")]
MODES = [("build", "Build"), ("plan", "Plan")]
if sys.argv[1:] == ["--version"]:
    print("opencode v1.4.3")
    sys.exit()
if sys.argv[1:] != ["acp"]:
    sys.exit(f"not known here: {sys.argv[1:]}")

lock, stopped = threading.Lock(), threading.Event()
chosen = {"model": "made/up", "effort": "default", "mode": "build"}
waits, asked = {}, 0
session = None


def say(line):
    with lock:
        sys.stdout.write(json.dumps({"jsonrpc": "2.0", **line}) + "\n")
        sys.stdout.flush()


def tell(update, **more):
    say({"method": "session/update", "params": {"sessionId": session, "update": {"sessionUpdate": update, **more}}})


def options():
    def one(id, name, category, values):
        return {"id": id, "name": name, "category": category, "type": "select", "currentValue": chosen[id],
                "options": [{"value": value, "name": name} for value, name in values]}
    return [one("model", "Model", "model", MODELS), one("effort", "Effort", "thought_level", LEVELS),
            one("mode", "Session Mode", "mode", MODES)]


def path(id):
    return os.path.join(KEPT, f"{id}.json")


def read(id):
    with open(path(id), encoding="utf-8") as f:
        return json.load(f)


def keep(said, answer):
    """One more turn of the conversation."""
    os.makedirs(KEPT, exist_ok=True)
    there = read(session) if os.path.exists(path(session)) else {"id": session, "cwd": os.getcwd(), "turns": []}
    there["turns"].append([said, answer])
    with open(path(session), "w", encoding="utf-8") as f:
        json.dump(there, f)


def text(words):
    return {"type": "text", "text": words}


def may(call):
    global asked
    asked += 1
    waits[asked] = threading.Event()
    say({"id": asked, "method": "session/request_permission", "params": {"sessionId": session, "toolCall": call, "options": [
        {"optionId": "once", "kind": "allow_once", "name": "Allow once"},
        {"optionId": "always", "kind": "allow_always", "name": "Always allow"},
        {"optionId": "reject", "kind": "reject_once", "name": "Reject"}]}})
    event = waits[asked]
    event.wait()
    return event.answer.get("optionId") in ("once", "always")


def start_terminals():
    global terminals
    terminals = terminals or helper("opencode-pty")


def run(command, number):
    call = {"toolCallId": f"call_{number}", "name": "shell", "title": command, "kind": "execute",
            "rawInput": {"command": command, "cwd": os.getcwd()}}
    tell("tool_call", status="pending", **call)
    if not may(call):
        tell("tool_call_update", status="failed", content=[{"type": "content", "content": text("It was refused.")}], **call)
        return None
    tell("tool_call_update", status="in_progress", **call)
    start_terminals()
    out = subprocess.run(command, shell=True, capture_output=True, text=True).stdout
    tell("tool_call_update", status="completed", content=[{"type": "content", "content": text(out)}],
         rawOutput={"output": out, "metadata": {"exit": 0}}, **call)
    return out.strip()


def answers(id, said):
    word, _, rest = said.partition(" ")
    reason, answer = "end_turn", f"You said: {said}"
    tell("agent_thought_chunk", messageId=f"msg_{id}:t", content=text("Well."))
    if word == "run":
        out = run(rest, id)
        reason, answer = ("cancelled", "") if out is None else ("end_turn", f"It printed: {out}")
    elif word == "wait":
        stopped.wait()
        reason, answer = "cancelled", ""
    elif word == "write":
        answer = ("word " * (int(rest) // 5 + 1))[:int(rest)]
    elif word == "crash":
        print("something broke", file=sys.stderr, flush=True)
        end(1)
    elif word == "say":
        answer = f"{rest}={os.environ.get(rest, '')}"
    elif word == "serve":
        subprocess.Popen(["/bin/sh", "-c", "while :; do sleep 0.2; done", rest], start_new_session=True,
                         stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    for at in range(0, len(answer), 4000):
        tell("agent_message_chunk", messageId=f"msg_{id}", content=text(answer[at:at + 4000]))
    keep(said, answer)
    tell("usage_update", used=9000, size=100000, cost={"amount": 0.25, "currency": "USD"})
    say({"id": id, "result": {"stopReason": reason, "usage": {"inputTokens": 20, "outputTokens": 10, "totalTokens": 30}}})


def again():
    """All that was said in it, as it says it itself. A test may have more in a turn:
    updates that come before the answer."""
    for at, (said, answer, *more) in enumerate(read(session)["turns"]):
        tell("user_message_chunk", messageId=f"old_{at}_u", content=text(said))
        for update in more:
            tell(update.pop("sessionUpdate"), **update)
        tell("agent_message_chunk", messageId=f"old_{at}_a", content=text(answer))


def past(cursor):
    files = sorted(os.listdir(KEPT)) if os.path.isdir(KEPT) else []
    all = [read(name[:-5]) for name in files]
    items = [{"sessionId": one["id"], "cwd": one["cwd"], "title": one["turns"][0][0], "updatedAt": "2026-01-05T09:00:00.000Z"}
             for one in all if one["turns"]]
    at = int(cursor or 0)
    return {"sessions": items[at:at + 2], **({"nextCursor": str(at + 2)} if at + 2 < len(items) else {})}


def does(line):
    global session
    method, params, id = line.get("method"), line.get("params") or {}, line.get("id")
    if method is None:
        event = waits.pop(id)
        event.answer = line["result"]["outcome"]
        return event.set()
    result = {}
    if method == "initialize":
        result = {"protocolVersion": 1, "agentCapabilities": {
            "loadSession": True, "promptCapabilities": {"image": True}, "sessionCapabilities": {"list": {}, "resume": {}}}}
    elif method == "session/new":
        session = f"ses_{time.time_ns():x}"
        result = {"sessionId": session, "configOptions": options()}
    elif method in ("session/load", "session/resume"):
        session = params["sessionId"]
        if not os.path.exists(path(session)):
            return say({"id": id, "error": {"code": -32602, "message": f"Session not found: {session}"}})
        if method == "session/load":
            again()
        result = {"configOptions": options()}
    elif method == "session/list":
        result = past(params.get("cursor"))
    elif method == "session/set_config_option":
        chosen[params["configId"]] = params["value"]
        result = {"configOptions": options()}
    elif method == "session/prompt":
        stopped.clear()
        said = "".join(part.get("text", "") for part in params["prompt"])
        return threading.Thread(target=answers, args=(id, said), daemon=True).start()
    elif method == "session/cancel":
        for event in waits.values():
            event.answer = {"outcome": "cancelled"}
            event.set()
        return stopped.set()
    say({"id": id, "result": result})


def helper(name):
    """The path of this file is in its words, so that a test finds it."""
    return subprocess.Popen([f"/made/up/{name}", "-f", "/dev/null", os.path.realpath(__file__)], executable="/usr/bin/tail",
                            start_new_session=True, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)


def end(code):
    for one in filter(None, (server, terminals)):
        one.kill()
        one.wait()
    os._exit(code)


server, terminals = helper("opencode-server"), None
signal.signal(signal.SIGTERM, lambda *_: end(143))
if os.environ.get("PD_TEST_ACP") == "silent":
    time.sleep(1000)
for line in sys.stdin:
    does(json.loads(line))
end(0)
