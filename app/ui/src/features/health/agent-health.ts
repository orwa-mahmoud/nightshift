import type { AgentConnection, AgentInfo } from "@contracts/agents";
import { HOOK_STATES } from "@contracts/agents";
import { AGENT_STANDINGS, agentOn, connectionStanding, standingOf } from "@shared/agents/use-agents";

/** What can stand between an agent and a shift: its sign-in, Nightshift in it, or Nightshift's hooks. */
export type AgentProblem = "signedOut" | "plugin" | "hooks";

/** How an agent stands for work, or the account of it that is named. */
export const standingOn = (agent: AgentInfo, account?: AgentConnection) => (account === undefined ? standingOf(agent) : connectionStanding(agent, account));

/** What stands between an installed agent, or an account of it, and a shift, the first to put right first. */
export const agentProblems = (agent: AgentInfo, account?: AgentConnection): readonly AgentProblem[] => {
  const { plugin } = agentOn(agent, account);
  return [
    ...(standingOn(agent, account) === AGENT_STANDINGS.signedOut ? (["signedOut"] as const) : []),
    ...(plugin.installed && plugin.compatible ? [] : (["plugin"] as const)),
    ...(plugin.installed && plugin.hooks !== HOOK_STATES.on ? (["hooks"] as const) : []),
  ];
};
