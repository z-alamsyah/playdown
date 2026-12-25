// What a chat's row in the session list tells a phone beyond its name and
// status (bridge `sessions`, BRIDGE_PROTOCOL.md): the first request waiting
// for an answer (`pv`), so a phone can show "Allow Bash: pnpm test?" and
// answer it without opening the chat, and the running workflow (`wf`), for
// "phase 3 of 7 · 1h 2m". Small on purpose: the list goes to every phone on
// every change.

import type { Json, PermissionRequest } from "./protocol";
import { toolTitle } from "./tools";
import { phaseView, wfRunning, type WfState } from "./workflow";

const clip = (s: unknown, n: number): string => {
  const t = typeof s === "string" ? s : s == null ? "" : String(s);
  return t.length > n ? `${t.slice(0, n)}…` : t;
};

/** The first waiting request, short: `{ r, n }` plus `v`, `d` and (Bash) `cmd`;
 *  for a question the first one (`q: [{ q, h, m, o: [{ l, d }] }]`); for a
 *  plan `plan: true`. Answer it with `ui_allow` / `ui_deny` and `req: r`. */
export function previewOf(p: PermissionRequest, cwd: string): Json {
  const i: Json = p.input ?? {};
  const out: Json = { r: p.requestId, n: p.toolName };
  if (p.toolName === "AskUserQuestion" && Array.isArray(i.questions)) {
    out.q = i.questions.slice(0, 1).map((q: Json) => ({
      q: clip(q?.question, 300),
      h: clip(q?.header, 40),
      m: !!q?.multiSelect,
      o: (Array.isArray(q?.options) ? q.options : []).slice(0, 8).map((o: Json) => ({ l: clip(o?.label, 120), d: clip(o?.description, 160) })),
    }));
  } else if (p.toolName === "ExitPlanMode") {
    out.plan = true;
  } else {
    const t = toolTitle({ name: p.toolName, input: i }, cwd);
    out.v = t.verb;
    out.d = clip(t.detail, 200);
    if (p.toolName === "Bash") out.cmd = clip(i.command, 300);
  }
  return out;
}

/** The running workflow (the newest, when several run): its name, the current
 *  phase counted from 1 (`cur`, 0 before the first: "phase `cur` of `of`")
 *  and when it started (`t0`, ms; the bridge sends how long it has run, `el`,
 *  instead). */
export function workflowOf(wfs: { wf?: WfState }[]): Json | null {
  for (let n = wfs.length - 1; n >= 0; n--) {
    const wf = wfs[n].wf;
    if (!wf || !wfRunning(wf)) continue;
    const v = phaseView(wf);
    const out: Json = { nm: clip(wf.name || "Workflow", 120), cur: v.current + 1, of: v.phases.length };
    if (wf.startedAt) out.t0 = wf.startedAt;
    return out;
  }
  return null;
}

export interface RowExtras {
  pv: Json | null;
  wf: Json | null;
}

export function rowExtras(pending: PermissionRequest[], wfs: { wf?: WfState }[], cwd: string): RowExtras {
  return { pv: pending.length ? previewOf(pending[0], cwd) : null, wf: workflowOf(wfs) };
}
