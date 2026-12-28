import { type ArchiveRequest, ITEM_BECOMES, type ItemBecomes, type ItemChoice, type LeftOpen, type ShiftSummary } from "@contracts/shifts";
import { enumOf, isRecord, textListArgument, titled } from "@shared/catalog/arguments";

/** What the person does with an open decision of a shift to archive. */
export const DECISION_CHOICES = { keep: "keep", answer: "answer" } as const;
export type DecisionChoice = (typeof DECISION_CHOICES)[keyof typeof DECISION_CHOICES];

/** What was chosen so far about one shift's open work, each by the id of the record. */
export interface ShiftChoices {
  readonly items: Readonly<Record<string, ItemBecomes>>;
  readonly decisions: Readonly<Record<string, DecisionChoice>>;
}
/** The choices about several shifts, by the shift's id. */
export type ChoicesByShift = Readonly<Record<string, ShiftChoices>>;

export const NO_CHOICES: ShiftChoices = { items: {}, decisions: {} };

/** The open records of `shift` that still wait for a choice, and how many ask for one. */
export interface Undecided {
  readonly items: readonly string[];
  readonly decisions: readonly string[];
  readonly asked: number;
}

/** `choices` with every decision that can only be kept open kept open: there is nothing for the person to choose about it. */
export const withOnlyChoices = ({ leaves }: ShiftSummary, { items, decisions }: ShiftChoices, isOnlyKept: (id: string) => boolean): ShiftChoices => ({
  items,
  decisions: { ...decisions, ...Object.fromEntries((leaves?.decisions ?? []).filter(({ id }) => isOnlyKept(id)).map(({ id }) => [id, DECISION_CHOICES.keep])) },
});

/** What of `shift` still has no choice. A decision to answer in the window waits until `isAnswered` says it was. */
export const undecidedOf = ({ leaves }: ShiftSummary, { items, decisions }: ShiftChoices, isAnswered: (id: string) => boolean): Undecided => ({
  items: (leaves?.items ?? []).map(({ id }) => id).filter((id) => items[id] === undefined),
  decisions: (leaves?.decisions ?? []).map(({ id }) => id).filter((id) => decisions[id] !== DECISION_CHOICES.keep && !isAnswered(id)),
  asked: (leaves?.items.length ?? 0) + (leaves?.decisions.length ?? 0),
});

/** `choices` with `choice` for each of `open` that has none yet; what the person chose stays. */
export const chosenForRest = <Value,>(chosen: Readonly<Record<string, Value>>, open: readonly string[], choice: Value): Readonly<Record<string, Value>> => ({ ...Object.fromEntries(open.map((id) => [id, choice])), ...chosen });

/** The request that archives `shift` as it was chosen; a decision answered in the window needs no word in it. */
export const requestOf = ({ leaves }: ShiftSummary, { items, decisions }: ShiftChoices): ArchiveRequest => ({
  items: (leaves?.items ?? []).flatMap(({ id }) => {
    const becomes = items[id];
    return becomes === undefined ? [] : [{ id, becomes }];
  }),
  keepDecisions: (leaves?.decisions ?? []).filter(({ id }) => decisions[id] === DECISION_CHOICES.keep).map(({ id }) => id),
});

const BECOMES: readonly ItemBecomes[] = Object.values(ITEM_BECOMES);

const itemChoice = (value: unknown): ItemChoice => {
  const id = isRecord(value) ? value.id : undefined;
  const becomes = isRecord(value) ? BECOMES.find((each) => each === value.becomes) : undefined;
  if (typeof id !== "string" || becomes === undefined) throw new Error(`items must name each item by its id, with what it becomes: ${BECOMES.join(", ")}`);
  return { id, becomes };
};

/** The choices an action was given about one shift, read loudly; the ones left out are for the server to name. */
export const requestArgument = ({ items = [], keepDecisions = [] }: Readonly<Record<string, unknown>>): ArchiveRequest => {
  if (!Array.isArray(items)) throw new Error("items must be a list");
  return { items: items.map(itemChoice), keepDecisions: textListArgument(keepDecisions, "keepDecisions") };
};

/** The choices an action was given about several shifts, by the shift's id. */
export const requestsArgument = (value: unknown = []): ReadonlyMap<string, ArchiveRequest> => {
  if (!Array.isArray(value)) throw new Error("choices must be a list");
  return new Map(
    value.map((each: unknown) => {
      if (!isRecord(each) || typeof each.shiftId !== "string") throw new Error("choices must name each shift by its shiftId");
      return [each.shiftId, requestArgument(each)];
    }),
  );
};

const namesOf = (open: readonly LeftOpen[]): string => (open.length === 0 ? "none" : open.map(({ id, title }) => titled(id, title)).join("; "));

/** The fields an action takes for the choices about `shifts`, naming what each really leaves open. */
export const requestFields = (shifts: readonly ShiftSummary[]) => {
  const items = shifts.flatMap(({ leaves }) => leaves?.items ?? []);
  const decisions = shifts.flatMap(({ leaves }) => leaves?.decisions ?? []);
  return {
    items: {
      type: "array",
      items: {
        type: "object",
        properties: { id: { type: "string", enum: enumOf([...new Set(items.map(({ id }) => id))]) }, becomes: { type: "string", enum: BECOMES } },
        required: ["id", "becomes"],
        additionalProperties: false,
      },
      description: `What becomes of each unfinished item: a draft, or closed as already done or not needed. Every one needs a choice. The unfinished items: ${namesOf(items)}.`,
    },
    keepDecisions: {
      type: "array",
      items: { type: "string", enum: enumOf([...new Set(decisions.map(({ id }) => id))]) },
      uniqueItems: true,
      description: `The open decisions that stay open in the project. Every other one is answered first, with decision.answer. The open decisions: ${namesOf(decisions)}.`,
    },
  };
};
