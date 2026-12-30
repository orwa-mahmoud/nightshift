import { ACTION_KINDS } from "@contracts/catalog";
import type { Label, LabelsResponse } from "@contracts/drafts";
import { enumOf, noneNamed, titled } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { itemName, type ProjectDecision } from "@shared/decisions/answer";
import { allLabels, keysOf, keysText, labelKeyOf, labelsQuery, NOT_SET } from "@shared/labels/use-labels";
import type { Choice } from "@shared/ui/choices";
import { readableMarkdown } from "@shared/ui/readable-markdown";
import { useQueryClient } from "@tanstack/react-query";
import { itemsOf, named } from "./filter-options";
import { type DecisionFilters, GROUPS, MAKERS, ORDERS, SORTS, STATE_CHOICES } from "./filters";
import { readDecisions } from "./queries";

/** What a call sets a filter to: a choice by its value or its name, or nothing to let go of it; any other is refused with the ones there are. */
const choiceMeant = (choices: readonly Choice[], said: string, what: string): string => {
  const sought = said.trim().toLowerCase();
  if (sought === "") return "";
  const found = choices.find((choice) => choice.value === said) ?? choices.find((choice) => choice.label.toLowerCase() === sought);
  if (found !== undefined) return found.value;
  throw noneNamed(what, said, choices.map((choice) => titled(choice.value, choice.label)));
};

/** The keys of the labels a call names between commas; the mark for "not set" stands for the decisions that carry none. */
const labelsMeant = (labels: readonly Label[], said: string, what: string, carried: readonly (string | null)[]): string =>
  keysText(keysOf(said).map((word) => (word.trim() === NOT_SET ? NOT_SET : labelKeyOf(labels, word.trim(), what, carried))));

/** The filters a call sets, each to one there is: a name no decision holds is refused, never shown as an empty list. */
const filtersMeant = (said: Partial<DecisionFilters>, decisions: readonly ProjectDecision[], labels: LabelsResponse): Partial<DecisionFilters> => ({
  ...said,
  ...(said.shift === undefined ? {} : { shift: choiceMeant(named(decisions.map((decision) => decision.shift)), said.shift, "shift") }),
  ...(said.item === undefined ? {} : { item: choiceMeant(itemsOf(decisions), said.item, "item") }),
  ...(said.by === undefined ? {} : { by: choiceMeant(named(decisions.map((decision) => decision.by)), said.by, "person who answered") }),
  ...(said.priorities === undefined ? {} : { priorities: labelsMeant(labels.priorities, said.priorities, "priority", decisions.map((decision) => decision.priority)) }),
  ...(said.tags === undefined ? {} : { tags: labelsMeant(labels.tags, said.tags, "tag", decisions.flatMap((decision) => decision.tags)) }),
});

interface Listed {
  readonly projectId: string | undefined;
  /** The decisions the list shows. */
  readonly shown: readonly ProjectDecision[];
  readonly openCard: (decision: ProjectDecision) => void;
  readonly close: () => void;
  readonly set: (change: Partial<DecisionFilters>) => void;
}

/** What a conversation does with the list of decisions: opens one of it, and chooses which it shows. */
export const useListActions = ({ projectId, shown, openCard, close, set }: Listed): void => {
  const client = useQueryClient();
  const ids = shown.map((decision) => decision.id);

  useAction(
    () => ({
      descriptor: {
        key: "decision.open",
        kind: ACTION_KINDS.navigate,
        description: "Open a decision that is listed, to read it and, when it is open, answer it.",
        arguments: {
          type: "object",
          properties: { decisionId: { type: "string", enum: enumOf(ids), description: "The decision." } },
          required: ["decisionId"],
          additionalProperties: false,
        },
      },
      isAvailable: () => ids.length > 0,
      run: (args) => {
        const decision = shown.find((candidate) => candidate.id === args.decisionId) ?? null;
        if (decision === null) close();
        else openCard(decision);
        // The agent gets what the person now sees: the question, its default and how to undo it.
        return decision === null ? null : { title: decision.title, state: decision.state, project: decision.projectName, shift: decision.shift, item: itemName(decision), text: readableMarkdown(decision.text), answer: decision.answer };
      },
    }),
    [shown],
  );

  useAction(
    () => ({
      descriptor: {
        key: "decision.find",
        kind: ACTION_KINDS.navigate,
        description: "Choose which decisions the list shows: their state, the words to find, a shift, an item, who answered, whether a person or an agent decided, the order and the grouping. A field left out keeps its choice, and an empty one lets go of it.",
        arguments: {
          type: "object",
          properties: {
            state: { type: "string", enum: [...STATE_CHOICES], description: "Which ones by how they stand; later is put off into a draft." },
            words: { type: "string", description: "Words to find in the title, the text and the answer." },
            shift: { type: "string", description: "A shift's name, one that decisions came up in." },
            item: { type: "string", description: "An item, by its id or its title." },
            by: { type: "string", description: "Who answered, by name." },
            decidedBy: { type: "string", enum: [...MAKERS], description: "The ones a person decided, or the ones an agent did." },
            sort: { type: "string", enum: [...SORTS], description: "What the list is sorted by." },
            priorities: { type: "string", description: "Priorities by name, between commas; - for none set." },
            tags: { type: "string", description: "Tags by name, between commas; - for none." },
            order: { type: "string", enum: [...ORDERS], description: "Earliest first, or latest first." },
            group: { type: "string", enum: [...GROUPS], description: "What the list is grouped by; none is one list." },
          },
          required: [],
          additionalProperties: false,
        },
      },
      run: async (args) => {
        const said = Object.fromEntries(Object.entries(args).filter(([, value]) => typeof value === "string")) as Partial<DecisionFilters>;
        const decisions = await readDecisions(client, projectId ?? "");
        const carried = await Promise.all([...new Set(decisions.map((decision) => decision.projectId))].map((id) => client.query(labelsQuery(id))));
        set(filtersMeant(said, decisions, allLabels(carried)));
        return null;
      },
    }),
    [set, client, projectId],
  );
};
