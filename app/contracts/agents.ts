import type { HealthWords } from "./health.js";

export const SIGN_IN_STATES = { yes: "yes", no: "no", unknown: "unknown" } as const;
export type SignInState = (typeof SIGN_IN_STATES)[keyof typeof SIGN_IN_STATES];

/** How an agent's default connection reaches its provider, in one word for a badge. */
export const CONNECTIONS = { subscription: "subscription", apiKey: "api-key", custom: "custom", none: "none" } as const;
export type Connection = (typeof CONNECTIONS)[keyof typeof CONNECTIONS];

/** The connection every agent has, and the one of an agent that takes an API key. */
export const CONNECTION_IDS = { signIn: "sign-in", apiKey: "api-key" } as const;

export const CONNECTION_KINDS = { signIn: "sign-in", apiKey: "api-key", custom: "custom" } as const;
export type ConnectionKind = (typeof CONNECTION_KINDS)[keyof typeof CONNECTION_KINDS];

/**
 * Where a connection stands among the person's: one of them, whether it works now or not; one the
 * agent could have; or a sign-in they took off, which only they add again.
 */
export const CONNECTION_ENTRIES = { added: "added", absent: "absent", removed: "removed" } as const;
export type ConnectionEntry = (typeof CONNECTION_ENTRIES)[keyof typeof CONNECTION_ENTRIES];

/** Where a fact came from: the agent's own report, or what the person wrote. */
export const ORIGINS = { discovered: "discovered", configured: "configured" } as const;
export type Origin = (typeof ORIGINS)[keyof typeof ORIGINS];

/** The plugin version this app is built against; an older plugin is offered an update. */
export const PLUGIN_COMPATIBLE_FROM = "0.53.0";

/** What an agent has of Nightshift. */
export const PLUGIN_STATES = { installed: "installed", skillsOnly: "skills-only", unusable: "unusable", absent: "absent", unknown: "unknown" } as const;
export type PluginState = (typeof PLUGIN_STATES)[keyof typeof PLUGIN_STATES];

/** Whether an agent runs the hooks of its Nightshift copy, as the agent's own record says. */
export const HOOK_STATES = { on: "on", off: "off", unknown: "unknown" } as const;
export type HookState = (typeof HOOK_STATES)[keyof typeof HOOK_STATES];

/** How a launch takes an effort: on its own, as part of the model id, or not at all. */
export const EFFORT_SUPPORT = { native: "native", model: "model", none: "none" } as const;
export type EffortSupport = (typeof EFFORT_SUPPORT)[keyof typeof EFFORT_SUPPORT];

/** The app's own runtime, found whatever each agent has installed. */
export const RUNTIME_STATES = { usable: "usable", incompatible: "incompatible", unusable: "unusable", missing: "missing" } as const;
export type RuntimeState = (typeof RUNTIME_STATES)[keyof typeof RUNTIME_STATES];

export interface AgentPlugin {
  readonly state: PluginState;
  /** True when the copy has its launcher and its core, so hooks and the runtime can run. */
  readonly installed: boolean;
  readonly version: string | null;
  readonly compatible: boolean;
  /** True when the app can install or update it through the agent's own command. */
  readonly installable: boolean;
  readonly root: string | null;
  /** Why a copy that is there cannot run, and what to run. */
  readonly detail: string | null;
  /** How a person checks for themselves when the agent's record cannot be read. */
  readonly verify: string | null;
  readonly hooks: HookState;
  /** What a person does in the agent so its hooks run. */
  readonly hooksHint: string | null;
}

export interface AgentModel {
  readonly id: string;
  /** The full name the agent gave for a short id, such as the versioned model behind `opus`; null when the id is all it said. */
  readonly fullName: string | null;
  /** The name the person gave it. */
  readonly alias: string | null;
  /** What the agent calls it. */
  readonly label: string | null;
  /** Tokens the model's window holds; null when nobody said. */
  readonly contextWindow: number | null;
  readonly capabilities: readonly string[];
  /** The effort levels it takes; empty when unknown. */
  readonly efforts: readonly string[];
  readonly default: boolean;
  readonly origin: Origin;
  /** The effort its id already names, such as `high` in `gpt-5.3-codex-high`, for an agent whose ids carry it; null otherwise. */
  readonly carriedEffort: string | null;
}

