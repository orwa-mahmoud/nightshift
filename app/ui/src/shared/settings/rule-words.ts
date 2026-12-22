import { NAMESPACES } from "@core/constants";
import { useCallback } from "react";
import { useTranslation } from "react-i18next";

/** The groups the settings are in, by what they are for, in the order a person needs them. */
export const RULE_GROUPS = ["shift", "questions", "place", "watch", "guards", "records", "archive", "agents", "catalogs"] as const;
export type RuleGroup = (typeof RULE_GROUPS)[number];

/** Which group each setting, or each block of them, is in: the longest name that opens the setting's own wins. */
const GROUP_OF: Readonly<Record<string, RuleGroup>> = {
  shift: "shift",
  baselineGates: "shift",
  "plan.profile": "shift",
  askOwner: "questions",
  toolDeny: "questions",
  "shift.isolation": "place",
  "shift.prepare": "place",
  "shift.prepareBuilder": "place",
  "shift.teardown": "place",
  "shift.copyIn": "place",
  "shift.worktreeRoot": "place",
  "shift.autoRemoveMergedWorktrees": "place",
  watchMinutes: "watch",
  idleWindowMinutes: "watch",
  longUnitWarnMinutes: "watch",
  watchRetrySeconds: "watch",
  watchAgent: "watch",
  watchAfterUsageLimit: "watch",
  watchLimitMaxWaitHours: "watch",
  stallMax: "watch",
  stallWarnEvery: "watch",
  loopGuard: "watch",
  recovery: "watch",
  revivalPrompt: "watch",
  freshRevivalPrompt: "watch",
  clockOutMessage: "watch",
  clockOutReminderMode: "watch",
  clockOutReminder: "watch",
  clockOutReminderLimit: "watch",
  forbiddenCommands: "guards",
  neverCommitPatterns: "guards",
  expectedEmail: "guards",
  protectedDirs: "guards",
  elevation: "guards",
  planRoom: "guards",
  signing: "guards",
  receipts: "records",
  receiptsAutoCommit: "records",
  handoff: "records",
  notifyCommand: "records",
  archive: "archive",
  shifts: "archive",
  retention: "archive",
  agents: "agents",
  schedule: "agents",
};

/** A setting added after these words were written is still shown, with the ones about the shift itself. */
const ANY_OTHER: RuleGroup = "shift";

export const groupOf = (name: string): RuleGroup => {
  const parts = name.split(".");
  for (let length = parts.length; length > 0; length -= 1) {
    const group = GROUP_OF[parts.slice(0, length).join(".")];
    if (group !== undefined) return group;
  }
  // What names the older places of a catalog's folders and template is read with the catalogs.
  return ["catalogs", "edgeCases", "gates"].includes(parts[0] ?? "") ? "catalogs" : ANY_OTHER;
};

/** Where a hint names the project's records folder. */
const RECORDS = "{{records}}";

interface RuleWords {
  readonly name: string;
  readonly hint: string;
}

/**
 * A setting's name and what it does, and a choice's name, in the reader's language; null for one the app has no words for.
 * `records` is what the project calls its records folder: until it is known, a hint that names the folder is empty.
 */
export const useRuleWords = () => {
  const { i18n } = useTranslation(NAMESPACES.plans);
  const language = i18n.resolvedLanguage ?? i18n.language;
  // The names come from the rules schema, so their words are read as data.
  const read = useCallback((key: string): unknown => i18n.getResource(language, NAMESPACES.plans, key), [i18n, language]);
  const words = useCallback((name: string, records: string | undefined): RuleWords | null => {
    const [title, hint] = [read(`rules.set.${name}.name`), read(`rules.set.${name}.hint`)];
    if (typeof title !== "string" || typeof hint !== "string") return null;
    if (!hint.includes(RECORDS)) return { name: title, hint };
    return { name: title, hint: records === undefined ? "" : hint.replaceAll(RECORDS, () => records) };
  }, [read]);
  const choice = useCallback((value: string): string => {
    const said = read(`rules.choices.${value}`);
    return typeof said === "string" ? said : value;
  }, [read]);
  return { words, choice };
};
