import { DECIDED_BY, type DecidedBy, DECISION_QUERY, DECISION_SORTS, DECISION_STATES, type DecisionState } from "@contracts/plans";
import { useCallback, useMemo } from "react";
import { useAddressParams } from "@shared/hooks/use-address-params";

/** The state filter's own choice for every state at once. */
export const ALL_STATES = "all";
export type StateChoice = DecisionState | typeof ALL_STATES;

export const STATE_CHOICES: readonly StateChoice[] = [DECISION_STATES.open, ALL_STATES, DECISION_STATES.answered, DECISION_STATES.approved, DECISION_STATES.rejected, DECISION_STATES.followUp, DECISION_STATES.later, DECISION_STATES.ignored];

/** Whose decisions the list shows: everybody's, a person's own, or those an agent made. */
export const MAKERS = ["", DECIDED_BY.person, DECIDED_BY.agent] as const;

/** What the list can be grouped by; none is one list. */
export const GROUPS = ["none", "project", "shift", "state"] as const;
export type Group = (typeof GROUPS)[number];

export const ORDERS = ["asc", "desc"] as const;
export type Order = (typeof ORDERS)[number];

/** What the list can be sorted by. The page sorts the decisions of every project together. */
export const SORTS = [...DECISION_SORTS, "priority", "project", "item", "answer", "by"] as const;
export type Sort = (typeof SORTS)[number];

/** What starts with its newest; everything else starts with its first, the most urgent for the priority. */
const NEWEST_FIRST: ReadonlySet<Sort> = new Set(["parked", "answered"]);
const firstOrder = (sort: Sort): Order => (NEWEST_FIRST.has(sort) ? "desc" : "asc");

/** How the list is drawn. */
export const VIEWS = ["cards", "table"] as const;
export type View = (typeof VIEWS)[number];

/** The page's choices, each kept in its address under the name here. */
export const FILTER_PARAMS = {
  state: "state",
  words: "q",
  project: "project",
  shift: "shift",
  item: "item",
  by: "by",
  decidedBy: "decided",
  priorities: "priority",
  tags: "tags",
  parkedFrom: "parkedFrom",
  parkedTo: "parkedTo",
  answeredFrom: "answeredFrom",
  answeredTo: "answeredTo",
  sort: "sort",
  order: "order",
  group: "group",
  view: "view",
} as const;

/** The name the shift had in an address before; a saved one is read, and the next choice writes it under its own name. */
const FORMER_SHIFT_PARAM = "run";

export interface DecisionFilters {
  readonly state: StateChoice;
  readonly words: string;
  readonly project: string;
  readonly shift: string;
  readonly item: string;
  readonly by: string;
  /** The person's own decisions, or those an agent made; empty for both. */
  readonly decidedBy: DecidedBy | "";
  /** The priorities and the tags asked for, as keys between commas; the mark for "not set" among them. */
  readonly priorities: string;
  readonly tags: string;
  readonly parkedFrom: string;
  readonly parkedTo: string;
  readonly answeredFrom: string;
  readonly answeredTo: string;
  readonly sort: Sort;
  readonly order: Order;
  readonly group: Group;
  readonly view: View;
}

/** What the page shows before a person chooses: the open decisions, newest first, in one list. */
export const DEFAULT_FILTERS: DecisionFilters = {
  state: DECISION_STATES.open,
  words: "",
  project: "",
  shift: "",
  item: "",
  by: "",
  decidedBy: "",
  priorities: "",
  tags: "",
  parkedFrom: "",
  parkedTo: "",
  answeredFrom: "",
  answeredTo: "",
  sort: "parked",
  order: "desc",
  group: "none",
  view: "cards",
};

/** A shift belongs to a project and an item to a shift, so letting go of one, or choosing another, lets go of the narrower ones. */
export const WIDER = {
  project: { project: "", shift: "", item: "" },
  shift: { shift: "", item: "" },
  item: { item: "" },
} as const satisfies Record<string, Partial<DecisionFilters>>;

/** The choices that shape the list and leave nothing out of it, which Clear keeps. */
const SHAPES: ReadonlySet<string> = new Set([FILTER_PARAMS.sort, FILTER_PARAMS.order, FILTER_PARAMS.group, FILTER_PARAMS.view]);

const oneOf = <T extends string>(choices: readonly T[], value: string | null, fallback: T): T => choices.find((choice) => choice === value) ?? fallback;