/** A second sign-in of one agent, with the agent's settings and its Nightshift copy in a folder of its own. */
export interface AgentAccount {
  readonly signedIn: SignInState;
  /** When the sign-in ends, as the CLI gives it; null when it names no date. */
  readonly signedInUntil: string | null;
  readonly signingIn: AgentSignIn;
  /** What a person runs in a terminal to sign this account in; null when the agent has no such command. */
  readonly signInCommand: string | null;
  /** What stands before a command of the agent in a terminal for it to run as this account. */
  readonly terminalPrefix: string;
  readonly plugin: AgentPlugin;
}

/** One way an agent reaches a provider. */
export interface AgentConnection {
  readonly id: string;
  readonly kind: ConnectionKind;
  /** Who answers; null when nothing says. */
  readonly provider: string | null;
  readonly label: string | null;
  /** The variable the agent reads this connection's key from; null when it takes none. */
  readonly keyVariable: string | null;
  /** True when a key is saved in the keychain; null when the connection takes none or no keychain answers. */
  readonly hasKey: boolean | null;
  /** Settings that are not credentials, by variable name. */
  readonly environment: Readonly<Record<string, string>>;
  readonly models: readonly AgentModel[];
  readonly origin: Origin;
  readonly entry: ConnectionEntry;
  /** How it stands when it is an account of its own beside the agent's sign-in; null for every other connection. */
  readonly account: AgentAccount | null;
  /** What came back when this connection was last tried; null when it was not. */
  readonly lastTry: AgentTry | null;
}

/** What an agent offers, each capability on its own. */
export interface AgentCapabilities {
  /** A conversation with the app. */
  readonly chat: boolean;
  /** An unattended shift a watchman supervises and revives. */
  readonly shift: boolean;
  /** A scheduled entry the plugin registers with the operating system. */
  readonly schedule: boolean;
  /** More than one sign-in, each an account with a name; false for an agent that keeps one sign-in for the whole computer. */
  readonly accounts: boolean;
  readonly signInProbe: boolean;
  readonly apiKey: boolean;
  readonly pluginInstall: boolean;
  readonly chatEffort: EffortSupport;
  readonly shiftEffort: EffortSupport;
  /** Whether a conversation with the app can be compacted on request. */
  readonly chatCompact: boolean;
  /** Whether the rules can choose which of its host's own tools a worker starts with. Tools from the owner's MCP servers stay, and so does any tool its host never switches off. */
  readonly toolSelection: boolean;
}

export interface AgentInfo {
  readonly host: string;
  /** The agent's name as a person reads it. */
  readonly title: string;
  readonly cli: string;
  /** The CLI's entry point on this computer; null when it is not installed. */
  readonly path: string | null;
  /** A program of the expected name that is not this agent's CLI; null when none was found. */
  readonly instead?: string | null;
  /** Why the program used is not the expected one, or why none is this agent's; null when there is nothing to say. */
  readonly warning?: string | null;
  /** The full path the person gave for its CLI; null while it is looked up on PATH. */
  readonly program?: string | null;
  readonly installed: boolean;
  readonly version: string | null;
  readonly signedIn: SignInState;
  /** When the sign-in ends, as the CLI gives it; null when it names no date. Using the agent does not move it. */
  readonly signedInUntil: string | null;
  /** False when the agent has no way to list its models. */
  readonly listsModels: boolean;
  readonly connection: Connection;
  /** The connection a launch that names none runs on. */
  readonly defaultConnection: string;
  readonly connections: readonly AgentConnection[];
  /** The model ids of the default connection. */
  readonly models: readonly string[];
  readonly capabilities: AgentCapabilities;
  readonly plugin: AgentPlugin;
  /** True when the agent can be tried with one tiny request. */
  readonly triable: boolean;
  /** What came back when the person last had it tried, since the app opened; null before that. */
  readonly lastTry: AgentTry | null;
  /** True when the app can hand this agent an API key. */
  readonly takesApiKey: boolean;
  /** What a person runs in a terminal to sign the agent in; null when it has no such command. */
  readonly signInCommand: string | null;
  readonly signingIn: AgentSignIn;
  /** The agent's own install and sign-in steps, for a person to follow. */
  readonly guideUrl: string;
}

