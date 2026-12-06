import type { ChatHost } from "./chat.js";

export const SIGN_IN_STATES = { yes: "yes", no: "no", unknown: "unknown" } as const;
export type SignInState = (typeof SIGN_IN_STATES)[keyof typeof SIGN_IN_STATES];

export const CONNECTIONS = { subscription: "subscription", apiKey: "api-key", none: "none" } as const;
export type Connection = (typeof CONNECTIONS)[keyof typeof CONNECTIONS];

/** The plugin version this app is built against; an older plugin is offered an update. */
export const PLUGIN_COMPATIBLE_FROM = "0.53.0";

export interface AgentPlugin {
  readonly installed: boolean;
  readonly version: string | null;
  readonly compatible: boolean;
  /** True when the app can install or update it through the agent's own command. */
  readonly installable: boolean;
}

export interface AgentInfo {
  readonly host: ChatHost;
  readonly cli: string;
  readonly installed: boolean;
  readonly version: string | null;
  readonly signedIn: SignInState;
  readonly connection: Connection;
  readonly models: readonly string[];
  readonly plugin: AgentPlugin;
  /** True when the app can hand this agent an API key. */
  readonly takesApiKey: boolean;
  /** The agent's own install and sign-in steps, for a person to follow. */
  readonly guideUrl: string;
}

/** Which agents there are, answered at once; each agent's own facts come from its own request. */
export interface AgentsOverview {
  readonly hosts: readonly ChatHost[];
  /** False when the operating system has no keychain the app can use; keys are then refused. */
  readonly keychainAvailable: boolean;
}

export const AGENT_PATHS = {
  agents: "/api/agents",
  agent: (host: string) => `/api/agents/${encodeURIComponent(host)}`,
  key: (host: string) => `/api/agents/${encodeURIComponent(host)}/key`,
  plugin: (host: string) => `/api/agents/${encodeURIComponent(host)}/plugin`,
} as const;

/** How each agent takes an API key, as its own documentation says, and where its steps live. */
export const AGENT_GUIDES: Readonly<Record<ChatHost, { readonly keyVariable: string | null; readonly guideUrl: string }>> = {
  claude: { keyVariable: "ANTHROPIC_API_KEY", guideUrl: "https://code.claude.com/docs/en/setup" },
  codex: { keyVariable: "CODEX_API_KEY", guideUrl: "https://developers.openai.com/codex/auth" },
  cursor: { keyVariable: "CURSOR_API_KEY", guideUrl: "https://cursor.com/docs/cli/installation" },
  antigravity: { keyVariable: "GEMINI_API_KEY", guideUrl: "https://antigravity.google/docs/cli/install" },
};
