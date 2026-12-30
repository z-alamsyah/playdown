const MODELS = ["Opus 5.5 · High", "Sonnet 5.5 · High", "Haiku 5.5"], MODES = ["Ask first", "Accept edits", "Plan"], FOLDERS = [["web-app", "MacBook"], ["api", "MacBook"], ["docs-site", "MacBook"], ["api", "Mac mini"]];
const SESS = [
  { id: "wave", name: "Wave 2 build", st: "ask", tm: "2 m", folder: "web-app", pc: "MacBook", now: "" },
  { id: "intro", name: "Rewrite intro", st: "ask", tm: "6 m", folder: "docs-site", pc: "MacBook", now: "" },
  { id: "fix", name: "Fix paging", st: "work", tm: "8 m", folder: "web-app", pc: "MacBook", now: "Editing orders.tsx" },
  { id: "dev", name: "pnpm dev", st: "work", tm: "2 h", folder: "web-app", pc: "MacBook", now: "Terminal, port 5173", kind: "term" },
  { id: "rate", name: "Rate-limit tests", st: "work", tm: "12 m", folder: "api", pc: "MacBook", now: "Writing the burst case" },
  { id: "mig", name: "Migrate users", st: "work", tm: "31 m", folder: "api", pc: "Mac mini", now: "Migration step 3 of 7", win: "Window 2" },
  { id: "seed", name: "Seed data", st: "done", tm: "4 m", folder: "api", pc: "MacBook", now: "240 orders seeded" },
  { id: "evals", name: "Nightly evals", st: "done", tm: "1 h", folder: "api", pc: "Mac mini", now: "212 of 214 passed", win: "Window 2" },
];
const GEN = {
  intro: [{ me: "Rewrite the intro of the docs site. Keep it short." }, { md: "I have a shorter intro ready and want to write it to the file." }],
  rate: [{ me: "Add tests for the rate limiter." }, { tool: "Read", d: "internal/limit/bucket.go", t: "84 lines" }, { md: "Writing the burst and refill cases." }],
  mig: [{ me: "Run the users migration, one step at a time." }, { tool: "Bash", d: "make migrate-step", t: "2 m 10 s" }, { md: "Step 3 of 7 is running." }],
  seed: [{ me: "Seed 240 orders for the paging demo." }, { tool: "Bash", d: "go run ./cmd/seed -n 240", t: "3.8s" }, { md: "240 orders are in the database." }],
  evals: [{ me: "Run the nightly evals." }, { md: "212 of 214 passed. Two cases time out." }],
};
const DIRS = [".claude", "docs", "public", "src", "src/api", "src/components", "src/hooks", "src/routes", "src/styles", "tests"];
const DEVS = [
  { id: "mac", k: "laptop", k2: true, name: "MacBook", stt: "On", on: true, m: true, cpu: 34, ram: 70 },
  { id: "mini", k: "desktop", k2: true, name: "Mac mini", stt: "Connected", on: true, m: true, cpu: 62, ram: 48 },
  { id: "studio", k: "desktop", k2: true, name: "Studio", stt: "Not reachable", un: true },
  { id: "iphone", k: "phone", name: "Dina’s iPhone", stt: "Connected", on: true, via: "iOS app", kind: "iPhone · Playdown app", when: "12 Nov 2026", seen: "Now" },
  { id: "tablet", k: "tablet", name: "Work tablet", stt: "2 h ago", via: "iPad, in a browser", view: true, kind: "iPad · Browser", when: "20 Nov 2026", seen: "2 hours ago" },
  { id: "office", k: "globe", name: "Office PC", stt: "Yesterday", via: "Chrome on Windows", view: true, kind: "Windows · Chrome", when: "2 Dec 2026", seen: "Yesterday" },
];
function iconOf(n) { n = n.slice(n.lastIndexOf("/") + 1); if (n.startsWith(".env")) return "env"; if (n.startsWith(".git")) return "git"; const e = n.slice(n.lastIndexOf(".") + 1); return { ts: "ts", tsx: "ts", md: "md", html: "html", json: "json", yaml: "yaml" }[e] || "env"; }
function dirIcon(n) { return { ["d_" + ({ docs: "blue", public: "yellow", src: "green", components: "purple", tests: "red" }[n] || "grey")]: true }; }
function paint(l, f, seg, colour) {
  if (!colour) return seg(l);
  if (!/\.tsx?$/.test(f)) return [{ t: l || " " }];
  const r = [], re = /(\/\/.*$)|("[^"]*")|\b(import|export|from|type|const|let|async|function|await|return|yield|do|while|if|expect|test)\b|\b(\d+|null|string|number)\b|\b(\w+)(?=\()/g; let i = 0, m;
  while ((m = re.exec(l))) { if (m.index > i) r.push({ t: l.slice(i, m.index) }); r.push({ t: m[0], c: m[1] ? "cm" : m[2] ? "cs" : m[3] ? "ck" : m[4] ? "cn" : "cf" }); i = m.index + m[0].length; }
  r.push({ t: l.slice(i) || (r.length ? "" : " ") }); return r;
}
