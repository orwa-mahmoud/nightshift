import type { TFunction } from "i18next";
import type { NAMESPACES } from "@core/constants";
import { formatDuration, formatNumber } from "@core/format";
import { DAY_MS, MINUTE_MS } from "@core/time";

/** The words on the dispensers, in the reader's language. */
export interface EnergyWords {
  /** What is left, from 0 to 100, as a percentage. */
  readonly remaining: (percent: number) => string;
  readonly unknown: string;
  readonly stale: string;
  readonly limited: string;
  readonly resetsIn: (milliseconds: number) => string;
  /** The same wait as a clock shows it, with no words, where there is little room. */
  readonly resetClock: (milliseconds: number) => string;
  /** The announced reset time has passed and no reading has confirmed it. */
  readonly resetDue: string;
}

const HOUR_MS = 60 * MINUTE_MS;

/** The time left in whole minutes, never rounded down to none; by days once it is a day or more. */
const timeLeft = (language: string, milliseconds: number, unitDisplay: "short" | "narrow" = "short"): string => {
  const left = Math.ceil(milliseconds / MINUTE_MS) * MINUTE_MS;
  if (left < DAY_MS) return formatDuration(language, left, unitDisplay);
  const unit = (value: number, name: "day" | "hour") => formatNumber(language, Math.floor(value), { style: "unit", unit: name, unitDisplay });
  return `${unit(left / DAY_MS, "day")} ${unit((left % DAY_MS) / HOUR_MS, "hour")}`;
};

export const energyWords = (t: TFunction<typeof NAMESPACES.shifts>, language: string): EnergyWords => ({
  remaining: (percent) => formatNumber(language, percent / 100, { style: "percent", maximumFractionDigits: 0 }),
  unknown: t("floor.energy.unknown"),
  stale: t("floor.energy.stale"),
  limited: t("floor.energy.limited"),
  resetsIn: (milliseconds) => t("floor.energy.resetsIn", { time: timeLeft(language, milliseconds) }),
  resetClock: (milliseconds) => `↻ ${timeLeft(language, milliseconds, "narrow")}`,
  resetDue: t("floor.energy.resetDue"),
});
