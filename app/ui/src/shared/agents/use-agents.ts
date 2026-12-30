import type { AgentConnection, AgentInfo, AgentModel, AgentsOverview, Seat } from "@contracts/agents";
import { AGENT_PATHS, CONNECTION_ENTRIES, CONNECTION_KINDS, CONNECTIONS, HOOK_STATES, SIGN_IN_RUNS, SIGN_IN_STATES, seatOf, seatText, TRY_ANSWERS } from "@contracts/agents";
import type { ModelRole } from "@contracts/settings";
import { modelConnectionKey } from "@contracts/settings";
import { NAMESPACES, QUERY_KEYS } from "@core/constants";
import { SECOND_MS } from "@core/time";
import { type QueryClient, queryOptions, type UseQueryResult, useQueries, useQuery } from "@tanstack/react-query";
import { useTranslation } from "react-i18next";
import { getJson } from "../api/client";
import { useModelPreferences } from "../settings/use-settings";
import { familiesOf, spokenId } from "./model-families";
import { pickable } from "./model-choices";

/** One agent and its own request: pending until that agent's CLI answers, failed on its own. */
export interface AgentEntry {
  readonly host: string;
  readonly query: UseQueryResult<AgentInfo>;
}

/**
 * How long an agent's answer stands before a screen asks again. Asking runs the agent's CLI, which
 * takes seconds, and every picker reads the agents, so each new one asking at once would fill the
 * browser's few connections to the app. The Agents page asks afresh each time it opens.
 */
const AGENT_ANSWER_MS = 60_000;

/** How a screen reads the agents: from the last minute's answer, or afresh. */
interface AgentReading {
  readonly fresh?: boolean;
}

const overviewQuery = queryOptions({ queryKey: QUERY_KEYS.agents, queryFn: ({ signal }) => getJson<AgentsOverview>(AGENT_PATHS.agents, signal), staleTime: AGENT_ANSWER_MS });
const agentQuery = (host: string) => queryOptions({ queryKey: QUERY_KEYS.agent(host), queryFn: ({ signal }) => getJson<AgentInfo>(AGENT_PATHS.agent(host), signal), staleTime: AGENT_ANSWER_MS });

/**
 * The agents once every one was asked, for a choice that would be wrong while some still answer. One
 * whose answer cannot be read is left out: it can be given nothing now.
 */
export const readAgents = async (client: QueryClient): Promise<readonly AgentInfo[]> => {
  const { hosts } = await client.query(overviewQuery);
  const answers = await Promise.allSettled(hosts.map((host) => client.query(agentQuery(host))));
  return answers.flatMap((answer) => (answer.status === "fulfilled" ? [answer.value] : []));
};

const reading = ({ fresh = false }: AgentReading) => (fresh ? { refetchOnMount: "always" as const } : {});

/** Whether an agent still needs something a person does outside the app: installing it, signing in from a terminal, or Nightshift and its hooks in it. */
const needsPerson = (agent: AgentInfo): boolean =>
  standingOf(agent) !== AGENT_STANDINGS.ready || agent.connections.some((each) => each.account?.signedIn === SIGN_IN_STATES.no) || [agent, ...agent.connections.flatMap(({ account }) => account ?? [])].some(({ plugin }) => !plugin.installed || !plugin.compatible || plugin.hooks !== HOOK_STATES.on);

/** A page that reads the agents afresh asks again, when the person comes back to it, each one they may just have set up. */
const readingAgent = (how: AgentReading) =>
  how.fresh === true
    ? { ...reading(how), refetchOnWindowFocus: ({ state }: { readonly state: { readonly data: AgentInfo | undefined } }) => (state.data === undefined || needsPerson(state.data) ? ("always" as const) : false) }
    : {};

export const useAgentsOverview = (how: AgentReading = {}) => useQuery({ ...overviewQuery, ...reading(how) });

/** An agent's name as a person reads it, known before the agent's own CLI answers; its id until then. */
export const useAgentTitle = (): ((host: string) => string) => {
  const overview = useAgentsOverview();
  return (host) => overview.data?.titles[host] ?? host;
};

