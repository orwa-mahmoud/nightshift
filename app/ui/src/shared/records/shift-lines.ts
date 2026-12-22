import type { ShiftChecks, ShiftQuestions } from "@contracts/plans";
import { CHECK_TIMES } from "@contracts/plans";
import type { ShiftDetail } from "@contracts/shifts";
import { NAMESPACES } from "@core/constants";
import { useMemo } from "react";
import { useTranslation } from "react-i18next";

/** Whether the shift was asked to run no check, so work nothing checked is as it was meant to be. */
export const asksForNoChecks = ({ checking }: Pick<ShiftDetail, "checking">): boolean => checking?.checks.kind === CHECK_TIMES.never;

/** What each choice of how a shift works does, as one line; every screen that shows one says it alike. */
export const useShiftLines = () => {
  const { t } = useTranslation(NAMESPACES.plans);
  return useMemo(
    () => ({
      checks: (checks: ShiftChecks | null): string => {
        if (checks === null) return t("shift.checks.says.plan");
        if (checks.kind === CHECK_TIMES.items || checks.kind === CHECK_TIMES.minutes) return t(`shift.checks.says.${checks.kind}`, { number: checks.count ?? 0 });
        return t(`shift.checks.says.${checks.kind}`);
      },
      questions: (questions: ShiftQuestions): string => (questions.ask ? t(`shift.questions.says.${questions.onTimeout}`, { number: questions.minutes ?? 0 }) : t("shift.questions.says.go-on")),
      helpers: (atOnce: number, seats: readonly string[]): string => [atOnce === 0 ? t("team.builders.says.none") : t("team.builders.says.some", { number: atOnce }), ...seats].join(" "),
      hours: (hours: number): string => (hours === 0 ? t("shift.hours.says.none") : t("shift.hours.says.some", { number: hours })),
    }),
    [t],
  );
};
