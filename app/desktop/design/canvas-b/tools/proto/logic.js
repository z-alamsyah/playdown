class Component extends DCLogic {
constructor(p) { super(p); this.state = this.first(); }
first() {
  return {
    view: "work", theme: "dark", L: true, D: true, R: true, dockRight: false, details: false,
    ltab: "files", open: { "docs": 1, "src": 1, "src/api": 1, "src/routes": 1 }, ff: "", sq: "", adding: "", addText: "", extra: [],
    sess: SESS.map((x) => ({ ...x })), ctabs: ["wave", "fix"], ctab: "wave", term: {}, chat: {}, draft: "", model: 0, mode: 0,
    ftabs: ["src/api/paging.ts", "docs/plan.md"], ftab: "src/api/paging.ts", dirty: { "src/api/paging.ts": 1 }, foc: "chat",
    outline: false, find: false, fq: "cursor", fi: 1, md: "preview", annot: false, notes: [], texts: {},
    terms: ["dev", "zsh"], tcur: "dev", tout: { zsh: [] }, tin: "", tn: 1,
    show: "all", place: "", sf: "", ssel: "rate", hq: "", hsel: 0, na: { text: "", folder: 0, model: 0, mode: 0, term: false },
    devs: DEVS.map((x) => ({ ...x })), dsel: "mini", left: 299, tab2: false,
    pop: "", menu: "", sect: "General", pq: "", pi: 0, ren: "", toast: "", awake: true, gone: false, ask: "",
  };
}
componentDidMount() {
  this.onKey = (e) => this.key(e);
  window.addEventListener("keydown", this.onKey);
  this.clock = setInterval(() => { if (this.state.pop === "pair") this.setState((s) => ({ left: s.left > 0 ? s.left - 1 : 299 })); }, 1000);
}
componentWillUnmount() { window.removeEventListener("keydown", this.onKey); clearInterval(this.clock); clearTimeout(this.tt); clearTimeout(this.pt); }
set(o) { this.setState(o); }
toast(t) { clearTimeout(this.tt); this.set({ toast: t }); this.tt = setTimeout(() => this.set({ toast: "" }), 2600); }
key(e) {
  const m = e.metaKey || e.ctrlKey, k = e.key.toLowerCase(), s = this.state;
  if (k === "escape") { this.set({ pop: "", menu: "", adding: "" }); return; }
  if (s.pop === "pal") {
    if (k === "arrowdown") { e.preventDefault(); this.set((q) => ({ pi: q.pi + 1 })); }
    if (k === "arrowup") { e.preventDefault(); this.set((q) => ({ pi: Math.max(0, q.pi - 1) })); }
    if (k === "enter") { e.preventDefault(); const f = this.flat[this.pidx]; if (f) f.go(); }
    return;
  }
  if (e.ctrlKey && k === "`") { e.preventDefault(); this.set({ D: !s.D }); return; }
  if (!m) return;
  const map = { k: () => this.pal(), p: () => this.pal(), b: () => this.set({ L: !s.L }), s: () => this.save(), ",": () => this.settings("General"), e: () => this.flipMd(), f: () => this.set({ view: "work", find: true }), n: () => this.popup("new"), t: () => this.newTerm(), o: () => this.popup("place"), j: () => this.set({ D: !s.D }) };
  if (map[k]) { e.preventDefault(); map[k](); }
}
pal() { this.set({ pop: "pal", pq: "", pi: 0, menu: "" }); setTimeout(() => { const i = document.querySelector("[data-pq]"); if (i) i.focus(); }, 30); }
popup(p) {
  const was = this.state.pop;
  this.set({ pop: was === p ? "" : p, menu: "" });
  if (p === "pair" && was !== "pair") {
    this.set({ left: 299 }); clearTimeout(this.pt);
    if (!this.state.devs.some((d) => d.id === "galaxy")) this.pt = setTimeout(() => { if (this.state.pop === "pair") this.set({ pop: "approve", appr: 0 }); }, 5000);
  }
}
settings(sect) { this.set({ pop: "settings", sect, menu: "" }); }
flipMd() { this.set({ view: "work", ftab: this.has("docs/plan.md") ? "docs/plan.md" : this.state.ftab, md: this.state.md === "edit" ? "preview" : "edit" }); }
has(p) { return this.state.ftabs.includes(p); }
save() { const d = { ...this.state.dirty }; const n = Object.keys(d).length; delete d[this.state.ftab]; this.set({ dirty: d }); this.toast(n > Object.keys(d).length ? "Saved" : "Nothing to save"); }
file(p) { const s = this.state; const o = { ...s.open }; let q = p; while (q.includes("/")) { q = q.slice(0, q.lastIndexOf("/")); o[q] = 1; } this.set({ view: "work", pop: "", ftabs: s.ftabs.includes(p) ? s.ftabs : [...s.ftabs, p], ftab: p, open: o, foc: "file" }); }
closeFile(p, force) {
  const s = this.state;
  if (s.dirty[p] && !force) { this.set({ pop: "savetab", ask: p }); return; }
  const i = s.ftabs.indexOf(p), t = s.ftabs.filter((x) => x !== p), d = { ...s.dirty }; delete d[p];
  this.set({ ftabs: t, dirty: d, pop: "", ftab: s.ftab === p ? (t[Math.min(i, t.length - 1)] || "") : s.ftab });
}
openSess(id) {
  const s = this.state, x = s.sess.find((q) => q.id === id); if (!x) return;
  if (x.kind === "term") { this.set({ view: "work", pop: "", D: true, tcur: "dev", terms: s.terms.includes("dev") ? s.terms : ["dev", ...s.terms] }); return; }
  this.set({ view: "work", pop: "", ctabs: s.ctabs.includes(id) ? s.ctabs : [...s.ctabs, id], ctab: id, foc: "chat" });
}
closeChat(id) { const s = this.state, i = s.ctabs.indexOf(id), t = s.ctabs.filter((x) => x !== id); this.set({ ctabs: t, ctab: s.ctab === id ? (t[Math.min(i, t.length - 1)] || "") : s.ctab }); this.toast("Tab closed. The session keeps running."); }
upd(id, o) { this.setState((s) => ({ sess: s.sess.map((x) => (x.id === id ? { ...x, ...o } : x)) })); }
add(id, ...m) { this.setState((s) => ({ chat: { ...s.chat, [id]: [...(s.chat[id] || []), ...m] } })); setTimeout(() => { const l = document.querySelector("[data-list]"); if (l) l.scrollTop = l.scrollHeight; }, 40); }
answer(id, yes, always) {
  this.upd(id, { st: yes ? "work" : "done", tm: "now", now: yes ? "Working" : "Stopped: not allowed", asked: yes ? "yes" : "no" });
  if (!yes) { this.add(id, { md: "I did not run it. Tell me what to do instead." }); return; }
  if (always) this.toast("Will not ask again for this");
  setTimeout(() => { this.upd(id, { st: "done", now: "Finished" }); this.add(id, id === "wave" ? { tool: "Bash", d: "pnpm test --filter paging", t: "6.1s" } : { tool: "Edit", d: "docs/intro.md", t: "+12 −3" }, { md: id === "wave" ? "All 14 paging tests pass. Wave 2 is ready to look at." : "The intro is rewritten." }); }, 2600);
}
send(text) {
  const s = this.state, id = s.ctab, t = (text || s.draft || "").trim(); if (!t || !id) return;
  const x = s.sess.find((q) => q.id === id); if (x.st === "ask") { this.toast("Answer the question first"); return; }
  this.set({ draft: "" }); this.add(id, { me: t }); this.upd(id, { st: "work", tm: "now", now: "Working" });
  clearTimeout(this["r" + id]);
  this["r" + id] = setTimeout(() => { this.upd(id, { st: "done", now: "Finished" }); this.add(id, { md: "This is a sample answer. The prototype does not run Claude." }); }, 2400);
}
stop() { const id = this.state.ctab; clearTimeout(this["r" + id]); this.upd(id, { st: "done", now: "Stopped" }); this.add(id, { md: "Stopped." }); }
start() {
  const s = this.state, n = s.na, t = n.text.trim(), f = FOLDERS[n.folder], id = "n" + Date.now();
  if (n.term) { this.newTerm(); this.set({ pop: "", view: "work" }); return; }
  const name = t ? t.split(/\s+/).slice(0, 4).join(" ") : "New chat";
  this.set({ sess: [{ id, name, st: t ? "work" : "done", tm: "now", folder: f[0], pc: f[1], now: t ? "Working" : "" }, ...s.sess], na: { ...n, text: "" }, view: "work", pop: "", ctabs: [...s.ctabs, id], ctab: id, foc: "chat" });
  if (t) { this.add(id, { me: t }); this["r" + id] = setTimeout(() => { this.upd(id, { st: "done", now: "Finished" }); this.add(id, { md: "This is a sample answer. The prototype does not run Claude." }); }, 2600); }
}
resume(h, fork) { const id = "h" + Date.now(), s = this.state; this.set({ sess: [{ id, name: h.t + (fork ? " (fork)" : ""), st: "done", tm: "now", folder: h.f, pc: h.pc, now: "Resumed" }, ...s.sess], chat: { ...s.chat, [id]: [{ me: h.t }, { md: "This session was resumed from History." }] }, view: "work", ctabs: [...s.ctabs, id], ctab: id, foc: "chat" }); }
newTerm() { const s = this.state, id = "t" + s.tn; this.set({ terms: [...s.terms, id], tcur: id, tn: s.tn + 1, D: true, view: "work", menu: "", tout: { ...s.tout, [id]: [] } }); setTimeout(() => { const i = document.querySelector("[data-tin]"); if (i) i.focus(); }, 40); }
run() {
  const s = this.state, c = s.tin.trim(), id = s.tcur; let o = [];
  const w = c.split(" ")[0];
  if (c === "clear") { this.set({ tin: "", tout: { ...s.tout, [id]: [] } }); return; }
  if (w === "ls") o = ["README.md  docs  index.html  package.json  public  src  tests"];
  else if (w === "pwd") o = ["~/code/web-app"];
  else if (w === "echo") o = [c.slice(5)];
  else if (w === "date") o = ["Wed 30 Dec 10:42"];
  else if (c) o = ["zsh: not in this prototype: " + w + " (try ls, pwd, echo, clear)"];
  this.set({ tin: "", tout: { ...s.tout, [id]: [...(s.tout[id] || []), { c }, ...o.map((t) => ({ t }))].slice(-9) } });
}
approve(ok) {
  const s = this.state; this.set({ pop: "" });
  if (!ok) { this.toast("Galaxy Tab was turned away"); return; }
  this.set({ devs: [...s.devs, { id: "galaxy", k: "tablet", name: "Galaxy Tab", stt: "Connected", on: true, view: s.appr === 1, kind: "Tablet · Playdown app", via: "Android app", when: "30 Dec 2026", seen: "Now" }], dsel: "galaxy", view: "devices" }); this.toast("Paired Galaxy Tab");
}
quit() { const s = this.state; this.set({ menu: "", pop: Object.keys(s.dirty).length ? "quit1" : "quit2" }); if (!Object.keys(s.dirty).length && !s.sess.some((x) => x.st !== "done" && x.pc === "MacBook")) this.set({ pop: "", gone: true }); }
menuDo(l) {
  const s = this.state, w = (o) => this.set({ view: "work", ...o });
  const M = {
    "Settings…": () => this.settings("General"), "Check for updates…": () => this.settings("Updates"), "Quit Playdown": () => this.quit(), "Keyboard shortcuts": () => this.settings("Shortcuts"), "Agent setup…": () => this.settings("Agent setup"),
    "Open folder…": () => this.popup("place"), "New file": () => w({ L: true, ltab: "files", adding: "file" }), "New folder": () => w({ L: true, ltab: "files", adding: "folder" }), "Save": () => this.save(), "Close tab": () => (s.foc === "chat" ? this.closeChat(s.ctab) : this.closeFile(s.ftab)),
    "Find": () => w({ find: true }), "Find in files": () => w({ L: true, ltab: "search" }), "Work": () => w({}), "Sessions": () => this.set({ view: "sessions" }), "Devices": () => this.set({ view: "devices" }), "Left column": () => w({ L: !s.L }), "Outline": () => w({ outline: !s.outline }), "Dock": () => w({ D: !s.D }),
    "Edit or preview": () => this.flipMd(), "Annotate": () => { this.file("docs/plan.md"); this.set({ md: "preview", annot: true }); }, "Theme": () => this.set({ theme: s.theme === "dark" ? "light" : "dark" }), "New agent": () => this.popup("new"), "New agent in terminal": () => { this.popup("new"); this.set({ na: { ...s.na, term: true } }); }, "Resume session…": () => this.set({ view: "sessions" }), "Keep awake": () => this.set({ awake: !s.awake }), "Show as terminal": () => w({ term: { ...s.term, [s.ctab]: !s.term[s.ctab] } }),
    "New terminal": () => this.newTerm(), "Search everything": () => this.pal(), "Go to file": () => this.pal(), "Commands…": () => this.pal(),
  };
  this.set({ menu: "" }); if (M[l]) M[l](); else this.toast("“" + l + "” is not in this prototype");
}
other(e) {
  const b = e.target.closest("button"); if (!b) { if (this.state.menu && !e.target.closest(".mb")) this.set({ menu: "" }); return; }
  if (b.hasAttribute("data-w")) return;
  const menu = b.closest(".menu"); if (menu) { this.menuDo((b.querySelector("span") || b).textContent); return; }
  if (b.classList.contains("sw")) { const on = b.classList.toggle("on"); b.setAttribute("aria-checked", on); return; }
  const seg = b.closest(".seg,.swt"); if (seg) { seg.querySelectorAll("button").forEach((x) => x.classList.toggle("on", x === b)); return; }
  this.toast("Not in this prototype. The design board shows it.");
}
pcLine(id, all, cnt) {
  if (id === "studio") return "Last seen 3 h ago · trying again";
  const l = all.filter((x) => x.pc === (id === "mac" ? "MacBook" : "Mac mini")), a = cnt("ask", l), w = cnt("work", l);
  return l.length + " sessions · " + (a ? a + (a === 1 ? " needs you" : " need you") : w + " working");
}
renderVals() {
  const s = this.state, v = { props: 0 }, on = (c) => (c ? "on" : ""), S = (o) => () => this.set(o);
  const icon = (n) => { const o = {}; o["i_" + iconOf(n)] = true; return o; };
  const plain = (x) => ({ s_ask: x.st === "ask", s_work: x.st === "work", s_done: x.st === "done" });
  const all = s.sess.map((x) => ({ ...x, ...plain(x), pl: x.folder + " · " + x.pc, isTerm: x.kind === "term", cls: x.st === "ask" ? "ask" : "", open: () => this.openSess(x.id), yes: () => this.answer(x.id, true), always: () => this.answer(x.id, true, true), no: () => this.answer(x.id, false), pick: S({ ssel: x.id, view: "sessions" }) }));
  const cnt = (st, l = all) => l.filter((x) => x.st === st).length;
  const groups = (l) => [["ask", "Needs you"], ["work", "Working"], ["done", "Done"]].map(([st, name]) => ({ name, items: l.filter((x) => x.st === st), n: cnt(st, l) })).filter((g) => g.n);
  // frame
  Object.assign(v, { cls: "pd " + s.theme + " o2", gone: s.gone, live: !s.gone, reopen: () => this.set({ ...this.first() }), other: (e) => this.other(e), themeName: { dark: "Dark", dim: "Dimmed", light: "Light" }[s.theme],
    flipTheme: S({ theme: s.theme === "dark" ? "light" : "dark" }), tAuto: S({ theme: "dark" }), tDark: S({ theme: "dark" }), tDim: S({ theme: "dim" }), tLight: S({ theme: "light" }), cDark: on(s.theme === "dark"), cDim: on(s.theme === "dim"), cLight: on(s.theme === "light"),
    work: s.view === "work", sessions: s.view === "sessions", devices: s.view === "devices", cWork: on(s.view === "work"), cSess: on(s.view === "sessions"), cDev: on(s.view === "devices"), goWork: S({ view: "work", pop: "" }), goSess: S({ view: "sessions", pop: "" }), goDev: S({ view: "devices", pop: "" }),
    nAsk: cnt("ask"), hasAsk: cnt("ask") > 0, nWork: cnt("work"), hasWork: cnt("work") > 0, needText: cnt("ask") === 1 ? "1 needs you" : cnt("ask") + " need you", showAsk: S({ view: "sessions", show: "ask", place: "", sf: "" }), showWork: S({ view: "sessions", show: "work", place: "", sf: "" }), showAll: S({ view: "sessions", show: "all", place: "" }),
    nDev: s.devs.filter((d) => d.on && d.id !== "mac").length + " devices", cAwake: s.awake ? "it lit" : "it", flipAwake: S({ awake: !s.awake }), awakeText: s.awake ? "Awake" : "May sleep",
    fL: S({ L: !s.L, view: "work" }), fD: S({ D: !s.D, view: "work" }), fR: S({ R: !s.R, view: "work" }), cL: on(s.view === "work" && s.L), cD: on(s.view === "work" && s.D), cR: on(s.view === "work" && s.R), meters: !(s.view === "work" && s.R),
    toast: s.toast, hasToast: !!s.toast, openPal: () => this.pal(), openPlace: () => this.popup("place"), openNew: () => this.popup("new"), openPair: () => this.popup("pair"), closePop: S({ pop: "" }), stopEv: (e) => e.stopPropagation() });
  ["new", "place", "pair", "pal", "approve", "savetab", "quit1", "quit2", "remove", "rename"].forEach((p) => { v["p_" + p] = s.pop === p; });
  v.scrim = ["approve", "savetab", "quit1", "quit2", "remove", "rename"].includes(s.pop); v.setStyle = s.pop === "settings" ? "position:absolute;inset:0;z-index:20" : "display:none";
  MENUS.forEach((m) => { v["m_" + m] = s.menu === m; v["o_" + m] = S({ menu: s.menu === m ? "" : m, pop: "" }); v["c_" + m] = s.menu === m ? "background:var(--sc)" : ""; });
  // files
  const dirs = [...DIRS, ...s.extra.filter((x) => x.dir).map((x) => x.p)], files = [...Object.keys(FILES), ...s.extra.filter((x) => !x.dir).map((x) => x.p)];
  const par = (p) => (p.includes("/") ? p.slice(0, p.lastIndexOf("/")) : ""), base = (p) => p.slice(p.lastIndexOf("/") + 1), dep = (p) => p.split("/").length - 1;
  const rows = [], walk = (d) => {
    dirs.filter((x) => par(x) === d).sort().forEach((x) => { const o = !!s.open[x]; rows.push({ dir: true, open: o, shut: !o, name: base(x), d: dep(x), c: "tr d", ...dirIcon(base(x)), go: () => { const q = { ...s.open }; if (o) delete q[x]; else q[x] = 1; this.set({ open: q }); } }); if (o) walk(x); });
    files.filter((x) => par(x) === d).sort((a, b) => a.toLowerCase().localeCompare(b.toLowerCase())).forEach((x) => rows.push(frow(x, dep(x))));
  }, frow = (x, d) => ({ file: true, name: base(x), d, c: "tr f" + (x === s.ftab ? " sel" : ""), ...icon(x), go: () => this.file(x) });
  if (s.ff.trim()) files.filter((x) => base(x).toLowerCase().includes(s.ff.trim().toLowerCase())).forEach((x) => rows.push(frow(x, 0))); else walk("");
  const addKey = (e) => { if (e.key === "Enter") { const n = s.addText.trim(); if (n) { const dir = s.adding === "folder"; this.set({ extra: [...s.extra, { p: n, dir }], adding: "", addText: "" }); if (!dir) this.file(n); this.toast((dir ? "Folder" : "File") + " created"); } } if (e.key === "Escape") this.set({ adding: "", addText: "" }); };
  Object.assign(v, { rows, noRows: !rows.length, ff: s.ff, onFf: (e) => this.set({ ff: e.target.value }), lFiles: s.ltab === "files", lSearch: s.ltab === "search", cFiles: on(s.ltab === "files"), cSearch: on(s.ltab === "search"), toFiles: S({ ltab: "files" }), toSearch: S({ ltab: "search" }), showL: s.L, showR: s.R || s.details, showD: s.D,
    addFile: S({ adding: "file", addText: "" }), addFolder: S({ adding: "folder", addText: "" }), adding: !!s.adding, addPh: s.adding === "folder" ? "Folder name" : "File name", addText: s.addText, onAdd: (e) => this.set({ addText: e.target.value }), addKey });
  const lines = (p) => (s.texts[p] ?? FILES[p] ?? "").split("\n"), q = s.sq.trim().toLowerCase(); let found = [], total = 0;
  if (q.length > 1) files.forEach((p) => { const h = []; lines(p).forEach((l, i) => { const a = l.toLowerCase().indexOf(q); if (a >= 0) { total++; if (h.length < 4) h.push({ n: i + 1, a: l.slice(Math.max(0, a - 14), a), b: l.slice(a, a + q.length), z: l.slice(a + q.length, a + q.length + 22), go: () => this.file(p) }); } }); if (h.length) found.push({ name: base(p), path: par(p), n: h.length, hits: h, ...icon(p) }); });
  Object.assign(v, { sq: s.sq, onSq: (e) => this.set({ sq: e.target.value }), found, foundText: total + (total === 1 ? " match in " : " matches in ") + found.length + (found.length === 1 ? " file" : " files"), hasFound: found.length > 0, noFound: q.length > 1 && !found.length });
  // chat pane
  const cur = all.find((x) => x.id === s.ctab) || {}, msgs = (s.chat[s.ctab] || GEN[s.ctab] || []).map((m) => ({ ...m, isMe: !!m.me, isMd: !!m.md, isTool: !!m.tool }));
  const tm = !!s.term[s.ctab];
  Object.assign(v, { ctabs: s.ctabs.map((id) => { const x = all.find((y) => y.id === id) || {}; return { ...x, c: "tab" + (id === s.ctab ? " on" : ""), cur: id === s.ctab, go: S({ ctab: id, foc: "chat" }), close: () => this.closeChat(id) }; }), hasChat: s.ctabs.length > 0, chatPane: "pane" + (s.foc === "chat" ? " foc" : ""), filePane: "pane" + (s.foc === "file" ? " foc" : ""), focChat: () => { if (s.foc !== "chat") this.set({ foc: "chat" }); }, focFile: () => { if (s.foc !== "file") this.set({ foc: "file" }); },
    asChat: !tm, asTerm: tm, cChat: on(!tm), cTerm: on(tm), toChat: S({ term: { ...s.term, [s.ctab]: false } }), toTerm: S({ term: { ...s.term, [s.ctab]: true } }), isWave: s.ctab === "wave", isFix: s.ctab === "fix", permAsk: s.ctab === "wave" && cur.st === "ask", permYes: s.ctab === "wave" && cur.asked === "yes", introAsk: s.ctab === "intro" && cur.st === "ask", yes: () => this.answer(s.ctab, true), always: () => this.answer(s.ctab, true, true), no: () => this.answer(s.ctab, false), msgs, noMsgs: !msgs.length && !["wave", "fix"].includes(s.ctab) && cur.st !== "ask",
    stAsk: cur.st === "ask", stWork: cur.st === "work", stDone: cur.st === "done", curName: cur.name, curPl: cur.pl, curTm: cur.tm, curState: { ask: "Needs you", work: "Working", done: "Done" }[cur.st], draft: s.draft, onDraft: (e) => this.set({ draft: e.target.value }), draftKey: (e) => { if (e.key === "Enter" && !e.shiftKey) { e.preventDefault(); this.send(); } }, send: () => this.send(), stop: () => this.stop(), model: MODELS[s.model], nextModel: S({ model: (s.model + 1) % MODELS.length }), nextMode: () => { const m = (s.mode + 1) % MODES.length; this.set({ mode: m }); this.toast("Mode: " + MODES[m]); }, mode: MODES[s.mode], fDetails: S({ details: !s.details }), cDetails: s.details ? "tool on" : "tool", details: s.details, activity: !s.details, others: groups(all.filter((x) => x.folder !== "web-app")), nAll: "All " + all.length });
  // file pane
  const f = s.ftab, txt = s.texts[f] ?? FILES[f] ?? "", isMd = f.endsWith(".md"), noteOf = (k) => s.notes.findIndex((n) => n.k === k), prev = isMd && s.md === "preview", fq = s.find ? s.fq.trim().toLowerCase() : ""; let hit = 0;
  const seg = (l) => { if (!fq) return [{ t: l }]; const r = []; let i = 0, a; while ((a = l.toLowerCase().indexOf(fq, i)) >= 0) { if (a > i) r.push({ t: l.slice(i, a) }); r.push({ t: l.slice(a, a + fq.length), c: "hit", n: hit++ }); i = a + fq.length; } r.push({ t: l.slice(i) }); return r; };
  const code = txt.split("\n").map((l, i) => ({ n: i + 1, c: "ln" + (f === "src/api/paging.ts" && i === 16 ? " cur" : ""), segs: paint(l, f, seg, !fq) }));
  const at = hit ? ((s.fi % hit) + hit) % hit : 0; code.forEach((l) => l.segs.forEach((g) => { if (g.c === "hit" && g.n === at) { g.c = "hit now"; l.c = "ln cur"; } }));
  const blocks = []; if (prev) txt.split("\n").forEach((l, i) => { if (!l.trim()) return; const k = f + i, t = l.replace(/^(#+|-) /, "").replace(/`/g, ""), n = noteOf(k); blocks.push({ h1: l.startsWith("# "), h2: l.startsWith("## "), li: l.startsWith("- "), p: !/^(#+|-) /.test(l), t, an: n >= 0 ? "an" : "", has: n >= 0, num: n + 1, st: s.annot ? "cursor:pointer" : "", pick: () => { if (s.annot && n < 0) { this.set({ notes: [...s.notes, { k, q: t, t: "" }] }); setTimeout(() => { const e = document.querySelectorAll("[data-note]"); if (e.length) e[e.length - 1].focus(); }, 40); } } }); });
  const notes = s.notes.filter((n) => n.k.startsWith(f)), ol = txt.split("\n").map((l) => { let m; if ((m = /^export async function\*? (\w+)/.exec(l)) || (m = /function (\w+)/.exec(l))) return { kd: "fn", t: m[1] }; if ((m = /^export type (\w+)/.exec(l))) return { kd: "type", t: m[1] }; if ((m = /^(?:export )?const (\w+)/.exec(l))) return { kd: "const", t: m[1] }; if ((m = /^#+ (.*)/.exec(l))) return { kd: "§", t: m[1] }; return null; }).filter(Boolean);
  const words = txt.split(/\s+/).filter(Boolean).length, dirtyNow = !!s.dirty[f];
  Object.assign(v, { ftabs: s.ftabs.map((p) => ({ name: base(p), ...icon(p), c: "tab" + (p === f ? " on" : ""), cur: p === f, ud: !!s.dirty[p], go: S({ ftab: p, foc: "file" }), close: () => this.closeFile(p) })), hasFile: s.ftabs.length > 0, nothing: !s.ftabs.length && !s.ctabs.length, isMd, cEdit: on(s.md === "edit"), cPrev: on(s.md === "preview"), toEdit: S({ md: "edit" }), toPrev: S({ md: "preview" }),
    crumbs: par(f) ? par(f).split("/").map((t) => ({ t })) : [], fname: base(f), fpath: f, ...Object.fromEntries(Object.entries(icon(f)).map(([k, x]) => ["f" + k, x])), code, showCode: !!f && !isMd, preview: prev, editing: isMd && !prev, text: txt, onText: (e) => this.set({ texts: { ...s.texts, [f]: e.target.value }, dirty: { ...s.dirty, [f]: 1 } }), blocks,
    cAnnot: s.annot ? "tool on" : "tool", fAnnot: () => { if (!isMd) { this.toast("Open plan.md to try notes"); return; } this.set({ annot: !s.annot, md: "preview" }); }, notesOn: prev && s.annot, noNotes: !notes.length, notes: notes.map((n) => ({ ...n, num: noteOf(n.k) + 1, on: (e) => this.set({ notes: s.notes.map((x) => (x.k === n.k ? { ...x, t: e.target.value } : x)) }), del: () => this.set({ notes: s.notes.filter((x) => x.k !== n.k) }) })), hasNotes: notes.length > 0,
    sendNotes: () => { const x = all.find((y) => y.id === s.ctab); if (!x) { this.toast("Open a chat first"); return; } if (x.st === "ask") { this.toast("Answer the question in the chat first"); return; } this.send(base(f) + ": " + notes.map((n) => "“" + n.q + "” " + n.t).join("; ")); this.set({ notes: s.notes.filter((n) => !n.k.startsWith(f)), annot: false, foc: "chat" }); }, sendTo: "Send to " + (cur.name || "chat"),
    cFind: s.find && !isMd ? "tool on" : "tool", fFind: () => { if (isMd) { this.toast("Open a code file to try Find"); return; } this.set({ find: !s.find }); }, find: s.find && !prev && !isMd, fq: s.fq, onFq: (e) => this.set({ fq: e.target.value, fi: 0 }), fcount: hit ? at + 1 + " of " + hit : "None", fNext: S({ fi: s.fi + 1 }), fPrev: S({ fi: s.fi - 1 }), cOutline: s.outline ? "tool on" : "tool", fOutline: S({ outline: !s.outline }), outline: s.outline, ol, noOl: !ol.length,
    dirtyNow, status: s.view === "work" && !!f, lines: txt.split("\n").length + " lines · " + words + " words · " + txt.length + " chars", save: () => this.save() });
  // dock
  const tname = (t) => ({ dev: "pnpm dev", zsh: "zsh" }[t] || "zsh " + t.slice(1));
  Object.assign(v, { terms: s.terms.map((t) => ({ name: tname(t), c: "tab" + (t === s.tcur ? " on" : ""), cur: t === s.tcur, run: t === "dev", idle: t !== "dev", go: S({ tcur: t }), close: () => { const l = s.terms.filter((x) => x !== t); this.set({ terms: l, tcur: l[0] || "", D: l.length > 0 }); if (t === "dev") this.set({ sess: s.sess.filter((x) => x.id !== "dev") }); } })), isDev: s.tcur === "dev", isSh: !!s.tcur && s.tcur !== "dev", tout: (s.tout[s.tcur] || []).map((x) => ({ ...x, isC: "c" in x, isT: "t" in x })), tin: s.tin, onTin: (e) => this.set({ tin: e.target.value }), tinKey: (e) => { if (e.key === "Enter") this.run(); }, newTerm: () => this.newTerm(),
    ccStyle: s.dockRight ? "flex-direction:row" : "", dockStyle: s.dockRight ? "width:385px;height:auto;border-top:0;border-left:1px solid var(--line);overflow:hidden" : "overflow:hidden", dockCls: s.dockRight ? "dock rt" : "dock", cBot: on(!s.dockRight), cRight: on(s.dockRight), toBot: S({ dockRight: false }), toRight: S({ dockRight: true, R: false, D: true }) });
  // sessions view
  const vis = all.filter((x) => (s.show === "all" || x.st === s.show) && (!s.place || x.pl === s.place || x.pc === s.place) && x.name.toLowerCase().includes(s.sf.trim().toLowerCase()));
  const win = (x) => (s.ctabs.includes(x.id) || (x.id === "dev" && s.terms.includes("dev")) ? "This window" : x.win || "");
  Object.assign(v, { nAllN: all.length, nDone: cnt("done"), cAll: "fr" + (s.show === "all" && !s.place ? " sel" : ""), cNeed: "fr" + (s.show === "ask" ? " sel" : ""), cWk: "fr" + (s.show === "work" ? " sel" : ""), cDn: "fr" + (s.show === "done" ? " sel" : ""), fAll: S({ show: "all", place: "" }), fNeed: S({ show: "ask", place: "" }), fWk: S({ show: "work", place: "" }), fDn: S({ show: "done", place: "" }),
    places: ["MacBook", "Mac mini"].flatMap((pc) => { const l = all.filter((x) => x.pc === pc), pick = (p) => ({ c: "fr" + (s.place === p ? " sel" : ""), go: S({ place: s.place === p ? "" : p, show: "all" }) }); return l.length ? [{ name: pc, n: l.length, d: 0, lap: pc === "MacBook", desk: pc !== "MacBook", ...pick(pc) }, ...[...new Set(l.map((x) => x.folder))].map((fo) => ({ name: fo, n: l.filter((x) => x.folder === fo).length, d: 1, fold: true, ...pick(fo + " · " + pc) }))] : []; }),
    sgroups: groups(vis).map((g) => ({ ...g, items: g.items.map((x) => ({ ...x, win: win(x), hasWin: !!win(x), sel: s.ssel === x.id && x.st !== "ask", plainRow: !(s.ssel === x.id) && x.st !== "ask", qk: x.id === "wave" ? "Run" : "Edit", qv: x.id === "wave" ? "pnpm test --filter paging" : "docs/intro.md" })) })), noSess: !vis.length, sub: all.length + " on " + new Set(all.map((x) => x.pc)).size + " computers", sf: s.sf, onSf: (e) => this.set({ sf: e.target.value }), newWin: () => this.toast("Opens its own window. The prototype shows one."),
    hist: HIST.map((h, i) => ({ ...h, i })).filter((h) => (h.t + h.f + h.pc).toLowerCase().includes(s.hq.trim().toLowerCase())).map((h) => ({ ...h, me: h.f + " · " + h.pc + " · " + h.n + " messages", sel: s.hsel === h.i, not: s.hsel !== h.i, pick: S({ hsel: h.i }), resume: () => this.resume(h), fork: () => this.resume(h, true) })), hq: s.hq, onHq: (e) => this.set({ hq: e.target.value }) });
  const n = s.na, N = (o) => S({ na: { ...n, ...o } });
  Object.assign(v, { naText: n.text, onNa: (e) => this.set({ na: { ...n, text: e.target.value } }), naKey: (e) => { if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) this.start(); }, naFolder: FOLDERS[n.folder].join(" · "), naModel: ["Opus", "Sonnet", "Haiku"][n.model], naMode: MODES[n.mode], nFolder: N({ folder: (n.folder + 1) % FOLDERS.length }), nModel: N({ model: (n.model + 1) % 3 }), nMode: N({ mode: (n.mode + 1) % MODES.length }), cNc: on(!n.term), cNt: on(n.term), nChat: N({ term: false }), nTerm: N({ term: true }), start: () => this.start(), newStyle: s.view === "sessions" ? "left:12px;bottom:52px;width:264px" : "left:" + (s.L ? 260 : 24) + "px;top:44px;width:300px", newCls: s.view === "sessions" ? "pop" : "pop nof" });
  // devices
  const dv = s.devs.map((d) => ({ ...d, ["k_" + d.k]: true, c: "cp" + (d.id === s.dsel ? " sel" : ""), go: S({ dsel: d.id }), off: !d.on && !d.un, l2: d.k2 ? this.pcLine(d.id, all, cnt) : d.via + " · " + (d.view ? "View only" : "Everything") }));
  const d = dv.find((x) => x.id === s.dsel) || dv[0], phones = dv.filter((x) => !x.k2), pcs = dv.filter((x) => x.k2 && x.id !== "mac"), mm = Math.floor(s.left / 60), ss = String(s.left % 60).padStart(2, "0");
  Object.assign(v, { dMac: dv.filter((x) => x.id === "mac"), pcs, phones, nPcs: pcs.length, nPhones: phones.length, d, isMac: d.id === "mac", isMini: d.id === "mini", isStudio: d.id === "studio", isPhone: !d.k2, macName: dv[0].name, miniName: (dv.find((x) => x.id === "mini") || {}).name, cEvery: on(!d.view), cView: on(d.view), setEvery: () => this.set({ devs: s.devs.map((x) => (x.id === d.id ? { ...x, view: false } : x)) }), setView: () => this.set({ devs: s.devs.map((x) => (x.id === d.id ? { ...x, view: true } : x)) }), nOpen: pcs.length ? "Opens all " + (pcs.length + 1) + " computers" : "Opens this Mac", masterOf: pcs.length ? "Master of " + pcs.length + (pcs.length === 1 ? " computer" : " computers") : "On its own", isMaster: pcs.length > 0,
    askRemove: S({ pop: "remove" }), askRename: S({ pop: "rename", ren: d.name }), ren: s.ren, onRen: (e) => this.set({ ren: e.target.value }), doRename: () => this.set({ pop: "", devs: s.devs.map((x) => (x.id === d.id ? { ...x, name: s.ren.trim() || x.name } : x)) }), doRemove: () => { this.set({ pop: "", devs: s.devs.filter((x) => x.id !== d.id), dsel: "mac", sess: d.id === "mini" ? s.sess.filter((x) => x.pc !== "Mac mini") : s.sess }); this.toast("Removed " + d.name); }, rmText: d.k2 ? "This Mac and its devices can no longer open it. Sessions there keep running." : "It loses access to all computers and has to be paired again.", left: mm + ":" + ss, apE: on(!s.appr), apV: on(s.appr === 1), setApE: S({ appr: 0 }), setApV: S({ appr: 1 }), apYes: () => this.approve(true), apNo: () => this.approve(false) });
  // place, palette, settings, quit
  Object.assign(v, { nWeb: cnt("ask", all.filter((x) => x.folder === "web-app")), otherFolder: () => { this.set({ pop: "" }); this.toast("Opens its own window. The prototype has only web-app."); } });
  const pq = s.pq.trim().toLowerCase(), M = (t) => t.toLowerCase().includes(pq); this.flat = [];
  const mk = (l) => l.map((x) => { const i = this.flat.length; const r = { ...x, i }; this.flat.push(r); return r; });
  const cmd = [["New agent", "⌘N", () => this.popup("new")], ["New terminal", "⌘T", () => { this.set({ pop: "" }); this.newTerm(); }], ["Open folder", "⌘O", () => this.set({ pop: "place" })], ["Settings", "⌘,", () => this.settings("General")], ["Pair a device", "", () => { this.set({ view: "devices", pop: "" }); setTimeout(() => this.popup("pair"), 0); }], ["Hide or show files", "⌘B", S({ L: !s.L, pop: "", view: "work" })], ["Hide or show terminal", "⌃`", S({ D: !s.D, pop: "", view: "work" })], ["Light or dark theme", "", S({ theme: s.theme === "dark" ? "light" : "dark", pop: "" })]];
  v.pSess = pq ? mk(all.filter((x) => M(x.name)).slice(0, 4).map((x) => ({ ...x, go: x.open }))) : []; v.pFiles = mk(files.filter((p) => M(base(p))).slice(0, pq ? 6 : 4).map((p) => ({ name: base(p), path: par(p), ...icon(p), go: () => this.file(p) }))); v.pCmds = mk(cmd.filter((c) => M(c[0])).slice(0, 6).map((c) => ({ name: c[0], kbd: c[1], hasK: !!c[1], go: c[2] })));
  this.pidx = this.flat.length ? s.pi % this.flat.length : 0; this.flat.forEach((x, i) => { x.c = "pr" + (i === this.pidx ? " on" : ""); x.sc = "ss" + (i === this.pidx ? " sel" : ""); });
  Object.assign(v, { pq: s.pq, onPq: (e) => this.set({ pq: e.target.value, pi: 0 }), hasPs: v.pSess.length > 0, hasPf: v.pFiles.length > 0, hasPc: v.pCmds.length > 0, noPal: !this.flat.length });
  SECTS.forEach((x, i) => { v["x" + i] = s.sect === x ? "" : "display:none"; v["xc" + i] = s.sect === x ? "sc sel" : "sc"; v["xg" + i] = S({ sect: x }); });
  const busy = all.filter((x) => x.st !== "done" && x.pc === "MacBook" && !x.isTerm);
  Object.assign(v, { ask: base(s.ask || ""), dontSave: () => this.closeFile(s.ask, true), saveClose: () => { this.closeFile(s.ask, true); this.toast("Saved " + base(s.ask)); }, dirtyFiles: Object.keys(s.dirty).map((p) => ({ p, ...icon(p) })), quit2: () => { this.set({ dirty: {} }); this.set(busy.length ? { pop: "quit2" } : { pop: "", gone: true }); }, busy, busyText: busy.length + (busy.length === 1 ? " session" : " sessions") + " on this Mac " + (busy.length === 1 ? "is" : "are") + " still working.", bye: S({ pop: "", gone: true }), quit: () => this.quit() });
  return v;
}
}
