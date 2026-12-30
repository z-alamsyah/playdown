#!/usr/bin/env python3
"""Write down what Playdown answers about files, git and the computer: the
answers in frozen/rpc/.

    git archive v0.41.1 src-tauri html-preview | tar -x -C /tmp/playdown
    contract/record_rpc.py /tmp/playdown contract/frozen/rpc/files.txt ...

Puts a small test into that copy of the code, which hands over to its own
`rpc::call`, and asks it what the examples ask. Everything happens in a folder
of its own, with a home folder of its own. Fields that change need a
"${name:kind}" in the example first (README.md).
"""
import json, os, re, shutil, socket, subprocess, sys, tempfile, time

from check import Example, Step, Talk, dumps, fill

TEST = '''
#[cfg(test)]
mod record {
    use std::io::{BufRead, Write};

    #[test]
    fn answers() {
        let Ok(path) = std::env::var("PLAYDOWN_RECORD") else { return };
        let (sock, _) = std::os::unix::net::UnixListener::bind(path).unwrap().accept().unwrap();
        for line in std::io::BufReader::new(sock.try_clone().unwrap()).lines() {
            let m: serde_json::Value = serde_json::from_str(&line.unwrap()).unwrap();
            let roots: Option<Vec<String>> = serde_json::from_value(m["roots"].clone()).unwrap();
            let done = tauri::async_runtime::block_on(super::call(m["cmd"].as_str().unwrap(), m["args"].clone(), roots.as_deref()));
            writeln!(&sock, "{}", super::reply(&m["rid"], &serde_json::Value::Null, done)).unwrap();
        }
    }
}
'''


def build(source):
    rpc = os.path.join(source, "src-tauri", "src", "rpc.rs")
    with open(rpc, encoding="utf-8") as f:
        code = f.read()
    if "mod record {" not in code:
        with open(rpc, "a", encoding="utf-8") as f:
            f.write(TEST)
    os.makedirs(os.path.join(source, "dist"), exist_ok=True)    # the page: not looked at
    done = subprocess.run(["cargo", "test", "--locked", "--lib", "--no-run", "--message-format=json"],
                          cwd=os.path.join(source, "src-tauri"), stdout=subprocess.PIPE, text=True, check=True)
    return [m["executable"] for m in map(json.loads, done.stdout.splitlines()) if m.get("executable")][-1]


def record(program, example):
    folder = os.path.realpath(tempfile.mkdtemp(prefix="pdr.", dir="/tmp"))
    home, sock = os.path.join(folder, "home"), os.path.join(folder, "sock")
    os.mkdir(home)
    example.prepare(home)
    env = {"HOME": home, "PATH": os.environ["PATH"], "PLAYDOWN_RECORD": sock}
    process = subprocess.Popen([program, "--exact", "rpc::record::answers"], env=env, stdout=subprocess.DEVNULL)
    while not os.path.exists(sock) and process.poll() is None:
        time.sleep(0.02)
    conn = socket.socket(socket.AF_UNIX)
    conn.connect(sock)
    lines = conn.makefile("rw", encoding="utf-8")

    talk = Talk(type("Released", (), {"known": {"home": home}}), example, True)
    answers = []
    for step in example.steps:
        if not isinstance(step, Step) or not re.match(r'\{"(op|ev)":', step.text):
            continue
        message = fill(json.loads(step.text), talk.known) if step.sent else json.loads(step.text)
        if step.sent:
            # Who only may look sees the one folder that is "open".
            message["roots"] = [f"{home}/made"] if step.who == "view" else None
            lines.write(json.dumps(message) + "\n")
            lines.flush()
            got = json.loads(lines.readline())
            del got["cid"]
            answers.append(got)
        else:
            step.text = dumps(talk.keep(message, answers.pop(0)))
    lines.close()
    conn.close()
    process.wait()
    example.write()
    shutil.rmtree(folder)


if __name__ == "__main__":
    if len(sys.argv) < 3:
        sys.exit(__doc__)
    PROGRAM = build(os.path.abspath(sys.argv[1]))
    for path in sys.argv[2:]:
        record(PROGRAM, Example(path))
