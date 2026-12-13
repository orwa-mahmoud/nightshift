import type { AgentConnection, AgentInfo, AgentModel, AgentsOverview } from "@contracts/agents";
import { AGENT_PATHS, seatText } from "@contracts/agents";
import { QUERY_KEYS } from "@core/constants";
import { type UseQueryResult, useQueries, useQuery } from "@tanstack/react-query";
import { getJson } from "../api/client";

/** One agent and its own request: pending until that agent's CLI answers, failed on its own. */
export interface AgentEntry {
  readonly host: string;
  readonly query: UseQueryResult<AgentInfo>;
}

export const useAgentsOverview = () => useQuery({ queryKey: QUERY_KEYS.agents, queryFn: () => getJson<AgentsOverview>(AGENT_PATHS.agents) });

/** An agent's name as a person reads it, known before the agent's own CLI answers; its id until then. */
export const useAgentTitle = (): ((host: string) => string) => {
  const overview = useAgentsOverview();
  return (host) => overview.data?.titles[host] ?? host;
};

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

/** A model as a picker names it: the person's alias for it, else its id. */
export const modelLabel = (model: AgentModel): string => model.alias ?? model.id;

/** A connection as a picker names it: the person's label for it, else its id. */
export const connectionLabel = (connection: AgentConnection): string => connection.label ?? connection.id;

/** The connection of an agent a launch that names none runs on. */
export const defaultConnectionOf = (agent: AgentInfo): AgentConnection | undefined => agent.connections.find((connection) => connection.id === agent.defaultConnection);

export interface ModelChoice {
  readonly value: string;
  readonly label: string;
}

/** What a model picker offers of one agent. */
export interface ChoiceOptions {
  /** Also the agent's other connections, each with its own models; without it, the default connection only. */
  readonly connections?: boolean;
  /** Only agents that offer this. */
  readonly needs?: "chat" | "worker";
}

/**
 * Every agent, connection and model a person can pick, as a seat's text: `host`, `host model <id>`,
 * and for another connection than the agent's default `host/connection` before it. A model a person
 * added by hand is listed beside the ones the agent reported.
 */
export const useModelChoices = (options: ChoiceOptions = {}): ModelChoice[] => {
  const { agents } = useAgents();
  return agents
    .filter((agent) => agent.installed && (options.needs === undefined || agent.capabilities[options.needs]))
    .flatMap((agent) => {
      const connections = agent.connections.filter((connection) => connection.id === agent.defaultConnection || options.connections === true);
      return connections.flatMap((connection) => {
        const isDefault = connection.id === agent.defaultConnection;
        const seat = isDefault ? { host: agent.host } : { host: agent.host, connection: connection.id };
        const name = isDefault ? agent.title : `${agent.title} · ${connectionLabel(connection)}`;
        return [{ value: seatText(seat), label: name }, ...connection.models.map((model) => ({ value: seatText({ ...seat, model: model.id }), label: `${name} · ${modelLabel(model)}` }))];
      });
    });
};
