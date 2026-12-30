import type { PlanRoles } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { useTranslation } from "react-i18next";

/** The most rounds of review, said in words; empty where nothing is limited or the plan's words cannot be read. */
export const useLimitWords = (): ((limits: PlanRoles["reviewRounds"]) => string) => {
  const { t } = useTranslation(NAMESPACES.plans);
  return (limits) => {
    if (limits === null || "unread" in limits) return "";
    const { soft, hard } = limits;
    return [...(soft === null ? [] : [t("reviewers.limits.softWords", { number: soft })]), ...(hard === null ? [] : [t("reviewers.limits.hardWords", { number: hard })])].join(" · ");
  };
};
