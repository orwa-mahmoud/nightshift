import type { RetentionPolicy } from "@contracts/health";
import { NAMESPACES } from "@core/constants";
import { useFormat } from "@shared/format";
import { useTranslation } from "react-i18next";

type Limit = "maxAgeDays" | "maxBytes" | "maxCount";

/** One limit that expires an item, read out of a candidate's `rule`. */
export interface RulePart {
  /** The policy's name, as the preview gives it. */
  readonly policy: string;
  readonly limit: Limit;
  readonly value: number;
}

/** The two settings that are a number of days on their own, apart from the list of policies. */
const DAY_SETTINGS = ["archiveDays", "runtimeLogDays"] as const;
const isDaySetting = (name: string): name is (typeof DAY_SETTINGS)[number] => (DAY_SETTINGS as readonly string[]).includes(name);

const LISTED = /^policies\[(\d+)\]$/;
const DAYS = /^(\w+)=(\d+)$/;
const LIMITED = /^(policies\[\d+\])\.(maxAgeDays|maxBytes|maxCount)=(\d+)$/;

const partOf = (written: string): RulePart | null => {
  const [, setting, days] = DAYS.exec(written) ?? [];
  if (setting !== undefined && isDaySetting(setting)) return { policy: setting, limit: "maxAgeDays", value: Number(days) };
  const [, policy, limit, value] = LIMITED.exec(written) ?? [];
  return policy === undefined || limit === undefined ? null : { policy, limit: limit as Limit, value: Number(value) };
};

/** The limits a candidate's `rule` names, `archiveDays=30, policies[0].maxCount=3`; null when one of them is not known. */
export const rulePartsOf = (rule: string): readonly RulePart[] | null => {
  const parts = rule.split(", ").map(partOf);
  return parts.every((part) => part !== null) ? parts : null;
};

/** Words what the retention policies are called and which limit an item is past. */
export const useRetentionWords = () => {
  const { t } = useTranslation(NAMESPACES.health);
  const format = useFormat();
  /** A policy by what it is in the settings: one of the two settings in days, or its place in the list. */
  const policyName = (name: RetentionPolicy["name"]): string => {
    if (isDaySetting(name)) return t(`retention.policy.${name}`);
    const index = LISTED.exec(name)?.[1];
    return index === undefined ? name : t("retention.policy.listed", { number: format.number(Number(index) + 1) });
  };
  const limitText = ({ limit, value }: RulePart): string => {
    if (limit === "maxAgeDays") return t("retention.past.age", { limit: t("retention.days", { count: value }) });
    return t("retention.past.newest", { limit: limit === "maxBytes" ? format.bytes(value) : format.number(value) });
  };
  return { policyName, ruleText: (part: RulePart): string => t("retention.byRule", { policy: policyName(part.policy), limit: limitText(part) }) };
};
