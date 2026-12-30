#!/usr/bin/env python3
"""That the checker notices: python3 contract/check_test.py"""
import json, os, socket, tempfile, threading, unittest

import check
from check import Differs, Example, NotThere, Talk, match

check.SOON, check.QUIET = 0.5, 0.2

HELLO = {"ev": "hello", "proto": 12}
OPEN = 'phone → WS /ws\nphone ← 101\n'


class Scripted:
    """A program that answers every connection with the same bytes."""
    known = {}

    def __init__(self, answer, stay=True):
        self.answer, self.stay, self.kept = answer, stay, []

    def connect(self):
        ours, theirs = socket.socketpair()

        def serve():
            theirs.recv(65536)
            theirs.sendall(self.answer)
            if self.stay:
                self.kept.append(theirs)
            else:
                theirs.close()
        threading.Thread(target=serve).start()
        return ours


def frames(*messages):
    out = b"HTTP/1.1 101 Switching Protocols\r\nupgrade: websocket\r\n\r\n"
    for m in messages:
        data = json.dumps(m).encode()
        out += bytes([0x81, len(data)]) + data
    return out


def http(status, body, *headers):
    lines = [f"HTTP/1.1 {status} x", *headers, "", ""]
    return "\r\n".join(lines).encode() + body.encode()


def example(text):
    with tempfile.NamedTemporaryFile("w", suffix=".txt", encoding="utf-8") as f:
        f.write(text)
        f.flush()
        return Example(f.name)


def talk(target, text):
    Talk(target, example(text), False).run()


class Values(unittest.TestCase):
    def refuses(self, want, got, known=None, **how):
        with self.assertRaises(Differs):
            match(want, got, {} if known is None else known, **how)

    def test_the_fields_are_exactly_those_of_the_example(self):
        match({"a": 1, "b": [None, "x"]}, {"b": [None, "x"], "a": 1}, {})
        self.refuses({"a": 1}, {"a": 1, "engine": {}})
        self.refuses({"a": 1, "b": 2}, {"a": 1})
        self.refuses({"a": {"b": 1}}, {"a": {"b": 1, "c": 2}})
        self.refuses([{"a": 1}], [{"a": 1, "b": 2}])
        self.refuses([1, 2], [1])
        # Only the computer's side may say more, and never less.
        match({"a": 1}, {"a": 1, "b": 2}, {}, more=True)
        self.refuses({"a": 1, "b": 2}, {"a": 1}, more=True)

    def test_a_value_is_the_same_in_kind_too(self):
        for want, got in ((1, True), (0, False), (1, "1"), (None, False), (None, ""), ("1", 1), ({}, []), (1, 1.0)):
            self.refuses(want, got)

    def test_a_hole_takes_its_kind_and_then_only_that_value(self):
        known = {}
        match("${id:id}", "0123456789abcdef", known)
        match({"x": "${id}", "y": "a ${id} b"}, {"x": "0123456789abcdef", "y": "a 0123456789abcdef b"}, known)
        self.refuses("${id}", "fedcba9876543210", known)
        self.refuses("a ${id} b", "a fedcba9876543210 b", known)
        self.refuses("${id:id}", "0123", {})
        self.refuses("${n:int}", "7", {})
        self.refuses("${n:int}", True, {})
        match(["${a:num}", "${b:num}"], [1, 0.25], {})
        match({"x": "${o:object}"}, {"x": {"a": 1}}, {})
        self.refuses("${o:object}", [], {})
        for got in (True, "1", None):
            self.refuses("${n:num}", got, {})
        self.refuses("${t:time}", 5, {})
        self.refuses("${t:text}", None, {})
        match("${t:text?}", None, {})
        self.refuses("${never_seen}", "x", {})
        self.refuses("${a:addrs}", [{"addr": "10.0.0.7:7423", "kind": "wifi"}], {})
        self.refuses("${a:addrs}", [{"addr": "10.0.0.7:7423", "kind": "lan", "name": "x"}], {})
        with self.assertRaises(SystemExit):
            match("${a:kindless}", "x", {})


