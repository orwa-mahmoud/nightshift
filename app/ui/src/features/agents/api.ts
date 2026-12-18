import type { AgentInfo, AgentsOverview, ConnectionSettings, ModelSettings } from "@contracts/agents";
import { AGENT_PATHS, CONNECTION_IDS } from "@contracts/agents";
import { sendJson } from "@shared/api/client";

/** The key goes in this request's body only, straight to the keychain; it never passes through the action catalog. */
export const saveKey = (host: string, connection: string, key: string) =>
  sendJson<AgentInfo>(connection === CONNECTION_IDS.apiKey ? AGENT_PATHS.key(host) : AGENT_PATHS.connectionKey(host, connection), "PUT", { key });

export const removeKey = (host: string, connection: string) =>
  sendJson<AgentInfo>(connection === CONNECTION_IDS.apiKey ? AGENT_PATHS.key(host) : AGENT_PATHS.connectionKey(host, connection), "DELETE");

export const installPlugin = (host: string) => sendJson<AgentInfo>(AGENT_PATHS.plugin(host), "POST");

/** Write a connection of the person's own, or their label, provider and settings on one the agent has. */
export const saveConnection = (host: string, connection: string, settings: ConnectionSettings) => sendJson<AgentInfo>(AGENT_PATHS.connection(host, connection), "PUT", settings);

export const removeConnection = (host: string, connection: string) => sendJson<AgentInfo>(AGENT_PATHS.connection(host, connection), "DELETE");

/** Write a model added by hand, or the person's alias, window, capabilities and effort levels for one the agent lists. */
export const saveModel = (host: string, connection: string, model: string, settings: ModelSettings) => sendJson<AgentInfo>(AGENT_PATHS.model(host, connection, model), "PUT", settings);

export const removeModel = (host: string, connection: string, model: string) => sendJson<AgentInfo>(AGENT_PATHS.model(host, connection, model), "DELETE");

/** The connection a launch that names none runs on; null goes back to the agent's own choice. */
export const setDefaultConnection = (host: string, connection: string | null) => sendJson<AgentInfo>(AGENT_PATHS.defaultConnection(host), "PUT", { connection });

/** What a schedule that names no agent runs on; null leaves it to the agents installed. */
export const setScheduleDefault = (seat: string | null) => sendJson<AgentsOverview>(AGENT_PATHS.scheduleDefault, "PUT", { seat });
