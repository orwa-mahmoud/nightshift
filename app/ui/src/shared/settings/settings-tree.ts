import type { RuleSetting, RuleSettingNeed } from "@contracts/plans";
import type { SettingsPlace } from "./rules";

/** The names a catalog's folders and template had before the catalogs block: shown only where a rules file still uses one. */
const OLDER_NAMES = ["edgeCases.", "gates.", "receipts.evidence.kind"] as const;
export const isUnusedOlderName = ({ name, source }: RuleSetting): boolean => source === "built-in" && OLDER_NAMES.some((older) => name.startsWith(older));

/** A setting with the ones that count because of its choice. */
export interface Branch {
  readonly setting: RuleSetting;
  readonly under: readonly Branch[];
}

/** The settings of one place by name, and which one each stands under. */
export interface SettingsTree {
  readonly all: readonly RuleSetting[];
  readonly named: (name: string) => RuleSetting | undefined;
  /** The choice that makes a setting count, or the first one that would; undefined for one that counts by itself. */
  readonly needOf: (setting: RuleSetting) => RuleSettingNeed | undefined;
  /** The setting and every one above it, nearest first. */
  readonly chainOf: (setting: RuleSetting) => readonly RuleSetting[];
}

/** What stands for a kind of value nothing sets: off, or no words. */
const emptyOf = (value: unknown): unknown => {
  if (typeof value === "boolean") return false;
  return typeof value === "string" ? "" : null;
};

/** Whether a file writes the value that would stand anyway: nothing to mark, and nothing to go back to. */
export const standsAnyway = (value: unknown, otherwise: unknown): boolean => {
  if ((value ?? null) === null) return (otherwise ?? null) === null || otherwise === "";
  return JSON.stringify(value) === JSON.stringify(otherwise ?? emptyOf(value));
};

/** Whether the project's own settings change a setting from what Nightshift ships. */
export const isChangedByProject = ({ source, value, builtIn }: RuleSetting): boolean => source === "project" && !standsAnyway(value, builtIn);

/** The value a setting would have at a place that did not set it: the project's, or what ships. */
export const otherwiseOf = ({ project, builtIn }: RuleSetting, place: SettingsPlace["kind"]): unknown => (place === "project" ? builtIn : (project ?? builtIn));

/** Whether a place itself gives a setting a value that changes anything. */
export const isSetAt = (setting: RuleSetting, place: SettingsPlace["kind"]): boolean =>
  !standsAnyway(setting.value, otherwiseOf(setting, place)) && setting.source === (place === "project" ? "project" : "own");

/** One spelling for each value, so two that say the same compare equal. */
const spelled = (value: unknown): string => JSON.stringify(value ?? null);

export const settingsTree = (all: readonly RuleSetting[]): SettingsTree => {
  const byName = new Map(all.map((setting) => [setting.name, setting]));
  const isMet = ({ name, values, except }: RuleSettingNeed): boolean => {
    const stands = spelled(byName.get(name)?.value);
    return values.some((value) => spelled(value) === stands) !== except;
  };
  const needOf = ({ needs }: RuleSetting) => needs.find(isMet) ?? needs[0];
  const chainOf = (setting: RuleSetting): readonly RuleSetting[] => {
    const above = byName.get(needOf(setting)?.name ?? "");
    return above === undefined ? [setting] : [setting, ...chainOf(above)];
  };
  return { all, named: (name) => byName.get(name), needOf, chainOf };
};

/** The settings `isShown` takes, each under the one its choice belongs to, in their own order. */
export const branchesOf = (tree: SettingsTree, isShown: (setting: RuleSetting) => boolean): readonly Branch[] => {
  const shown = tree.all.filter(isShown);
  const names = new Set(shown.map((setting) => setting.name));
  const under = new Map<string, RuleSetting[]>();
  const roots: RuleSetting[] = [];
  for (const setting of shown) {
    const above = tree.needOf(setting)?.name;
    if (above === undefined || !names.has(above)) roots.push(setting);
    else under.set(above, [...(under.get(above) ?? []), setting]);
  }
  const grown = (setting: RuleSetting): Branch => ({ setting, under: (under.get(setting.name) ?? []).map(grown) });
  return roots.map(grown);
};
