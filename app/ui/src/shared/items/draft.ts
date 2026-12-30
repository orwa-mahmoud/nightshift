import type { BudgetLimits, ItemEvidence, PlanItem, PlanItemParts } from "@contracts/plans";
import type { ShiftItem } from "@contracts/shifts";
import { sameValue } from "@core/lists";
import { plainTitle } from "./item-title";

/** What an item says, by the names of its parts, as its form holds it while it is written. */
export interface ItemDraft {
  readonly title: string;
  readonly what: string;
  readonly verify: string;
  readonly evidence: ItemEvidence;
  readonly touches: string;
  readonly budget: BudgetLimits;
  readonly receipt: string;
  readonly commit: string;
}

/** What an item's form reads of an item, of a plan or of a shift. */
export type EditableItem = Pick<PlanItem, "id" | "number" | "title" | "what" | "verify" | "shows" | "touches" | "budget" | "limits" | "receipt" | "commit" | "revision">;

/** An item of a shift as its form reads it; null for one whose text the core does not send. */
export const editableOf = ({ id, number, title, revision, what = null, verify = null, shows = null, touches = null, budget = null, limits = null, receipt = null, commit = null }: ShiftItem): EditableItem | null =>
  revision === undefined ? null : { id, number, title, revision, what, verify, shows, touches, budget, limits, receipt, commit };

/** The parts under an item's title. */
export type ItemPart = Exclude<keyof ItemDraft, "title">;

/** The parts beside what to build, in the order an item shows them. */
export const SIDE_PARTS = ["verify", "evidence", "touches", "budget", "receipt", "commit"] as const satisfies readonly ItemPart[];
export type SidePart = (typeof SIDE_PARTS)[number];

const NO_LIMIT = { seconds: null, tokens: null } as const;
const NO_EVIDENCE: ItemEvidence = { kinds: [], words: "" };
export const NO_BUDGET: BudgetLimits = { soft: NO_LIMIT, hard: NO_LIMIT };

const EMPTY: ItemDraft = { title: "", what: "", verify: "", evidence: NO_EVIDENCE, touches: "", budget: NO_BUDGET, receipt: "", commit: "" };

/** An item as its form holds it: the number its title opens with stays the plan's, and is left out. */
export const draftOf = (item: EditableItem | null): ItemDraft => (item === null ? EMPTY : {
  title: plainTitle(item.title),
  what: item.what ?? "",
  verify: item.verify ?? "",
  evidence: item.shows ?? NO_EVIDENCE,
  touches: item.touches ?? "",
  budget: item.limits === null || "unread" in item.limits ? NO_BUDGET : item.limits,
  receipt: item.receipt ?? "",
  commit: item.commit ?? "",
});

/** Whether a part says something. */
export const isSet = (draft: ItemDraft, part: keyof ItemDraft): boolean => !sameValue(draft[part], EMPTY[part]);

/** A part as an edit writes it: one that says nothing takes its line off. */
const written = (draft: ItemDraft, part: keyof ItemDraft): PlanItemParts => {
  if (part === "evidence") return { shows: isSet(draft, part) ? { kinds: draft.evidence.kinds, words: draft.evidence.words.trim() } : null };
  if (part === "budget") return { limits: isSet(draft, part) ? draft.budget : null };
  return { [part]: draft[part] };
};

const NAMES = ["title", "what", ...SIDE_PARTS] as const;

/** The parts that differ between two drafts. */
const changedParts = (before: ItemDraft, after: ItemDraft): readonly (keyof ItemDraft)[] => NAMES.filter((name) => !sameValue(before[name], after[name]));

export const sameDraft = (one: ItemDraft, other: ItemDraft): boolean => changedParts(one, other).length === 0;

/** What an edit writes to bring an item from what it says now to `draft`. */
export const changesTo = (now: ItemDraft, draft: ItemDraft): PlanItemParts => Object.assign({}, ...changedParts(now, draft).map((name) => written(draft, name))) as PlanItemParts;

/** `mine` with every part the person left alone as it stands now. */
export const keptMine = (from: ItemDraft, mine: ItemDraft, now: ItemDraft): ItemDraft => ({ ...now, ...Object.fromEntries(changedParts(from, mine).map((name) => [name, mine[name]])) });

/** Why a budget cannot be saved: a soft limit that is not below its hard one, in time or in tokens. */
export const budgetProblem = ({ soft, hard }: BudgetLimits): "seconds" | "tokens" | null =>
  (["seconds", "tokens"] as const).find((unit) => {
    const [wrapUp, stop] = [soft[unit], hard[unit]];
    return wrapUp !== null && stop !== null && wrapUp > stop;
  }) ?? null;
