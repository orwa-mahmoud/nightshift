import type { AgentModel, Seat } from "@contracts/agents";
import { familiesOf, startingMember } from "./model-families";
import { modelNamed } from "./model-named";

/** One model an agent offers, as another agent is told it: once, with the efforts it can run at. */
export interface OfferedModel {
  readonly model: string;
  readonly efforts: readonly string[];
}

/** What each agent offers, by host; an agent may list hundreds of ids, one for every effort. */
export type Offered = Readonly<Record<string, { readonly models: readonly AgentModel[]; /** Its workers take an effort beside the model's id. */ readonly takesEffort: boolean }>>;

const effortsOf = (members: readonly AgentModel[]): readonly string[] => [...new Set(members.flatMap((model) => (model.carriedEffort === null ? model.efforts : [model.carriedEffort])))];

/** The models an agent offers, short enough to read: a name once, whatever number of ids it has. */
export const offeredOf = (offered: Offered): Readonly<Record<string, readonly OfferedModel[]>> =>
  Object.fromEntries(Object.entries(offered).map(([host, { models }]) => [host, familiesOf(models).map((family) => ({ model: family.id, efforts: effortsOf(family.members) }))]));

/** Those of `all` whose model could be meant by `wanted`, a name none of them has: the ones that share a word with it, else all of them. */
export const nearestTo = <Each>(all: readonly Each[], wanted: string, modelOf: (each: Each) => string): readonly Each[] => {
  const words = wanted.toLowerCase().split(/[^a-z]+/).filter((word) => word.length > 2);
  const near = all.filter((each) => words.some((word) => modelOf(each).toLowerCase().includes(word)));
  return near.length > 0 ? near : all;
};

/** What an agent offers that could be meant by a model it does not have. */
export const nearestOffered = (offered: Offered, { host, model = "" }: Seat): readonly OfferedModel[] => nearestTo(offeredOf(offered)[host] ?? [], model, (each) => each.model);

/** The seat a person or an agent means by a model's name and an effort, as the agent's command line takes it, by the full name when that is what they gave; null when the agent offers no such model, or not at that effort. */
export const seatOffered = (offered: Offered, { host, model, effort }: Seat): Seat | null => {
  const agent = offered[host];
  if (agent === undefined) return null;
  const { models, takesEffort } = agent;
  if (model === undefined) return effort === undefined ? { host } : null;
  const exact = modelNamed(models, model);
  const family = familiesOf(models).find((each) => each.id === model || (exact !== undefined && each.members.includes(exact)));
  if (family === undefined) return null;
  const named = exact === undefined ? (startingMember(family)?.id ?? model) : model;
  if (effort === undefined) return { host, model: named };
  const carrying = family.members.find((member) => member.carriedEffort === effort);
  if (carrying !== undefined) return { host, model: carrying.id };
  const own = exact ?? startingMember(family);
  if (own === undefined || !takesEffort) return null;
  // A model that lists no efforts leaves it to the agent to say no.
  return own.efforts.length === 0 || own.efforts.includes(effort) ? { host, model: named, effort } : null;
};
