import type { AgentConnection, AgentInfo, AgentModel, AgentPlugin, AgentsOverview } from "@contracts/agents";

/** A model as an agent lists it, with nothing said about it. */
export const modelOf = (id: string, overrides: Partial<AgentModel> = {}): AgentModel => ({
  id,
  fullName: null,
  alias: null,
  label: null,
  contextWindow: null,
  carriedEffort: null,
  capabilities: [],
  efforts: [],
  default: false,
  origin: "discovered",
  ...overrides,
});

/** A connection by its id: the agent's sign-in, its API key, or one of the person's own. */
export const connectionOf = (id: string, overrides: Partial<AgentConnection> = {}): AgentConnection => ({
  id,
  kind: id === "sign-in" || id === "api-key" ? id : "custom",
  provider: null,
  label: null,
  keyVariable: null,
  hasKey: null,
  environment: {},
  models: [],
  origin: "discovered",
  entry: id === "api-key" && overrides.hasKey !== true ? "absent" : "added",
  lastTry: null,
  account: null,
  ...overrides,
});

/** A whole, current Nightshift copy in an agent. */
export const pluginOf = (overrides: Partial<AgentPlugin> = {}): AgentPlugin => ({
  state: "installed",
  installed: true,
  version: "0.53.0",
  compatible: true,
  installable: true,
  root: "/plugins/nightshift",
  detail: null,
  verify: null,
  hooks: "on",
  hooksHint: null,
  ...overrides,
});

/** An installed, signed-in agent that offers everything; `models` are those of its sign-in connection. */
export const agentOf = (host: string, models: readonly string[] = [], overrides: Partial<AgentInfo> = {}): AgentInfo => ({
  host,
  title: host,
  cli: host,
  path: `/usr/local/bin/${host}`,
  installed: true,
  version: "1.0.0",
  signedIn: "yes",
  signedInUntil: null,
  listsModels: true,
  connection: "subscription",
  defaultConnection: "sign-in",
  connections: [connectionOf("sign-in", { models: models.map((id) => modelOf(id)) }), connectionOf("api-key", { keyVariable: "AGENT_API_KEY", hasKey: false })],
  models,
  capabilities: { chat: true, shift: true, schedule: true, signInProbe: true, apiKey: true, pluginInstall: true, chatEffort: "native", shiftEffort: "native", chatCompact: false, toolSelection: false, accounts: false },
  plugin: pluginOf(),
  triable: true,
  lastTry: null,
  takesApiKey: true,
  signInCommand: `${host} login`,
  signingIn: { startable: true, state: "idle", said: null },
  guideUrl: `https://example.test/${host}`,
  ...overrides,
});

/** The agents' overview with a usable runtime; each agent is named by its host unless `titles` says otherwise. */
export const overviewOf = (hosts: readonly string[], overrides: Partial<AgentsOverview> = {}): AgentsOverview => ({
  hosts,
  titles: Object.fromEntries(hosts.map((host) => [host, host])),
  labels: {},
  remembered: {},
  keychainAvailable: true,
  runtime: { state: "usable", source: "environment", root: "/plugins/nightshift", version: "0.53.0", detail: null },
  scheduleDefault: null,
  configProblem: null,
  ...overrides,
});
