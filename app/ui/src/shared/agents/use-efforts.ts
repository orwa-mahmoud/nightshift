import type { AgentInfo, Seat } from "@contracts/agents";
import { EFFORT_SUPPORT, seatOf } from "@contracts/agents";
import { modelNamed } from "./model-named";
import { connectionOf, useAgents } from "./use-agents";

/** What an effort is for: a conversation, or the work of a shift. */
export type EffortUse = "chat" | "shift";

/** Why a seat has no effort to pick. */
export const EFFORT_GAPS = {
  /** Its agent runs every model at the model's own level. */
  none: "none",
  /** Its agent sets the effort through the model, and none is picked yet. */
  modelFirst: "modelFirst",
  /** The model's id already names its effort. */
  carried: "carried",
  /** Nothing its agent lists says which levels it takes. */
  unlisted: "unlisted",
} as const;
export type EffortGap = (typeof EFFORT_GAPS)[keyof typeof EFFORT_GAPS];

/** The efforts a seat can be given, or why there is none. */
export interface EffortOffer {
  readonly efforts: string[];
  readonly gap: EffortGap | null;
}

/** The efforts the seat's model takes: its own, else every effort its connection's models take. An agent not read yet offers none and says nothing against it. */
export const effortsOf = (agents: readonly AgentInfo[], seat: Seat | null, use: EffortUse): EffortOffer => {
  const agent = seat === null ? undefined : agents.find((candidate) => candidate.host === seat.host);
  if (seat === null || agent === undefined) return { efforts: [], gap: null };
  const support = use === "chat" ? agent.capabilities.chatEffort : agent.capabilities.shiftEffort;
  if (support === EFFORT_SUPPORT.none) return { efforts: [], gap: EFFORT_GAPS.none };
  if (support === EFFORT_SUPPORT.model && seat.model === undefined) return { efforts: [], gap: EFFORT_GAPS.modelFirst };
  const models = connectionOf(agent, seat.connection)?.models ?? [];
  const model = modelNamed(models, seat.model);
  if (model !== undefined && model.carriedEffort !== null) return { efforts: [], gap: EFFORT_GAPS.carried };
  const own = model?.efforts ?? [];
  const efforts = [...new Set(own.length > 0 ? own : models.flatMap((each) => each.efforts))];
  return { efforts, gap: efforts.length === 0 ? EFFORT_GAPS.unlisted : null };
};

/** Whether a seat of this offer can be given `effort`: one its model takes, or any while nothing lists which it does. */
export const takesEffort = ({ efforts, gap }: EffortOffer, effort: string): boolean => gap === EFFORT_GAPS.unlisted || efforts.includes(effort);

/** The efforts a picked seat's model takes, and whether it can be given one at all, in a conversation or in a shift. */
export const useEfforts = (choice: string | null, use: EffortUse = "chat"): { efforts: string[]; applies: boolean } => {
  const { agents } = useAgents();
  const { efforts, gap } = effortsOf(agents, choice === null ? null : seatOf(choice), use);
  return { efforts, applies: gap === null || gap === EFFORT_GAPS.unlisted };
};
