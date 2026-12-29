import type { BudgetLimit, BudgetLimits } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { useFormat } from "@shared/format";
import { useTranslation } from "react-i18next";

/** What an item may use at most, in one line to read: where its agent is asked to wrap up, and where the item stops. */
export const useBudgetWords = (): ((limits: BudgetLimits) => string) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const format = useFormat();
  const limit = ({ seconds, tokens }: BudgetLimit): string =>
    [...(seconds === null ? [] : [format.exactDuration(seconds)]), ...(tokens === null ? [] : [t("item.budget.amount", { tokens: format.compact(tokens) })])].join(" / ");
  return ({ soft, hard }) => {
    const [wrapUp, stop] = [limit(soft), limit(hard)];
    return [...(wrapUp === "" ? [] : [t("item.budget.softWords", { limit: wrapUp })]), ...(stop === "" ? [] : [t("item.budget.hardWords", { limit: stop })])].join(" · ");
  };
};
