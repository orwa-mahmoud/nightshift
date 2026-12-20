import type { ShiftChecks, ShiftQuestions } from "@contracts/plans";
import { CHECK_TIMES } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { useMemo } from "react";
import { useTranslation } from "react-i18next";

/** What each choice of how a shift works does, as one line; every screen that shows one says it alike. */
export const useShiftLines = () => {
  const { t } = useTranslation(NAMESPACES.plans);
  return useMemo(
    () => ({
      checks: (checks: ShiftChecks | null): string => {
        if (checks === null) return t("run.checks.says.plan");
        if (checks.kind === CHECK_TIMES.items || checks.kind === CHECK_TIMES.minutes) return t(`run.checks.says.${checks.kind}`, { number: checks.count ?? 0 });
        return t(`run.checks.says.${checks.kind}`);
      },
      questions: (questions: ShiftQuestions): string => (questions.ask ? t(`run.questions.says.${questions.onTimeout}`, { number: questions.minutes ?? 0 }) : t("run.questions.says.go-on")),
      helpers: (atOnce: number, seats: readonly string[]): string => [atOnce === 0 ? t("team.helpers.says.none") : t("team.helpers.says.some", { number: atOnce }), ...seats].join(" "),
      hours: (hours: number): string => (hours === 0 ? t("run.hours.says.none") : t("run.hours.says.some", { number: hours })),
    }),
    [t],
  );
};
