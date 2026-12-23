import type { AgentConnection, AgentInfo, Seat } from "@contracts/agents";
import { seatOf } from "@contracts/agents";
import type { ModelRole } from "@contracts/settings";
import { modelConnectionKey } from "@contracts/settings";
import { useModelPreferences } from "../settings/use-settings";
import { type Choice, withSaved } from "../ui/choices";
import { pickable } from "./model-choices";
import { spokenId } from "./model-families";
import { connectionOf, isSetUp, modelChoiceLabel, useAgentChoices, useAgents, useAgentTitle } from "./use-agents";
import { type EffortGap, type EffortUse, effortsOf, takesEffort } from "./use-efforts";

/** A seat as three fields hold it: the agent as `host` or `host/connection`, its model and its effort. An empty one is not chosen. */
export interface SeatParts {
  readonly host: string;
  readonly model: string;
  readonly effort: string;
}

/** What stands against the agent that is chosen. */
export const AGENT_FLAGS = {
  /** It is here, and cannot do what the seat is for. */
  cannot: "cannot",
  /** It is not set up here, or no longer has the connection the seat names. */
  gone: "gone",
} as const;
type AgentFlag = (typeof AGENT_FLAGS)[keyof typeof AGENT_FLAGS];

/** Why there is no model to pick. */
export const MODEL_GAPS = { agentFirst: "agentFirst", reading: "reading", unread: "unread", unlisted: "unlisted" } as const;
export type ModelGap = (typeof MODEL_GAPS)[keyof typeof MODEL_GAPS];

/** What each field of a seat offers, as the agents themselves list it, and what to say where one offers nothing. */
export interface SeatOffer {
  readonly seat: SeatParts;
  /** The chosen agent's name, known before the agent answers; empty while none is chosen. */
  readonly title: string;
  readonly agent: AgentInfo | undefined;
  /** The chosen agent as a value of `agents`. */
  readonly picked: string | null;
  readonly agents: readonly Choice[];
  readonly agentFlag: AgentFlag | null;
  /** The chosen agent is one the project added. */
  readonly isAdded: boolean;
  /** The agents are being asked, or could not be read. */
  readonly reading: boolean;
  readonly unread: boolean;
  readonly models: readonly Choice[];
  readonly modelGap: ModelGap | null;
  readonly efforts: readonly Choice[];
  readonly effortGap: EffortGap | null;
  /** The chosen effort is not among those the model takes. */
  readonly effortGone: boolean;
  /** The seat with another agent: its model and effort are the new agent's to choose. */
  readonly withAgent: (host: string) => SeatParts;
  /** The seat with another model, and its effort while that model takes it. */
  readonly withModel: (model: string) => SeatParts;
}

interface OfferOptions {
  readonly use: EffortUse;
  /** What the seat is picked for, and the project it is about: each may have its own order of models. */
  readonly role?: ModelRole;
  readonly projectId?: string | null;
  /** Whether an agent's other connections can be picked too. */
  readonly connections?: boolean;
  /** The agents the project added that can be picked too: each runs its own command, with no model or effort to choose. */
  readonly added?: readonly string[];
}

const NONE_ADDED: readonly string[] = [];

/** The seat the three fields name; null while no agent is chosen. */
export const seatOfParts = ({ host, model, effort }: SeatParts): Seat | null => {
  const named = seatOf(host);
  return named === null ? null : { ...named, ...(model === "" ? {} : { model }), ...(effort === "" ? {} : { effort }) };
};

const choicesOf = (values: readonly string[]): Choice[] => values.map((value) => ({ value, label: value }));

const agentFlagOf = (agent: AgentInfo, connection: AgentConnection | undefined, use: EffortUse): AgentFlag | null => {
  const isUsable = connection !== undefined && (connection.id === agent.defaultConnection || isSetUp(connection));
  if (!agent.installed || !isUsable) return AGENT_FLAGS.gone;
  return agent.capabilities[use] ? null : AGENT_FLAGS.cannot;
};

/** What a seat's agent, model and effort can be, each following the one before it. */
export const useSeatOffer = (seat: SeatParts, { use, role, projectId, connections = true, added = NONE_ADDED }: OfferOptions): SeatOffer => {
  const { overview, entries, agents } = useAgents();
  const titleOf = useAgentTitle();
  const preferences = useModelPreferences();
  const offered = useAgentChoices({ connections, needs: use, keep: [seat.host] });
  const named = seatOf(seat.host);
  const entry = entries.find((candidate) => candidate.host === named?.host);
  const agent = entry?.query.data;
  const connection = agent === undefined ? undefined : connectionOf(agent, named?.connection);
  // The agent's default connection is offered by the agent's name alone, however the seat names it.
  const picked = agent !== undefined && connection?.id === agent.defaultConnection ? agent.host : seat.host;
  const spoken = (value: string): string => {
    const other = seatOf(value);
    return other === null ? value : [titleOf(other.host), other.connection].filter((part) => part !== undefined).join(" · ");
  };
  const models = agent === undefined || connection === undefined ? [] : pickable(connection.models, preferences, modelConnectionKey(agent.host, connection.id), { role, projectId }, [seat.model]);
  const offerFor = (model: string) => effortsOf(agents, seatOfParts({ host: seat.host, model, effort: "" }), use);
  const { efforts, gap } = offerFor(seat.model);

  const isAdded = added.includes(seat.host);
  const agentFlag = (): AgentFlag | null => {
    if (named === null || isAdded) return null;
    if (agent !== undefined) return agentFlagOf(agent, connection, use);
    return overview.data !== undefined && entry === undefined ? AGENT_FLAGS.gone : null;
  };
  const modelGap = (): ModelGap | null => {
    if (named === null) return MODEL_GAPS.agentFirst;
    if (agent !== undefined) return connection !== undefined && models.length === 0 ? MODEL_GAPS.unlisted : null;
    if (overview.isPending || entry?.query.isPending === true) return MODEL_GAPS.reading;
    return entry?.query.isError === true ? MODEL_GAPS.unread : null;
  };
  const withModel = (model: string): SeatParts => ({ ...seat, model, effort: takesEffort(offerFor(model), seat.effort) ? seat.effort : "" });

  return {
    seat,
    title: named === null ? "" : (offered.find((choice) => choice.value === picked)?.label ?? spoken(seat.host)),
    agent,
    picked: seat.host === "" ? null : picked,
    agents: withSaved([...offered, ...choicesOf(added)], [picked], spoken),
    agentFlag: agentFlag(),
    isAdded,
    reading: overview.isPending || entries.some(({ query }) => query.isPending),
    unread: overview.isError,
    models: withSaved(models.map((model) => ({ value: model.id, label: modelChoiceLabel(model) })), [seat.model], spokenId),
    modelGap: modelGap(),
    efforts: withSaved(choicesOf(efforts), [seat.effort]),
    effortGap: gap,
    effortGone: agent !== undefined && gap === null && seat.effort !== "" && !efforts.includes(seat.effort),
    withAgent: (host) => ({ host, model: "", effort: "" }),
    withModel,
  };
};
