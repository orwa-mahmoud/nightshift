import type { AgentsResponse } from "@contracts/agents";
import { AGENT_PATHS } from "@contracts/agents";
import type { ChatHost } from "@contracts/chat";
import { sendJson } from "@shared/api/client";

/** The key goes in this request's body only, straight to the keychain; it never passes through the action catalog. */
export const saveKey = (host: ChatHost, key: string) => sendJson<AgentsResponse>(AGENT_PATHS.key(host), "PUT", { key });

export const removeKey = (host: ChatHost) => sendJson<AgentsResponse>(AGENT_PATHS.key(host), "DELETE");

export const installPlugin = (host: ChatHost) => sendJson<AgentsResponse>(AGENT_PATHS.plugin(host), "POST");