class Conversations(unittest.TestCase):
    def refuses(self, target, text):
        with self.assertRaises(Differs):
            talk(target, text)

    def test_what_comes_by_itself_is_passed_over_and_nothing_else(self):
        text = OPEN + 'phone ← {"ev":"hello","proto":12}\nphone ← {"ev":"pong"}\n'
        lists, pong = {"ev": "sessions", "sessions": []}, {"ev": "pong"}
        talk(Scripted(frames(HELLO, lists, pong)), text)
        self.refuses(Scripted(frames(HELLO, {"ev": "usage"}, pong)), text)
        self.refuses(Scripted(frames(HELLO, {"no": "ev"}, pong)), text)
        self.refuses(Scripted(frames(HELLO, lists)), text)                  # it never comes
        self.refuses(Scripted(frames(HELLO, lists), stay=False), text)      # closed instead
        self.refuses(Scripted(frames({**HELLO, "engine": {}}, pong)), text)

    def test_the_list_of_devices_may_come_at_any_time(self):
        def devices(*names):
            return {"ev": "remote", "line": {"event": "devices", "devices": list(names)}}
        other = {"ev": "remote", "line": {"event": "urls", "urls": []}}
        pong, start = {"ev": "pong"}, OPEN + "phone ← hello\n"
        talk(Scripted(frames(HELLO, devices("a"), pong)), start + 'phone ← {"ev":"pong"}\n')
        self.refuses(Scripted(frames(HELLO, other, pong)), start + 'phone ← {"ev":"pong"}\n')
        # Asked for, it is waited for until it is as it should be.
        want = start + 'phone ← {"ev":"remote","line":{"event":"devices","devices":["a","b"]}}\n'
        talk(Scripted(frames(HELLO, devices(), devices("a"), devices("a", "b"))), want)
        self.refuses(Scripted(frames(HELLO, devices(), devices("b"))), want)
        self.refuses(Scripted(frames(HELLO, other, devices("a", "b"))), want)

    def test_playdowns_own_number_in_an_answer_means_nothing(self):
        answer = {"ev": "rpc_result", "rid": 1, "ok": True, "result": None}
        text = OPEN + "phone ← hello\n" + "phone ← " + json.dumps(answer) + "\n"
        talk(Scripted(frames(HELLO, answer)), text)
        talk(Scripted(frames(HELLO, {**answer, "cid": 7})), text)
        self.refuses(Scripted(frames(HELLO, {**answer, "more": 7})), text)

    def test_the_made_up_playdown_is_told_what_to_do(self):
        class Acts(Scripted):
            told = []

            def act(self, line):
                self.told.append(line)
        target = Acts(frames(HELLO))
        talk(target, OPEN + "demo → owner t1 Pixel 8\nphone ← hello\n")
        self.assertEqual(target.told, ["owner t1 Pixel 8"])

    def test_a_list_that_comes_again_is_waited_for(self):
        one, two = ({"ev": "nodes", "nodes": [n]} for n in (1, 2))
        text = OPEN + "phone ← hello\nphone ← " + json.dumps(two) + "\n"
        talk(Scripted(frames(HELLO, one, two)), text)
        self.refuses(Scripted(frames(HELLO, one)), text)
        self.refuses(Scripted(frames(HELLO, {"ev": "group", "join": {}}, two)), text)

    def test_another_computer_is_not_this_one(self):
        ours = {"ev": "sessions", "sessions": []}
        theirs, other = {**ours, "node": "a"}, {**ours, "node": "b"}
        text = OPEN + "phone ← hello\nphone ← " + json.dumps(theirs) + "\n"
        talk(Scripted(frames(HELLO, ours, other, theirs)), text)
        self.refuses(Scripted(frames(HELLO, ours)), text)
        answer = {"ev": "rpc_result", "rid": 1, "ok": True, "result": None}
        text = OPEN + "phone ← hello\nphone ← " + json.dumps(answer) + "\n"
        self.refuses(Scripted(frames(HELLO, {**answer, "node": "a"})), text)

    def test_hello_is_the_very_first(self):
        self.refuses(Scripted(frames({"ev": "sessions", "sessions": []}, HELLO)), OPEN + 'phone ← {"ev":"hello","proto":12}\n')

    def test_nothing_and_closed_are_looked_at(self):
        talk(Scripted(frames()), OPEN + "phone ← nothing\n")
        self.refuses(Scripted(frames(HELLO)), OPEN + "phone ← nothing\n")
        self.refuses(Scripted(frames(), stay=False), OPEN + "phone ← nothing\n")
        talk(Scripted(frames(), stay=False), OPEN + "phone ← closed\n")
        self.refuses(Scripted(frames()), OPEN + "phone ← closed\n")

    def test_an_answer_over_http(self):
        as_json = ("content-type: application/json", "cache-control: no-store")
        asked = "phone → GET /info\n"
        talk(Scripted(http(200, '{"a":1}', *as_json), stay=False), asked + 'phone ← 200 {"a":1}\n')
        for answer in (http(200, '{"a":1,"b":2}', *as_json), http(201, '{"a":1}', *as_json),
                       http(200, '{"a":1}', as_json[0]), http(200, '{"a":1}', *as_json, "set-cookie: x=1")):
            self.refuses(Scripted(answer, stay=False), asked + 'phone ← 200 {"a":1}\n')
        plain = "content-type: text/plain; charset=utf-8"
        talk(Scripted(http(404, "no such file", plain), stay=False), asked + 'phone ← 404 "no such file"\n')
        self.refuses(Scripted(http(404, "gone", plain), stay=False), asked + 'phone ← 404 "no such file"\n')
        self.refuses(Scripted(http(404, "gone", plain), stay=False), asked + "phone ← 404\n")


class Programs(unittest.TestCase):
    """What is said about an example that a program cannot have."""

    class Kind:
        has, known, home = {"socket"}, {}, None

        def __init__(self, program, folder, example):
            if example.groups - {"hold"}:
                raise NotThere("has no group x")

        def stop(self):
            pass

    def result(self, text):
        return check.one(self.Kind, "", example(text), False)[0]

    def test_it_is_left_out(self):
        self.assertEqual(self.result("# needs: port\n"), "SKIP")
        self.assertEqual(self.result("# needs: socket\n# group: hold\n"), "PASS")
        self.assertEqual(self.result("# needs: socket\n# group: hold voice\n"), "SKIP")
        self.assertEqual(example("# start: --hold --x\n").start, ["--hold", "--x"])


class Files(unittest.TestCase):
    def test_reading_and_writing_an_example_changes_nothing(self):
        found = [os.path.join(at, f) for at, _, files in os.walk(check.HERE) for f in files if f.endswith(".txt")]
        self.assertTrue(found)
        for path in found:
            with open(path, encoding="utf-8") as f:
                text = f.read()
            again = example(text)
            with tempfile.NamedTemporaryFile("r", encoding="utf-8") as out:
                again.path = out.name
                again.write()
                self.assertEqual(out.read(), text, path)


if __name__ == "__main__":
    unittest.main()
