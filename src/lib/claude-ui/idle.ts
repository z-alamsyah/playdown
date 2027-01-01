// When an unused chat may give its `claude` process back (70 to 270 MB each).
// The next message starts it again with --resume, so only a chat that loses
// nothing by it qualifies.

/** Unused for this long. */
export const IDLE_MS = 30 * 60_000;

/** Tools that leave something in the process which its transcript does not bring back:
 *  a wake-up or schedule, a watch, another folder. */
const TIES = new Set(["ScheduleWakeup", "CronCreate", "Monitor", "EnterWorktree"]);
/** An MCP server ends with the process, and a browser it drives closes with it
 *  (Playwright, Chrome DevTools): the page and its sign-in would be gone. */
const DRIVES_A_BROWSER = /^mcp__.*(browser|chrome|playwright|puppeteer)/i;

/** Does this line from Claude tie the chat to its process? */
export function ties(line: { type?: string; message?: { content?: unknown } }): boolean {
  const c = line.type === "assistant" ? line.message?.content : null;
  return Array.isArray(c) && c.some((b) => b?.type === "tool_use" && (TIES.has(b.name) || DRIVES_A_BROWSER.test(b.name)));
}

export interface Rest {
  /** ms since the last line, message or setting. */
  unused: number;
  running: boolean;
  /** No turn, no waiting request, no agent, nothing being taken up. */
  idle: boolean;
  /** Background work of any kind, a dev server included. */
  background: number;
  queued: boolean;
  /** There is a conversation to resume. */
  resumable: boolean;
  /** `ties`, or a rule allowed for this session only. */
  tied: boolean;
  /** Ultracode has no command line flag to start with again. */
  ultracode: boolean;
}

export function mayRest(r: Rest): boolean {
  return r.running && r.idle && !r.background && !r.queued && r.resumable && !r.tied && !r.ultracode && r.unused >= IDLE_MS;
}
