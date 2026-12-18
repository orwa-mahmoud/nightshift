import type { AgentInfo, AgentModel, Seat } from "@contracts/agents";
import { ORIGINS } from "@contracts/agents";
import type { ModelPreferences, ModelRole } from "@contracts/settings";
import { modelConnectionKey } from "@contracts/settings";

/** Where a model picker is: the role it picks for, and the project when it is about one. */
export interface PickContext {
  readonly role?: ModelRole | undefined;
  readonly projectId?: string | null | undefined;
}

/** How a model stands by the person's choice. Disabled says more than hidden, so it wins where both are set. */
export const MODEL_STANDINGS = { shown: "shown", hidden: "hidden", disabled: "disabled" } as const;
export type ModelStanding = (typeof MODEL_STANDINGS)[keyof typeof MODEL_STANDINGS];

export const standingOf = (preferences: ModelPreferences, key: string, model: string): ModelStanding => {
  const choices = preferences.connections[key];
  if (choices?.disabled.includes(model) === true) return MODEL_STANDINGS.disabled;
  return choices?.hidden.includes(model) === true ? MODEL_STANDINGS.hidden : MODEL_STANDINGS.shown;
};

/** The order in force for a connection: the project's own when it has one, else the role's, else the connection's. */
export const orderIn = (preferences: ModelPreferences, key: string, context: PickContext = {}): readonly string[] => {
  const forProject = context.projectId == null ? undefined : preferences.projects[context.projectId]?.[key];
  const forRole = context.role === undefined ? undefined : preferences.roles[context.role]?.[key];
  return forProject ?? forRole ?? preferences.connections[key]?.order ?? [];
};

/**
 * A connection's models in the order in force. A model the order does not name follows, in the
 * agent's own order; a name the connection no longer has is passed over, so a model an agent
 * stops listing never breaks the list.
 */
export const ordered = (models: readonly AgentModel[], preferences: ModelPreferences, key: string, context: PickContext = {}): AgentModel[] => {
  const order = orderIn(preferences, key, context);
  const placed = order.flatMap((id) => models.filter((model) => model.id === id));
  return [...placed, ...models.filter((model) => !order.includes(model.id))];
};

/**
 * What a picker offers of a connection: its models in the order in force, without the hidden
 * and the disabled ones. The model already chosen stays in, whatever its standing: a hidden one
 * keeps working where it is chosen, and a disabled one is shown so the person can replace it.
 */
export const pickable = (models: readonly AgentModel[], preferences: ModelPreferences, key: string, context: PickContext = {}, chosen: readonly (string | null | undefined)[] = []): AgentModel[] =>
  ordered(models, preferences, key, context).filter((model) => chosen.includes(model.id) || standingOf(preferences, key, model.id) === MODEL_STANDINGS.shown);

/** What a model already chosen needs said about it. */
export const CHOSEN_FLAGS = {
  /** The person turned it off: it should be replaced. */
  disabled: "disabled",
  /** The agent no longer lists it: it is kept, and may no longer run. */
  unreported: "unreported",
} as const;
export type ChosenFlag = (typeof CHOSEN_FLAGS)[keyof typeof CHOSEN_FLAGS];

/** Whether the agent itself no longer lists a model: one only the person wrote down, on an agent that lists its models, or one nobody lists. */
export const isUnreported = (agent: AgentInfo, models: readonly AgentModel[], model: string): boolean => {
  if (!agent.listsModels) return false;
  const found = models.find((candidate) => candidate.id === model);
  return found === undefined || found.origin === ORIGINS.configured;
};

/** The flag a seat's model carries where it is already chosen; null for a seat with no model, an agent not read yet, or a model in good standing. */
export const flagOf = (agents: readonly AgentInfo[], preferences: ModelPreferences, seat: Seat | null | undefined): ChosenFlag | null => {
  if (seat?.model === undefined || seat.model === "") return null;
  const agent = agents.find((candidate) => candidate.host === seat.host);
  if (agent === undefined) return null;
  const connectionId = seat.connection === undefined || seat.connection === "" ? agent.defaultConnection : seat.connection;
  const connection = agent.connections.find((candidate) => candidate.id === connectionId);
  if (connection === undefined) return null;
  if (standingOf(preferences, modelConnectionKey(agent.host, connection.id), seat.model) === MODEL_STANDINGS.disabled) return CHOSEN_FLAGS.disabled;
  return isUnreported(agent, connection.models, seat.model) ? CHOSEN_FLAGS.unreported : null;
};

/** `ids` with `id` moved to the place `to`, counted from 0 in the list as it stands. */
export const moved = (ids: readonly string[], id: string, to: number): string[] => {
  const rest = ids.filter((candidate) => candidate !== id);
  const at = Math.max(0, Math.min(to, rest.length));
  return [...rest.slice(0, at), id, ...rest.slice(at)];
};

/** `ids` with `id` in or out. */
export const toggled = (ids: readonly string[], id: string, on: boolean): string[] => (on ? [...ids.filter((candidate) => candidate !== id), id] : ids.filter((candidate) => candidate !== id));