const sortIn = (params: URLSearchParams): Sort => oneOf(SORTS, params.get(FILTER_PARAMS.sort), DEFAULT_FILTERS.sort);

const read = (params: URLSearchParams): DecisionFilters => {
  const text = (name: keyof typeof FILTER_PARAMS): string => params.get(FILTER_PARAMS[name]) ?? "";
  const sort = sortIn(params);
  return {
    state: oneOf(STATE_CHOICES, params.get(FILTER_PARAMS.state), DEFAULT_FILTERS.state),
    words: text("words"),
    project: text("project"),
    shift: params.get(FILTER_PARAMS.shift) ?? params.get(FORMER_SHIFT_PARAM) ?? "",
    item: text("item"),
    by: text("by"),
    decidedBy: oneOf(MAKERS, params.get(FILTER_PARAMS.decidedBy), DEFAULT_FILTERS.decidedBy),
    priorities: text("priorities"),
    tags: text("tags"),
    parkedFrom: text("parkedFrom"),
    parkedTo: text("parkedTo"),
    answeredFrom: text("answeredFrom"),
    answeredTo: text("answeredTo"),
    sort,
    order: oneOf(ORDERS, params.get(FILTER_PARAMS.order), firstOrder(sort)),
    group: oneOf(GROUPS, params.get(FILTER_PARAMS.group), DEFAULT_FILTERS.group),
    view: oneOf(VIEWS, params.get(FILTER_PARAMS.view), DEFAULT_FILTERS.view),
  };
};

/**
 * The page's filters, read from its address and written back to it, so a link opens the same view
 * and Back undoes a choice. A choice equal to the default leaves the address, and something new to sort
 * by starts in its own order unless one comes with it. Clear lets go of every
 * filter and of the words, the state the page starts with among them, so every decision shows.
 */
export const useDecisionFilters = (): { readonly filters: DecisionFilters; readonly set: (change: Partial<DecisionFilters>) => void; readonly clear: () => void } => {
  const [params, setParams] = useAddressParams();
  const key = params.toString();
  const filters = useMemo(() => read(new URLSearchParams(key)), [key]);
  const set = useCallback(
    (change: Partial<DecisionFilters>) => {
      setParams((current) => {
        const next = new URLSearchParams(current);
        const former = next.get(FORMER_SHIFT_PARAM);
        if (former !== null) {
          next.delete(FORMER_SHIFT_PARAM);
          next.set(FILTER_PARAMS.shift, former);
        }
        for (const [name, value] of Object.entries(change) as [keyof DecisionFilters, string][]) {
          if (name !== "order" && value === DEFAULT_FILTERS[name]) next.delete(FILTER_PARAMS[name]);
          else next.set(FILTER_PARAMS[name], value);
        }
        if (change.sort !== undefined && change.order === undefined) next.delete(FILTER_PARAMS.order);
        if (next.get(FILTER_PARAMS.order) === firstOrder(sortIn(next))) next.delete(FILTER_PARAMS.order);
        return next;
      });
    },
    [setParams],
  );
  const clear = useCallback(() => {
    setParams((current) => {
      const next = new URLSearchParams(current);
      for (const name of [...Object.values(FILTER_PARAMS), FORMER_SHIFT_PARAM]) if (!SHAPES.has(name)) next.delete(name);
      next.set(FILTER_PARAMS.state, ALL_STATES);
      return next;
    });
  }, [setParams]);
  return { filters, set, clear };
};

/** Whether words, or a filter other than the state, leave decisions out of the state shown. */
export const leavesSomeOut = (filters: DecisionFilters): boolean =>
  [filters.words, filters.project, filters.shift, filters.item, filters.by, filters.decidedBy, filters.priorities, filters.tags, filters.parkedFrom, filters.parkedTo, filters.answeredFrom, filters.answeredTo].some((value) => value !== "");

/** The decisions request the filters ask one project for: real decisions only, notices are read apart. The page sorts the answers. */
export const decisionQuery = (filters: DecisionFilters): string => {
  const query = new URLSearchParams({ [DECISION_QUERY.kind]: "decision" });
  if (filters.state !== ALL_STATES) query.set(DECISION_QUERY.state, filters.state);
  for (const name of ["shift", "item", "by", "decidedBy", "parkedFrom", "parkedTo", "answeredFrom", "answeredTo", "words"] as const) {
    if (filters[name] !== "") query.set(DECISION_QUERY[name], filters[name]);
  }
  return query.toString();
};
