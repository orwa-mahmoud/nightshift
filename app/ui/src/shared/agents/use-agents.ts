import type { AgentInfo, AgentsOverview } from "@contracts/agents";
import { AGENT_PATHS } from "@contracts/agents";
import type { ChatHost } from "@contracts/chat";
import { QUERY_KEYS } from "@core/constants";
import { type UseQueryResult, useQueries, useQuery } from "@tanstack/react-query";
import { getJson } from "../api/client";

/** One agent and its own request: pending until that agent's CLI answers, failed on its own. */
export interface AgentEntry {
  readonly host: ChatHost;
  readonly query: UseQueryResult<AgentInfo>;
}

export const useAgentsOverview = () => useQuery({ queryKey: QUERY_KEYS.agents, queryFn: () => getJson<AgentsOverview>(AGENT_PATHS.agents) });

/** Every agent, each read on its own, so a slow CLI holds back only its own row. */
export const useAgents = () => {
  const overview = useAgentsOverview();
  const hosts = overview.data?.hosts ?? [];
  const queries = useQueries({
    queries: hosts.map((host) => ({ queryKey: QUERY_KEYS.agent(host), queryFn: () => getJson<AgentInfo>(AGENT_PATHS.agent(host)) })),
  });
  // useQueries answers one query per host, in the hosts' order.
  const entries: AgentEntry[] = hosts.flatMap((host, index) => {
    const query = queries[index];
    return query === undefined ? [] : [{ host, query }];
  });
  /** The agents that have answered so far. */
  const agents = entries.flatMap((entry) => (entry.query.data === undefined ? [] : [entry.query.data]));
  return { overview, entries, agents };
};

/** Every agent and model a person can pick, as `host` or `host · model`, for the model pickers. */
export const useModelChoices = (): { value: string; label: string }[] =>
  useAgents()
    .agents.filter((agent) => agent.installed)
    .flatMap((agent) => [
      { value: agent.host, label: agent.host },
      ...agent.models.map((model) => ({ value: `${agent.host} model ${model}`, label: `${agent.host} · ${model}` })),
    ]);