/** How a sign-in the person started from the app stands; `idle` when none was started, or it ended well. */
export const SIGN_IN_RUNS = { idle: "idle", running: "running", failed: "failed" } as const;
export type SignInRun = (typeof SIGN_IN_RUNS)[keyof typeof SIGN_IN_RUNS];
export interface AgentSignIn {
  /** Whether the app can start the agent's own sign-in; otherwise the person runs `signInCommand` in a terminal. */
  readonly startable: boolean;
  readonly state: SignInRun;
  /** What the sign-in said when it did not finish; null when it said nothing. */
  readonly said: string | null;
}

/** What one tiny request to an agent came back with. */
export const TRY_ANSWERS = { ready: "ready", signedOut: "signed-out", outOfUsage: "out-of-usage", silent: "silent", failed: "failed" } as const;
export type TryAnswer = (typeof TRY_ANSWERS)[keyof typeof TRY_ANSWERS];
export interface AgentTry {
  readonly answer: TryAnswer;
  /** The agent's own line about why not; null when it is ready. */
  readonly said: string | null;
  /** The model it was tried on; null for the agent's default. */
  readonly model: string | null;
  readonly at: string;
}

export interface AppRuntime {
  readonly state: RuntimeState;
  /** `environment`, `packaged`, or the agent whose copy it is. */
  readonly source: string | null;
  readonly root: string | null;
  readonly version: string | null;
  /** Why the runtime cannot be used, and what to do. */
  readonly detail: string | null;
  /** What a page words `detail` from, when the core sends it. */
  readonly words?: HealthWords | null;
}

/** Which agents there are, answered at once; each agent's own facts come from its own request. */
export interface AgentsOverview {
  readonly hosts: readonly string[];
  /** Each agent's name as a person reads it, by host. */
  readonly titles: Readonly<Record<string, string>>;
  /** What the person calls each connection they named, by its text, `host/connection`. */
  readonly labels: Readonly<Record<string, string>>;
  /** The ids of each agent's connections that were added before, by host: known before the agent answers. */
  readonly remembered: Readonly<Record<string, readonly string[]>>;
  /** False when the operating system has no keychain the app can use; keys are then refused. */
  readonly keychainAvailable: boolean;
  readonly runtime: AppRuntime;
  /** What a schedule that names no agent runs on, as `host`, `host/connection`, and `model <id>` and `effort <level>` after either; null leaves it to the agents installed. */
  readonly scheduleDefault: string | null;
  /** Why the person's agents configuration cannot be used; null when it can. */
  readonly configProblem: string | null;
}

/** What a person writes about a connection. */
export interface ConnectionSettings {
  readonly provider?: string | null;
  readonly label?: string | null;
  readonly keyVariable?: string | null;
  readonly environment?: Readonly<Record<string, string>>;
  /** True for an account: the agent signs in by itself, in a settings folder of its own, so it takes no key and no settings. */
  readonly account?: boolean;
  /** The connection's key, which goes into the keychain and comes back in no answer. */
  readonly key?: string;
}

/** What a person writes about a model. A field left out stays as it is; null goes back to what the agent says. */
export interface ModelSettings {
  readonly alias?: string | null;
  readonly contextWindow?: number | null;
  readonly capabilities?: readonly string[] | null;
  readonly efforts?: readonly string[] | null;
}

/** What a confirm-model request names: the model, and the connection when it is not the default. */
export interface ConfirmModelRequest {
  readonly connection?: string;
  readonly model: string;
}

/** One word as an agent's command takes it: a model's id, an effort level or a capability. */
export const AGENT_WORD = /^[A-Za-z0-9._:+\x5B\x5D=,][A-Za-z0-9._:+\x5B\x5D=,-]{0,119}$/;

/** The most characters of a name, an alias or a provider a person writes. */
export const AGENT_TEXT_MAX = 120;

