import { useHostName } from "@shared/agents/use-host-name";
import { NAMESPACES } from "@core/constants";
import { formatDuration } from "@core/format";
import { MINUTE_MS } from "@core/time";
import { useMemo } from "react";
import { useTranslation } from "react-i18next";
import { minutesOf } from "./activity";
import { GIVEN } from "./scene/competition-state";
import { energyWords } from "./scene/energy-words";
import type { SceneWords } from "./scene/shows";

/** The windows of an allowance that have a word of their own. */
const WINDOWS = ["five-hour", "weekly", "monthly", "unspecified"] as const;
const isNamed = (window: string): window is (typeof WINDOWS)[number] => (WINDOWS as readonly string[]).includes(window);

/** The words of the scenes at the desks and of the allowances, the same on the boards and in the lists. */
export const useSceneWords = (): SceneWords => {
  const { t, i18n } = useTranslation(NAMESPACES.shifts);
  const hostName = useHostName();
  const { language } = i18n;
  return useMemo(() => {
    const windowName = (window: string): string => {
      if (isNamed(window)) return t(`floor.energy.windows.${window}`);
      const minutes = minutesOf(window);
      return minutes === null ? window : formatDuration(language, minutes * MINUTE_MS);
    };
    return {
      energy: energyWords(t, language),
      judge: (number) => t("floor.roles.judge", { lane: number }),
      ballot: (status, strategy) => t(`floor.competition.standing.${GIVEN[strategy]}.${status}`),
      say: ({ fact, values }) => t(`floor.competition.${fact}`, values),
      allowance: (place, number) => [hostName(place), number === null ? "" : String(number)].join(" ").trim(),
      window: (limit, window) => (limit === "" ? windowName(window) : `${limit} · ${windowName(window)}`),
    };
  }, [t, hostName, language]);
};
