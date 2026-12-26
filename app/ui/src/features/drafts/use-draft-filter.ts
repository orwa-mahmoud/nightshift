import type { Draft, DraftState } from "@contracts/drafts";
import { DRAFT_STATES } from "@contracts/drafts";
import { useAddressParams } from "@shared/hooks/use-address-params";
import { keysOf, keysText, type LabelFilter, matchesLabels } from "@shared/labels/use-labels";
import { SEARCH_PARAM } from "@shared/table/use-table-address";
import { useMemo } from "react";

export const ALL_STATES = "all";
type StateChoice = DraftState | typeof ALL_STATES;
export const STATE_CHOICES: readonly StateChoice[] = [DRAFT_STATES.open, DRAFT_STATES.planned, DRAFT_STATES.dropped, ALL_STATES];
/** The list's state in the page's address; left out for the ones that wait. */
const STATE_PARAM = "state";
/** The priorities and the tags the list is narrowed to. */
const LABEL_PARAMS = { priorities: "priority", tags: "tags" } as const;

const choiceOf = (said: string | null): StateChoice => STATE_CHOICES.find((choice) => choice === said) ?? DRAFT_STATES.open;

/** Which drafts the list shows, by state and labels, kept in the page's address. */
export const useDraftFilter = (every: readonly Draft[]) => {
  const [params, setParams] = useAddressParams();
  const state = choiceOf(params.get(STATE_PARAM));
  const [wantedPriorities, wantedTags] = [params.get(LABEL_PARAMS.priorities) ?? "", params.get(LABEL_PARAMS.tags) ?? ""];
  const labels = useMemo<LabelFilter>(() => ({ priorities: keysOf(wantedPriorities), tags: keysOf(wantedTags) }), [wantedPriorities, wantedTags]);
  const change = (write: (params: URLSearchParams) => void) => {
    setParams((now) => {
      const changed = new URLSearchParams(now);
      write(changed);
      return changed;
    }, { replace: true });
  };
  const shows = (one: DraftState) => state === ALL_STATES || state === one;
  const holds = (draft: Draft) => shows(draft.state);
  const shown = useMemo(() => every.filter((draft) => (state === ALL_STATES || draft.state === state) && matchesLabels(draft, labels)), [every, labels, state]);
  return {
    state,
    labels,
    shown,
    /** Whether the list shows the drafts in a state. */
    shows,
    /** Whether the list shows drafts in the state of `draft`. */
    holds,
    isLabelled: labels.priorities.length + labels.tags.length > 0,
    show: (next: string | null) => {
      const choice = choiceOf(next);
      change((params) => {
        if (choice === DRAFT_STATES.open) params.delete(STATE_PARAM);
        else params.set(STATE_PARAM, choice);
      });
    },
    narrow: (next: LabelFilter) => {
      change((params) => {
        for (const [name, param] of Object.entries(LABEL_PARAMS) as [keyof LabelFilter, string][]) {
          if (next[name].length === 0) params.delete(param);
          else params.set(param, keysText(next[name]));
        }
      });
    },
    /** Lets go of the state, the labels and the words, so every draft shows. */
    clear: () => {
      change((params) => {
        for (const param of [...Object.values(LABEL_PARAMS), SEARCH_PARAM]) params.delete(param);
        params.set(STATE_PARAM, ALL_STATES);
      });
    },
    /** Writes into `params` the state that lists `draft`, when the list leaves it out. */
    listIn: (params: URLSearchParams, draft: Draft) => {
      if (!holds(draft)) params.set(STATE_PARAM, draft.state);
    },
  };
};

export type DraftFilter = ReturnType<typeof useDraftFilter>;
