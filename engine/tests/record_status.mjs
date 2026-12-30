#!/usr/bin/env node
// Write down what Playdown's window before 2.0 makes of a terminal: the `is`
// lines in tests/status/. The engine has to say the same (src/term/signs.rs).
//
//   node engine/tests/record_status.mjs <Playdown with node_modules> engine/tests/status/*.txt
//   node engine/tests/record_status.mjs <...> --random 7 > engine/tests/status/random.txt
//
// Runs the window's own code: its list of terminals, the rules in its view, and
// its xterm.js. The time is made up, so every run writes the same. The lines:
//
//   after 1000        so many milliseconds go by
//   output "..."      the program writes this; "${x*3000}" is 3000 times x
//   bytes 1b5b        the same, for what is no text by itself
//   typed "..."       what the terminal hands to the program
//   shown, hidden     someone has it on screen, or not
//   is {...}          status, title and the last exit code (written by this)
import { readFileSync, writeFileSync } from "node:fs";
import { createRequire, registerHooks, stripTypeScriptTypes } from "node:module";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";

const [folder, ...rest] = process.argv.slice(2);
if (!rest.length) {
  console.error("record_status.mjs <folder of Playdown> <file> ... | --random <seed>");
  process.exit(2);
}
const root = resolve(folder);

// ---- time --------------------------------------------------------------------

let now = Date.parse("2026-01-05T09:00:00Z");
let timers = [];
let n = 0;
const later = setImmediate;
const settled = async () => {
  for (let i = 0; i < 5; i++) await new Promise((r) => later(r));
};
Date.now = () => now;
globalThis.setTimeout = (f, ms = 0) => (timers.push({ n: ++n, at: now + ms, f }), n);
globalThis.setInterval = (f, ms) => (timers.push({ n: ++n, at: now + ms, f, every: ms }), n);
globalThis.clearTimeout = globalThis.clearInterval = (id) => void (timers = timers.filter((t) => t.n !== id));
async function wait(ms) {
  const end = now + ms;
  for (;;) {
    const t = timers.filter((x) => x.at <= end).sort((a, b) => a.at - b.at || a.n - b.n)[0];
    if (!t) break;
    now = t.at;
    if (t.every) t.at += t.every;
    else timers = timers.filter((x) => x !== t);
    t.f();
    await settled();
  }
  now = end;
}

// ---- the window, as far as its code asks for it --------------------------------

globalThis.self = globalThis.window = globalThis;
globalThis.document = { hasFocus: () => true };
const STAND_INS = {
  "@tauri-apps/api/core": 'export const invoke = async (cmd) => (cmd === "default_shell" ? "sh" : null);',
  "@tauri-apps/api/event": "export const listen = async () => () => {};",
  "@tauri-apps/api/webviewWindow": 'export const getCurrentWebviewWindow = () => ({ label: "main" });',
  "./settings.svelte": "export const settings = { agentNotifications: false };",
  "./workspace.svelte": 'export const workspace = { root: "/work" };',
  "../tauri/notify": "export const notifyNative = async () => {};",
};
const from = createRequire(join(root, "package.json"));
const { compileModule } = from("svelte/compiler");
const { Terminal } = from("@xterm/xterm");
registerHooks({
  resolve(spec, ctx, next) {
    if (ctx.parentURL?.includes("/src/") && spec in STAND_INS) return { url: `standin:${spec}`, shortCircuit: true };
    try {
      return next(spec, ctx);
    } catch (e) {
      if (spec.startsWith(".") && !spec.endsWith(".ts")) return next(`${spec}.ts`, ctx);
      throw e;
    }
  },
  load(url, ctx, next) {
    if (url.startsWith("standin:")) return { format: "module", source: STAND_INS[url.slice(8)], shortCircuit: true };
    if (!url.endsWith(".svelte.ts")) return next(url, ctx);
    const js = stripTypeScriptTypes(readFileSync(new URL(url), "utf8"));
    return { format: "module", source: compileModule(js, { filename: url, generate: "client" }).js.code, shortCircuit: true };
  },
});
const { terminal } = await import(pathToFileURL(join(root, "src/lib/stores/terminal.svelte.ts")));

/** A rule that is written in the view itself, out of its text. */
const view = readFileSync(join(root, "src/lib/components/TerminalView.svelte"), "utf8");
function rule(begins, ends) {
  const at = view.indexOf(begins);
  const end = view.indexOf(ends, at);
  if (at < 0 || end < 0) throw new Error(`the view has no "${begins}"`);
  return (0, eval)(stripTypeScriptTypes(`(${view.slice(at + begins.length, end)})`, { mode: "strip" }));
}
const WAIT_RE = rule("const WAIT_RE = ", ";\n");
const ANSI_RE = rule("const ANSI_RE = ", ";\n");
const isUserKeystroke = rule("const isUserKeystroke = ", ";\n    // Reclaim");