/** Why a change to an agent was refused, by name; the answer's `reason` carries one, with the same in English as `detail`. */
export const AGENT_REFUSALS = {
  unknownAgent: "unknown-agent",
  /** The agents file cannot be read. */
  config: "config",
  pluginInstall: "plugin-install-unsupported",
  unknownConnection: "unknown-connection",
  /** The agent keeps one sign-in for the whole computer. */
  oneAccount: "one-account",
  /** The connection names no variable for a key to travel in. */
  noKeyVariable: "connection-takes-no-key",
  noKeychain: "no-keychain",
  keyShape: "key-shape",
  connectionId: "connection-id",
  modelId: "model-id",
  /** The name of the variable a connection's key travels in is no variable name. */
  keyVariable: "key-variable",
  /** A connection's setting is not named as a variable is. */
  settingName: "setting-name",
  /** A connection's setting carries a credential. */
  settingCredential: "setting-credential",
  /** A field of the form holds something it cannot take. */
  fields: "fields",
  /** The path given for an agent's CLI is no program of that agent. */
  program: "program",
  seatText: "seat-text",
} as const;
export type AgentRefusal = (typeof AGENT_REFUSALS)[keyof typeof AGENT_REFUSALS];

export const AGENT_PATHS = {
  agents: "/api/agents",
  scheduleDefault: "/api/agents-schedule-default",
  agent: (host: string) => `/api/agents/${encodeURIComponent(host)}`,
  key: (host: string) => `/api/agents/${encodeURIComponent(host)}/key`,
  /** POST a seat's connection, model and effort: one tiny request, on the person's yes; answers with the agent as it then stands. */
  try: (host: string) => `/api/agents/${encodeURIComponent(host)}/try`,
  /** POST a model, and a connection when it is not the default: when the kept list does not name that model, ask the CLI once more; answers with the agent as it then stands. */
  confirmModel: (host: string) => `/api/agents/${encodeURIComponent(host)}/confirm-model`,
  /** POST: start the agent's own sign-in, or that of the account `connection` names, which opens the browser; answers at once with the agent, whose `signingIn` says how it goes. */
  signIn: (host: string) => `/api/agents/${encodeURIComponent(host)}/sign-in`,
  /** POST: install or update the plugin in the agent, or in the account `connection` names. */
  plugin: (host: string) => `/api/agents/${encodeURIComponent(host)}/plugin`,
  /** PUT the full path of the agent's CLI, or null to have it looked up on PATH. */
  program: (host: string) => `/api/agents/${encodeURIComponent(host)}/program`,
  defaultConnection: (host: string) => `/api/agents/${encodeURIComponent(host)}/default-connection`,
  /** PUT writes one, DELETE takes it off, and POST adds the agent's own sign-in. */
  connection: (host: string, connection: string) => `/api/agents/${encodeURIComponent(host)}/connections/${encodeURIComponent(connection)}`,
  connectionKey: (host: string, connection: string) => `/api/agents/${encodeURIComponent(host)}/connections/${encodeURIComponent(connection)}/key`,
  model: (host: string, connection: string, model: string) => `/api/agents/${encodeURIComponent(host)}/connections/${encodeURIComponent(connection)}/models/${encodeURIComponent(model)}`,
} as const;

/** A host, a connection, a model and an effort as one line of text: `host` or `host/connection`, then `model <id>` and `effort <level>`. */
export interface Seat {
  readonly host: string;
  readonly connection?: string;
  readonly model?: string;
  readonly effort?: string;
}

export const seatText = (seat: Seat): string =>
  [
    seat.connection === undefined || seat.connection === "" ? seat.host : `${seat.host}/${seat.connection}`,
    ...(seat.model === undefined || seat.model === "" ? [] : ["model", seat.model]),
    ...(seat.effort === undefined || seat.effort === "" ? [] : ["effort", seat.effort]),
  ].join(" ");

/** A seat from its text; null when the text names no host. A value from before connections were named reads as the host's default connection. */
export const seatOf = (text: string): Seat | null => {
  const [first = "", ...rest] = text.trim().split(/\s+/);
  const [host = "", connection] = first.split("/");
  if (host === "") return null;
  const seat: { host: string; connection?: string; model?: string; effort?: string } = { host };
  if (connection !== undefined && connection !== "") seat.connection = connection;
  for (let index = 0; index + 1 < rest.length; index += 2) {
    const key = rest[index];
    const value = rest[index + 1];
    if (value === undefined) break;
    if (key === "model") seat.model = value;
    if (key === "effort") seat.effort = value;
  }
  return seat;
};
