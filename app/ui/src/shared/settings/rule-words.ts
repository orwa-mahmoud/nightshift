import type { RuleSetting } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { useTranslation } from "react-i18next";
import { SIGNED_SETTING, useActionName } from "../attestation/action-names";

/** The groups the settings are in, by what they are for, in the order a person needs them. */
export const RULE_GROUPS = ["shift", "questions", "place", "watch", "guards", "records", "archive", "agents", "catalogs"] as const;
export type RuleGroup = (typeof RULE_GROUPS)[number];

/** Which group each setting, or each block of them, is in: the longest name that opens the setting's own wins. */
const GROUP_OF: Readonly<Record<string, RuleGroup>> = {
  shift: "shift",
  baselineGates: "shift",
  "plan.profile": "shift",
  planWarnings: "shift",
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
  // What names the older places of a catalog's folders and template is read with the catalogs.
  "receipts.evidence.kindsPaths": "catalogs",
  "receipts.evidence.kindTemplatePath": "catalogs",
  edgeCases: "catalogs",
  gates: "catalogs",
  catalogs: "catalogs",
  receiptsAutoCommit: "records",
  takeOutSecrets: "records",
  useOwnSecretList: "records",
  alsoTakeOutSecrets: "records",
  neverTakeOutSecrets: "records",
  conversations: "records",
  handoff: "records",
  notifyCommand: "records",
  archive: "archive",
  shifts: "archive",
  retention: "archive",
  disk: "archive",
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
  return ANY_OTHER;
};

/** Where a hint names the project's records folder. */
const RECORDS = "{{records}}";

interface RuleWords {
  readonly name: string;
  readonly hint: string;
}

/**
 * What the settings, their fields and their choices are called, in the reader's language; null for a
 * setting or a field the app has no words for. `records` is what the project calls its records
 * folder: until it is known, a hint that names the folder is empty.
 */
export const useRuleWords = () => {
  const { t, i18n } = useTranslation(NAMESPACES.plans);
  const actionName = useActionName();
  const language = i18n.resolvedLanguage ?? i18n.language;
  // The names come from the rules schema, so their words are read as data.
  const read = (key: string): string | null => {
    const said: unknown = i18n.getResource(language, NAMESPACES.plans, `rules.${key}`);
    return typeof said === "string" ? said : null;
  };
  const wordsAt = (key: string): RuleWords | null => {
    const [name, hint] = [read(`${key}.name`), read(`${key}.hint`)];
    return name === null || hint === null ? null : { name, hint };
  };
  /** A setting's name and what it does. */
  const words = (name: string, records: string | undefined): RuleWords | null => {
    const said = wordsAt(`set.${name}`);
    if (said?.hint.includes(RECORDS) !== true) return said;
    return { ...said, hint: records === undefined ? "" : said.hint.replaceAll(RECORDS, () => records) };
  };
  /** What a field of a setting's rows or entries is called, and what it is for. */
  const field = (setting: string, name: string): RuleWords | null => wordsAt(`set.${setting}.fields.${name}`);
  /** What a choice is called: in the words of its own setting, else as every setting names it; a word nobody has words for stays as it is. */
  const choice = (value: string, setting: string): string =>
    setting === SIGNED_SETTING ? actionName(value) : (read(`set.${setting}.choices.${value}`) ?? read(`choices.${value}`) ?? value);
  /** What it means that a setting's list is empty, or that its seat names no agent. */
  const emptyOf = ({ name, path }: Pick<RuleSetting, "name" | "path">): string => read(`set.${name}.empty`) ?? t(path === "folder" ? "rules.list.noFolders" : "rules.list.empty");
  return { words, field, choice, emptyOf };
};