/** A terminal in the window, wired as its view does it. */
function open() {
  const id = terminal.create();
  const other = terminal.create();
  terminal.setActive(id);
  const term = new Terminal({ cols: 80, rows: 24, allowProposedApi: true });
  term.onTitleChange((t) => terminal.setTitle(id, t));
  term.onBell(() => terminal.noteBell(id));
  term.parser.registerOscHandler(133, (data) => {
    if (data === "C") terminal.noteCommandStart(id);
    else if (data.startsWith("D")) {
      const code = parseInt(data.split(";")[1] ?? "0", 10);
      terminal.noteCommandEnd(id, Number.isFinite(code) ? code : 0);
    }
    return true;
  });
  const decoder = new TextDecoder("utf-8", { fatal: false });
  let tail = "";
  return {
    async output(bytes) {
      term.write(bytes);
      terminal.noteOutput(id, bytes.length);
      tail = (tail + decoder.decode(bytes, { stream: true }).replace(ANSI_RE, "")).slice(-240);
      if (WAIT_RE.test(tail)) {
        terminal.noteWaiting(id);
        tail = "";
      }
      await wait(0); // xterm reads it a moment later
    },
    typed: (text) => void (isUserKeystroke(text) && terminal.noteInput(id)),
    shown: () => terminal.setActive(id),
    hidden: () => terminal.setActive(other),
    is() {
      const s = terminal.sessions.find((x) => x.id === id);
      return { status: s.status, title: s.title, exit: s.lastExit };
    },
    close() {
      terminal.close(id);
      terminal.close(other);
      term.dispose();
    },
  };
}

// ---- the recordings ------------------------------------------------------------

const long = (s) => s.replace(/\$\{(.)\*(\d+)\}/gu, (_, c, times) => c.repeat(+times));

async function play(text) {
  const term = open();
  const out = [];
  let was;
  for (const line of text.replace(/\n$/, "").split("\n")) {
    const [what, ...words] = line.split(" ");
    const arg = words.join(" ");
    if (what === "is") continue;
    out.push(line);
    if (!what || what === "#") continue;
    if (what === "after") await wait(+arg);
    else if (what === "output") await term.output(Buffer.from(long(JSON.parse(arg))));
    else if (what === "bytes") await term.output(Buffer.from(arg, "hex"));
    else if (what === "typed") term.typed(JSON.parse(arg));
    else if (what === "shown" || what === "hidden") term[what]();
    else throw new Error(`what is "${line}"?`);
    const is = JSON.stringify(term.is());
    if (is !== was) out.push(`is ${is}`);
    was = is;
  }
  term.close();
  return out.join("\n") + "\n";
}

/** Anything, in any order. Not a sequence that is cancelled or cut before its
 *  first letters: the window takes some of what follows for a part of it, and the
 *  engine does not. */
function random(seed) {
  const upTo = (most) => (seed = (seed * 48271) % 2147483647) % most;
  const one = (list) => list[upTo(list.length)];
  const said = [
    () => `\${x*${one([1, 100, 127, 128, 500, 512, 600, 1999, 2001, 5000])}}`,
    () => one(["\x07", "\x1b]0;busy\x07", "\x1b]2; \x07", "\x1b]0;\u2733 caf\u00e9\x1b\\", "\x1b[2J\x1b[H", "\x1b[?25l"]),
    () => one(["\x1b]133;C\x07", "\x1b]133;D;0\x07", "\x1b]133;D;130\x07", "\x1b]133;D\x07", "\x1b]133;A\x07"]),
    () => one(["Waiting for 1 dynamic ", "workflow", " to finish\r\n", "Running 3 agents", "\r\n", "tasks"]),
    () => one(["\x1bPq\x07\x1b\\", "\x1b]52;c;\x07", "\u{1f389}", "\x1b(B", "\x1b]0;cut"]),
  ];
  const lines = [`# Anything, in any order (--random). The rules say what comes of it.`];
  for (let i = 0; i < 600; i++) {
    const what = upTo(10);
    if (what < 4) lines.push(`after ${one([1, 200, 399, 400, 1000, 1000, 2000, 5000])}`);
    else if (what < 8) {
      const text = one(said)() + (upTo(3) ? "" : one(said)());
      lines.push(`output ${JSON.stringify(text)}`);
      // The engine takes no title of thousands of letters, so it ends here.
      if (text.includes("cut")) lines.push('output " in two\\u0007"');
    }
    else if (what < 9) lines.push(`typed ${JSON.stringify(one(["a", "\r", "\x03", "\x1b[A", "\x1b[I", "\x1b[<0;1;1M", "\x1b[200~p"]))}`);
    else lines.push(one(["shown", "hidden"]));
  }
  return lines.join("\n") + "\n";
}

if (rest[0] === "--random") {
  process.stdout.write(await play(random(+rest[1])));
} else {
  for (const file of rest) writeFileSync(file, await play(readFileSync(file, "utf8")));
}
process.exit(0);
