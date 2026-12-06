import type { AgentsResponse } from "@contracts/agents";
import { AGENT_PATHS } from "@contracts/agents";
import { QUERY_KEYS } from "@core/constants";
import { useQuery } from "@tanstack/react-query";
import { getJson } from "../api/client";

export const useAgents = () => useQuery({ queryKey: QUERY_KEYS.agents, queryFn: () => getJson<AgentsResponse>(AGENT_PATHS.agents) });

/** Every agent and model a person can pick, as `host` or `host · model`, for the model pickers. */
export const useModelChoices = (): { value: string; label: string }[] => {
  const agents = useAgents();
  return (agents.data?.agents ?? [])
    .filter((agent) => agent.installed)
    .flatMap((agent) => [
      { value: agent.host, label: agent.host },
      ...agent.models.map((model) => ({ value: `${agent.host} model ${model}`, label: `${agent.host} · ${model}` })),
    ]);
};
