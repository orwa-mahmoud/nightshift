import type { SharingChange, SharingChoice, SharingSetChoice, SharingState } from "@contracts/sharing";
import { FOLLOW_CATEGORY, SHARING_CHOICES } from "@contracts/sharing";

/** One choice a person made: a category or a path, and where it should live. */
export type SharingSetting = SharingChange["set"][number];

const CHOICES: readonly string[] = Object.values(SHARING_CHOICES);

const isChoice = (value: unknown): value is SharingChoice => typeof value === "string" && CHOICES.includes(value);

/** The categories a change may name. */
const categoriesOf = (state: SharingState): string[] => state.categories.map((category) => category.category);

/** Every path a category covers. */
const pathsOf = (state: SharingState): string[] => state.categories.flatMap((category) => category.paths.map((path) => path.path));

/** Everything a change may name: every category, then every path a category covers. */
export const targetsOf = (state: SharingState): string[] => [...categoriesOf(state), ...pathsOf(state)];

/** Where a category or path lives now, as `ns share` read it. */
export const currentChoice = (state: SharingState, target: string): SharingChoice | undefined => {
  for (const category of state.categories) {
    if (category.category === target) return category.choice;
    const path = category.paths.find((one) => one.path === target);
    if (path !== undefined) return path.choice;
  }
  return undefined;
};

/** What is set for a target now: a category's choice, a path's own choice, or a path that follows its category. */
const setNow = (state: SharingState, target: string): SharingSetChoice | undefined => {
  for (const category of state.categories) {
    if (category.category === target) return category.choice;
    const path = category.paths.find((one) => one.path === target);
    if (path !== undefined) return path.ownChoice ? path.choice : FOLLOW_CATEGORY;
  }
  return undefined;
};

/** The choice shown for a target: the person's unapplied one, else what is set now. */
export const shownChoice = (state: SharingState, draft: readonly SharingSetting[], target: string): SharingSetChoice | undefined =>
  draft.find((setting) => setting.target === target)?.choice ?? setNow(state, target);

/** The draft with one choice set; a choice back to what is set now leaves the draft. */
export const withChoice = (state: SharingState, draft: readonly SharingSetting[], target: string, choice: SharingSetChoice): SharingSetting[] => {
  const others = draft.filter((setting) => setting.target !== target);
  return setNow(state, target) === choice ? others : [...others, { target, choice }];
};

/** The paths kept personal now, which the room may promote. */
export const personalPaths = (state: SharingState): string[] =>
  state.categories.flatMap((category) => category.paths.filter((path) => path.choice === SHARING_CHOICES.personal).map((path) => path.path));

const isRecord = (value: unknown): value is Record<string, unknown> => typeof value === "object" && value !== null && !Array.isArray(value);

/** The choices an assistant's call carries, read loudly: each names a known category or path and a known choice. */
export const sharingSetArgument = (value: unknown, state: SharingState): SharingSetting[] => {
  const targets = targetsOf(state);
  const paths = pathsOf(state);
  if (!Array.isArray(value) || value.length === 0) throw new Error("set must be a non-empty list of { target, choice }");
  return value.map((entry: unknown, index) => {
    const name = `set[${String(index)}]`;
    if (!isRecord(entry)) throw new Error(`${name} must be { target, choice }`);
    const { target, choice } = entry;
    if (typeof target !== "string" || !targets.includes(target)) throw new Error(`${name}.target must be one of ${targets.join(", ")}`);
    if (choice === FOLLOW_CATEGORY) {
      if (!paths.includes(target)) throw new Error(`${name}.choice ${FOLLOW_CATEGORY} is for a path, not the category ${target}`);
      return { target, choice: FOLLOW_CATEGORY };
    }
    if (!isChoice(choice)) throw new Error(`${name}.choice must be one of ${[...CHOICES, FOLLOW_CATEGORY].join(", ")}`);
    return { target, choice };
  });
};

/** A list of known paths from an assistant's call. */
export const pathsArgument = (value: unknown, known: readonly string[]): string[] => {
  if (!Array.isArray(value) || value.length === 0) throw new Error("paths must be a non-empty list of text");
  return value.map((entry: unknown, index) => {
    if (typeof entry !== "string" || !known.includes(entry)) throw new Error(`paths[${String(index)}] must be one of ${known.join(", ")}`);
    return entry;
  });
};
