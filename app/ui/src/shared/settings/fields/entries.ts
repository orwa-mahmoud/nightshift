import type { RuleSetting, RuleSettingField } from "@contracts/plans";
import { textIn } from "./field";

/** One row or one named entry of a block; a row has no name. */
export interface Entry {
  readonly name: string | null;
  readonly value: unknown;
}

/** What was typed in a field as the entry keeps it; null for a field left empty. */
const heldOf = (typed: string, kind: RuleSettingField["kind"]): string | number | null => {
  if (typed === "") return null;
  return kind === "number" ? Number(typed) : typed;
};

const isBlock = (value: unknown): value is Readonly<Record<string, unknown>> => typeof value === "object" && value !== null && !Array.isArray(value);

/** The rows or the named entries a setting holds. */
export const entriesIn = ({ kind, value }: Pick<RuleSetting, "kind" | "value">): readonly Entry[] => {
  if (kind === "rows") return Array.isArray(value) ? value.map((row: unknown) => ({ name: null, value: row })) : [];
  return isBlock(value) ? Object.entries(value).map(([name, entry]) => ({ name, value: entry })) : [];
};

/** The rows or the named entries as the setting keeps them. */
export const blockOf = (kind: RuleSetting["kind"], entries: readonly Entry[]): unknown =>
  kind === "rows" ? entries.map((entry) => entry.value) : Object.fromEntries(entries.map((entry) => [entry.name ?? "", entry.value]));

/** What an entry holds in the field `name`, whose dots lead into its blocks; empty for one it does not have. */
export const fieldIn = (entry: unknown, name: string): string =>
  textIn(name.split(".").reduce<unknown>((block, part) => (isBlock(block) ? block[part] : undefined), entry));

/** `block` with `value` at `path`, making the blocks on the way. */
const withField = (block: Readonly<Record<string, unknown>>, [part = "", ...rest]: readonly string[], value: string | number): Readonly<Record<string, unknown>> => {
  if (rest.length === 0) return { ...block, [part]: value };
  const inner = block[part];
  return { ...block, [part]: withField(isBlock(inner) ? inner : {}, rest, value) };
};

/** The entry that what was typed in its fields makes: a field left empty is left out, and a block with it when none of its fields is filled. */
export const entryOf = (fields: readonly RuleSettingField[], typed: Readonly<Record<string, string>>): unknown =>
  fields.reduce<Readonly<Record<string, unknown>>>((entry, { name, kind }) => {
    const held = heldOf(typed[name]?.trim() ?? "", kind);
    return held === null ? entry : withField(entry, name.split("."), held);
  }, {});
