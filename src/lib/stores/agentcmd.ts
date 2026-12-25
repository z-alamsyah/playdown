// Is a terminal running the agent? A terminal started with the agent command
// (Settings ▸ agent command, `claude` by default, also `claude --resume <id>`)
// is marked `agent: true` in the bridge's session list, so a phone can show it
// with the agent's icon instead of a plain shell's.

/** The program a command line starts: its first word, without a folder. */
const program = (cmd: string): string => (cmd.trim().split(/\s+/)[0] ?? "").replace(/^.*\//, "");

export function isAgentCommand(cmd: string | undefined, agentCommand: string | undefined): boolean {
  if (!cmd?.trim()) return false;
  const p = program(cmd);
  return p === program(agentCommand?.trim() || "claude") || p === "claude";
}
