import type { AgentConnection, AgentInfo } from "@contracts/agents";
import { CONNECTION_ENTRIES } from "@contracts/agents";
import { modelConnectionKey } from "@contracts/settings";
import { noneNamed, titled } from "../catalog/arguments";
import { nearestTo } from "./offered-models";
import { connectionOf, isOffered } from "./use-agents";

/** The agent an action's `host` names; `agents` holds those that have answered so far. */
export const agentNamed = (agents: readonly AgentInfo[], host: string): AgentInfo => {
  const agent = agents.find((each) => each.host === host);
  if (agent === undefined) throw new Error(`${host} has not said yet what it has; try again in a moment`);
  return agent;
};

/** Connections as a refusal lists them: each by its id, with the name the person gave it. */
export const connectionsSaid = (connections: readonly AgentConnection[]): string[] => connections.map(({ id, label }) => titled(id, label ?? id));

/** The connection of `agent` an action names, or the agent's default one when it names none; one it does not have is refused with those it has. */
export const connectionNamed = (agent: AgentInfo, named: string | undefined): AgentConnection => {
  const id = named ?? agent.defaultConnection;
  const connection = connectionOf(agent, id);
  if (connection === undefined) throw noneNamed(`connection of ${agent.host}`, id, connectionsSaid(agent.connections));
  return connection;
};

/** Refuses a connection nothing can run on yet or that the person took off, with those of its agent that something can. */
export const checkSetUp = (agent: AgentInfo, connection: AgentConnection): void => {
  if (isOffered(connection)) return;
  const why = connection.entry === CONNECTION_ENTRIES.removed ? "was taken off by the person" : "has no key saved, so nothing can run on it";
  throw new Error(`the connection ${connection.id} of ${agent.host} ${why}; those that are ready are ${connectionsSaid(agent.connections.filter(isOffered)).join(", ")}`);
};

/** Refuses a model the connection does not list, with those listed nearest to it. */
export const checkListed = (agent: AgentInfo, { id, models }: AgentConnection, named: readonly string[]): void => {
  const unlisted = named.find((each) => !models.some((model) => model.id === each));
  if (unlisted === undefined) return;
  const key = modelConnectionKey(agent.host, id);
  if (models.length === 0) throw new Error(`${key} lists no models`);
  throw new Error(`${key} does not list the model ${unlisted}; those listed nearest to it: ${nearestTo(models, unlisted, (model) => model.id).map((model) => model.id).join(", ")}`);
};
