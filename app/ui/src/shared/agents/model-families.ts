import type { AgentModel } from "@contracts/agents";

/** One model of an agent whose ids carry the effort: the ids it lists, one per effort. */
export interface ModelFamily {
  /** The id without its effort, such as `gpt-5.3-codex`. */
  readonly id: string;
  /** The words every member's name holds, such as "Codex 5.3"; the id when none has a name. */
  readonly label: string;
  /** Its ids, in the agent's order; a member whose id names no effort is the model at its default. */
  readonly members: readonly AgentModel[];
}

/** The id of a model's family: its id without the effort it carries. */
export const familyIdOf = (model: AgentModel): string => (model.carriedEffort === null ? model.id : model.id.slice(0, -(model.carriedEffort.length + 1)));

/** The words every name holds, in the first name's order, less the words that name an effort. */
const sharedWords = (names: readonly string[], effortWords: ReadonlySet<string>): string => {
  const [first = [], ...rest] = names.map((name) => name.split(" "));
  return first.filter((word) => !effortWords.has(word.toLowerCase()) && rest.every((words) => words.includes(word))).join(" ");
};

/** Every word of the efforts the agent's ids carry, such as "extra" and "high" from `extra-high`. */
const effortWordsOf = (models: readonly AgentModel[]): Set<string> =>
  new Set(models.flatMap((model) => (model.carriedEffort === null ? [] : model.carriedEffort.split("-"))));

/** The agent's models grouped one entry per model, in the order the agent lists them first. */
export const familiesOf = (models: readonly AgentModel[]): ModelFamily[] => {
  const grouped = new Map<string, AgentModel[]>();
  for (const model of models) {
    const id = familyIdOf(model);
    grouped.set(id, [...(grouped.get(id) ?? []), model]);
  }
  const effortWords = effortWordsOf(models);
  return [...grouped.entries()].map(([id, members]) => {
    const names = members.map((member) => member.label ?? member.id);
    const label = members.length === 1 ? (names[0] ?? id) : sharedWords(names, effortWords);
    return { id, label: label === "" ? id : label, members };
  });
};

/** The member a family starts on: the one whose id names no effort, else the first the agent lists. */
export const startingMember = (family: ModelFamily): AgentModel | undefined => family.members.find((member) => member.carriedEffort === null) ?? family.members[0];
