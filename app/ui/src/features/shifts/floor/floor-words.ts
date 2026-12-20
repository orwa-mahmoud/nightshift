import { NAMESPACES } from "@core/constants";
import { formatDuration } from "@core/format";
import { MINUTE_MS } from "@core/time";
import { useMemo } from "react";
import { useTranslation } from "react-i18next";
import { energyWords } from "./scene/energy-words";
import type { SceneWords } from "./scene/shows";

/** The windows of an allowance that have a word of their own. */
const WINDOWS = ["five-hour", "weekly", "monthly", "unspecified"] as const;
const isNamed = (window: string): window is (typeof WINDOWS)[number] => (WINDOWS as readonly string[]).includes(window);
const MINUTES = /^(\d+)-minutes$/;

/** The words of the scenes at the desks and of the allowances, the same on the boards and in the lists. */
export const useSceneWords = (): SceneWords => {
  const { t, i18n } = useTranslation(NAMESPACES.shifts);
  const { t: tAgents } = useTranslation(NAMESPACES.agents);
  const { language } = i18n;
  return useMemo(() => {
    const windowName = (window: string): string => {
      if (isNamed(window)) return t(`floor.energy.windows.${window}`);
      const minutes = MINUTES.exec(window)?.[1];
      return minutes === undefined ? window : formatDuration(language, Number(minutes) * MINUTE_MS);
    };
    return {
      energy: energyWords(t, language),
      judge: (number) => t("floor.roles.judge", { lane: number }),
      ballot: (status) => t(`floor.competition.standing.${status}`),
      say: ({ fact, values }) => t(`floor.competition.${fact}`, values),
      allowance: (host, number) => [tAgents(`hosts.${host}`, { defaultValue: host }), number === null ? "" : String(number)].join(" ").trim(),
      window: (limit, window) => (limit === "" ? windowName(window) : `${limit} · ${windowName(window)}`),
    };
  }, [t, tAgents, language]);
};
