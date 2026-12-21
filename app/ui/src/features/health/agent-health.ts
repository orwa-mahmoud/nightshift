import type { AgentInfo } from "@contracts/agents";
import { HOOK_STATES } from "@contracts/agents";
import { AGENT_STANDINGS, standingOf } from "@shared/agents/use-agents";

/** What can stand between an agent and a shift: its sign-in, Nightshift in it, or Nightshift's hooks. */
export type AgentProblem = "signedOut" | "plugin" | "hooks";

/** What stands between an installed agent and a shift, the first to put right first. */
export const agentProblems = (agent: AgentInfo): readonly AgentProblem[] => [
  ...(standingOf(agent) === AGENT_STANDINGS.signedOut ? (["signedOut"] as const) : []),
  ...(agent.plugin.installed && agent.plugin.compatible ? [] : (["plugin"] as const)),
  ...(agent.plugin.installed && agent.plugin.hooks !== HOOK_STATES.on ? (["hooks"] as const) : []),
];