/** How often an agent whose sign-in is open in the browser is asked again. */
const SIGNING_IN_POLL_MS = 2 * SECOND_MS;

/** Whether a sign-in of the agent, or of one of its accounts, is open in the browser. */
const isSigningIn = (agent: AgentInfo | undefined): boolean =>
  agent !== undefined && [agent.signingIn, ...agent.connections.flatMap(({ account }) => (account === null ? [] : [account.signingIn]))].some(({ state }) => state === SIGN_IN_RUNS.running);

/** Every agent, each read on its own, so a slow CLI holds back only its own row. */
export const useAgents = (how: AgentReading = {}) => {
  const overview = useAgentsOverview(how);
  const hosts = overview.data?.hosts ?? [];
  const queries = useQueries({
    queries: hosts.map((host) => ({ ...agentQuery(host), refetchInterval: ({ state }: { readonly state: { readonly data: AgentInfo | undefined } }) => (isSigningIn(state.data) ? SIGNING_IN_POLL_MS : false), ...readingAgent(how) })),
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

/**
 * An agent as it stands on one of its connections: an account has a sign-in and a Nightshift copy of
 * its own, and every other connection shares the agent's.
 */
export const agentOn = <T extends Pick<AgentInfo, "signedIn">>(agent: T, connection: AgentConnection | undefined): T => ({ ...agent, ...connection?.account });

/** The account a connection is, as a request names it; nothing for a connection that is none. */
export const accountOf = (connection: AgentConnection | undefined): { readonly connection?: string } => (connection?.account == null ? {} : { connection: connection.id });

/** How an agent stands for work: `unknown` when nothing reads its sign-in and it was never tried. */
export const AGENT_STANDINGS = { ready: "ready", unknown: "unknown", missing: "missing", signedOut: TRY_ANSWERS.signedOut, outOfUsage: TRY_ANSWERS.outOfUsage, silent: TRY_ANSWERS.silent, failed: TRY_ANSWERS.failed, noKey: "no-key" } as const;
type AgentStanding = (typeof AGENT_STANDINGS)[keyof typeof AGENT_STANDINGS];

/** An agent's standing, from what came back when it was last tried, else from what its CLI says of its sign-in. */
export const standingOf = (agent: Pick<AgentInfo, "installed" | "connection" | "signedIn" | "lastTry">): AgentStanding => {
  if (!agent.installed) return AGENT_STANDINGS.missing;
  if (agent.lastTry !== null) return agent.lastTry.answer;
  if (agent.connection !== CONNECTIONS.none) return AGENT_STANDINGS.ready;
  return agent.signedIn === SIGN_IN_STATES.unknown ? AGENT_STANDINGS.unknown : AGENT_STANDINGS.signedOut;
};

/** One connection's standing: whether it has the sign-in or the key it runs on, and what came back when it was last tried. */
export const connectionStanding = (agent: Pick<AgentInfo, "installed" | "signedIn">, connection: AgentConnection): AgentStanding => {
  if (!agent.installed) return AGENT_STANDINGS.missing;
  if (connection.keyVariable !== null && connection.hasKey === false) return AGENT_STANDINGS.noKey;
  if (connection.lastTry !== null) return connection.lastTry.answer;
  const { signedIn } = agentOn(agent, connection);
  if (connection.kind !== CONNECTION_KINDS.signIn || signedIn === SIGN_IN_STATES.yes) return AGENT_STANDINGS.ready;
  return signedIn === SIGN_IN_STATES.unknown ? AGENT_STANDINGS.unknown : AGENT_STANDINGS.signedOut;
};

/** Whether an agent can be given work: nothing known stands against it. */
export const useCanWork = (): ((host: string) => boolean) => {
  const { agents } = useAgents();
  return (host) => agents.some((agent) => agent.host === host && ([AGENT_STANDINGS.ready, AGENT_STANDINGS.unknown] as readonly string[]).includes(standingOf(agent)));
};

/**
 * The agent a new conversation starts with when the person has chosen none: the first of `hosts`
 * that is installed and connected, then the first installed, then the first listed.
 */
export const readyHost = (listed: readonly string[], agents: readonly Pick<AgentInfo, "host" | "installed" | "connection" | "connections" | "defaultConnection">[]): string | null => {
  const of = (host: string) => agents.find((agent) => agent.host === host);
  const hosts = listed.filter((host) => {
    const agent = of(host);
    return agent === undefined || isAgentOffered(agent);
  });
  return hosts.find((host) => of(host)?.installed === true && of(host)?.connection !== CONNECTIONS.none) ?? hosts.find((host) => of(host)?.installed === true) ?? hosts[0] ?? null;
};

/** A model as a picker names it: the person's alias for it, else the agent's own name, else its id as a person reads it. */
export const modelLabel = (model: AgentModel): string => model.alias ?? model.label ?? spokenId(model.id);

/** A model's name by its id, as the pickers show it, from any agent's lists; the id itself when no agent lists it. */
export const useModelName = (): ((id: string) => string) => {
  const { agents } = useAgents();
  return (id) => {
    const families = agents.flatMap((agent) => agent.connections.flatMap((connection) => familiesOf(connection.models)));
    const family = families.find((each) => each.members.some((member) => member.id === id));
    const model = family?.members.find((member) => member.id === id);
    if (family === undefined || model === undefined) return spokenId(id);
    return family.members.length > 1 ? family.label : modelLabel(model);
  };
};

const MILLION = 1_000_000;
const THOUSAND = 1_000;

/** A context window as a picker shows it, written as the ring writes a million: 1M, 1.05M, 272K. */
const windowText = (tokens: number): string => (tokens >= MILLION ? `${String(Number((tokens / MILLION).toFixed(2)))}M` : `${String(Math.round(tokens / THOUSAND))}K`);

/** A model as a picker offers it: its name, and its context window when the agent states one, such as "Fable 5.2 · 1M". */
export const modelChoiceLabel = (model: AgentModel): string => (model.contextWindow === null || modelLabel(model).endsWith(` · ${windowText(model.contextWindow)}`) ? modelLabel(model) : `${modelLabel(model)} · ${windowText(model.contextWindow)}`);

/** A connection as every screen names it: the person's label for it, else what kind it is; one of their own without a label keeps its id. */
export const useConnectionName = (): ((connection: AgentConnection) => string) => {
  const { t } = useTranslation(NAMESPACES.agents);
  return (connection) => connection.label ?? (connection.kind === CONNECTION_KINDS.custom || connection.account !== null ? connection.id : t(`connections.kind.${connection.kind}`));
};

/** True when a connection can be used now: any but a key connection whose key was never saved. */
export const isSetUp = (connection: AgentConnection): boolean => connection.kind !== CONNECTION_KINDS.apiKey || connection.hasKey !== false;

/** True for one of the person's connections, whether it works now or not. */
export const isAdded = (connection: AgentConnection): boolean => connection.entry === CONNECTION_ENTRIES.added;

/** True when a picker offers a connection: it can be used now, and the person has not taken it off. */
export const isOffered = (connection: AgentConnection): boolean => connection.entry !== CONNECTION_ENTRIES.removed && isSetUp(connection);

/** False when what an agent runs on by default is a connection the person took off, so there is nothing to offer it with. */
export const isAgentOffered = (agent: Pick<AgentInfo, "connections" | "defaultConnection">): boolean =>
  agent.connections.find((connection) => connection.id === agent.defaultConnection)?.entry !== CONNECTION_ENTRIES.removed;

type Runnable = Pick<AgentInfo, "host" | "installed" | "plugin" | "connection" | "connections" | "defaultConnection" | "signedIn" | "lastTry">;

/** The agent a conversation about a project runs on: `last`, the one the person spoke with last, when it can, else the first that is signed in, else the first; null when there is none. */
const hostAmong = (able: readonly Runnable[], last: string | null): string | null => {
  const offered = able.filter(isAgentOffered);
  const ready = offered.filter((agent) => standingOf(agent) === AGENT_STANDINGS.ready);
  return (ready.find((agent) => agent.host === last) ?? ready[0] ?? offered[0])?.host ?? null;
};

/** The agent that can run a skill of the plugin; null when none has Nightshift. */
export const pluginHost = (agents: readonly Runnable[], last: string | null = null): string | null => hostAmong(agents.filter((agent) => agent.installed && agent.plugin.installed), last);

/** The agent that can talk about a project with the app's own tools, the plugin or not. */
export const chatHost = (agents: readonly (Runnable & Pick<AgentInfo, "capabilities">)[], last: string | null = null): string | null => hostAmong(agents.filter((agent) => agent.installed && agent.capabilities.chat), last);

/** The connection a launch runs on: the one it names, else the agent's default. */
export const connectionOf = (agent: AgentInfo, named?: string | null): AgentConnection | undefined => agent.connections.find((connection) => connection.id === (named ?? agent.defaultConnection));

export interface ModelChoice {
  readonly value: string;
  readonly label: string;
}

/** What a model picker offers of one agent. */
interface ChoiceOptions {
  /** Also the agent's other connections that are set up, each with its own models; without it, the default connection only. */
  readonly connections?: boolean;
  /** Only agents that offer this. */
  readonly needs?: "chat" | "shift";
  /** What the picker picks for, and the project it is about: each may have its own order of models. */
  readonly role?: ModelRole;
  readonly projectId?: string | null;
  /** Seats already chosen, as their text: a hidden or disabled model one of them names stays in the list. */
  readonly keep?: readonly (string | null)[];
}


/** A connection work can be given to: its seat with no model, and the name the pickers show it by. */
interface Reach {
  readonly agent: AgentInfo;
  readonly connection: AgentConnection;
  readonly seat: Seat;
  readonly name: string;
}

const seatsIn = (keep: ChoiceOptions["keep"] = []): Seat[] => keep.flatMap((text) => (text === null ? [] : [seatOf(text)])).flatMap((seat) => (seat === null ? [] : [seat]));

/** Every connection of the installed agents that `options` lets a person pick, agent by agent. */
const useReaches = (options: ChoiceOptions): Reach[] => {
  const { agents } = useAgents();
  const connectionName = useConnectionName();
  const kept = seatsIn(options.keep);
  return agents
    .filter((agent) => agent.installed && (options.needs === undefined || agent.capabilities[options.needs]))
    .flatMap((agent) =>
      agent.connections
        .filter((connection) => {
          const isKept = kept.some((seat) => seat.host === agent.host && (seat.connection ?? agent.defaultConnection) === connection.id);
          if (connection.id === agent.defaultConnection) return isAgentOffered(agent) || isKept;
          return options.connections === true && (isOffered(connection) || isKept);
        })
        .map((connection) =>
          connection.id === agent.defaultConnection
            ? { agent, connection, seat: { host: agent.host }, name: connection.account === null ? agent.title : `${agent.title} · ${connectionName(connection)}` }
            : { agent, connection, seat: { host: agent.host, connection: connection.id }, name: `${agent.title} · ${connectionName(connection)}` },
        ),
    );
};

/** Every agent and connection a person can pick, without a model: `host`, or `host/connection` for another connection than the agent's default. */
export const useAgentChoices = (options: ChoiceOptions = {}): ModelChoice[] => useReaches(options).map(({ seat, name }) => ({ value: seatText(seat), label: name }));

/**
 * Every agent, connection and model a person can pick, as a seat's text: `host`, `host model <id>`,
 * and for another connection than the agent's default `host/connection` before it. A model a person
 * added by hand is listed beside the ones the agent reported.
 */
export const useModelChoices = (options: ChoiceOptions = {}): ModelChoice[] => {
  const preferences = useModelPreferences();
  const kept = seatsIn(options.keep);
  return useReaches(options).flatMap(({ agent, connection, seat, name }) => {
    // The models in the person's order, without the ones they hid or turned off, save one already chosen.
    const chosen = kept.filter((candidate) => candidate.host === agent.host && (candidate.connection ?? agent.defaultConnection) === connection.id).map((candidate) => candidate.model);
    const models = pickable(connection.models, preferences, modelConnectionKey(agent.host, connection.id), { role: options.role, projectId: options.projectId }, chosen);
    return [{ value: seatText(seat), label: name }, ...models.map((model) => ({ value: seatText({ ...seat, model: model.id }), label: `${name} · ${modelChoiceLabel(model)}` }))];
  });
};
