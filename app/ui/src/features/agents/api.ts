import type { AgentInfo, ConnectionSettings, ModelSettings } from "@contracts/agents";
import { AGENT_PATHS, CONNECTION_IDS } from "@contracts/agents";
import { sendJson } from "@shared/api/client";

/** Install the plugin into the agent, or into the account `connection` names. */
export const installPlugin = (host: string, connection?: string) => sendJson<AgentInfo>(AGENT_PATHS.plugin(host), "POST", connection === undefined ? {} : { connection });

/** Write a connection: its name, its key and its settings. A key goes in this request's body only, straight to the keychain; it never passes through the action catalog. */
export const saveConnection = (host: string, connection: string, settings: ConnectionSettings) => sendJson<AgentInfo>(AGENT_PATHS.connection(host, connection), "PUT", settings);

/** Add an agent's own sign-in to the person's connections, signed in or not. */
export const addSubscription = (host: string) => sendJson<AgentInfo>(AGENT_PATHS.connection(host, CONNECTION_IDS.signIn), "POST");

/** Take a connection off, with its key; an agent's own sign-in stays signed in on the computer. */
export const removeConnection = (host: string, connection: string) => sendJson<AgentInfo>(AGENT_PATHS.connection(host, connection), "DELETE");

/** Write a model added by hand, or the person's alias, window, capabilities and effort levels for one the agent lists. */
export const saveModel = (host: string, connection: string, model: string, settings: ModelSettings) => sendJson<AgentInfo>(AGENT_PATHS.model(host, connection, model), "PUT", settings);

export const removeModel = (host: string, connection: string, model: string) => sendJson<AgentInfo>(AGENT_PATHS.model(host, connection, model), "DELETE");

/** The connection a launch that names none runs on; null goes back to the agent's own choice. */
export const setDefaultConnection = (host: string, connection: string | null) => sendJson<AgentInfo>(AGENT_PATHS.defaultConnection(host), "PUT", { connection });

/** Name the program that is an agent's CLI by its full path; null has it looked for again. */
export const setProgram = (host: string, path: string | null) => sendJson<AgentInfo>(AGENT_PATHS.program(host), "PUT", { path });
