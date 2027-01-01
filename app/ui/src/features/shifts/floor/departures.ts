import { placeOf, useHostName } from "@shared/agents/use-host-name";
import type { ShiftDetail } from "@contracts/shifts";
import type { Night } from "../night";
import { NAMESPACES } from "@core/constants";
import { useCallback } from "react";
import { useTranslation } from "react-i18next";
import { type Cast, castOf, type Figure } from "./cast";
import { ownModelOf } from "../shift-insights";
import { floorAt } from "./replay";
import { type Departure, stageAt } from "./stage";

/** A figure by its model, else by its agent, with its number when several are alike. */
export const useFigureName = (): ((figure: Figure) => string) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const hostName = useHostName();
  return useCallback((figure) => {
    const agent = figure.name ?? (figure.host === "" ? t("modelNotRecorded") : hostName(placeOf(figure)));
    const name = figure.subagent ? t("floor.subagent", { name: agent }) : agent;
    return figure.twin === null ? name : `${name} · ${String(figure.twin)}`;
  }, [t, hostName]);
};

/** Who left an item, why, and who took it over, as a person reads it. */
export const useDepartureWords = (): ((departure: Departure, cast: Cast, number: number) => string) => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const nameOf = useFigureName();
  return useCallback((departure, cast, number) => {
    const named = (id: string | null) => {
      const figure = cast.figures.find((each) => each.id === id);
      return figure === undefined ? null : nameOf(figure);
    };
    const next = named(departure.takenBy);
    return [t(`floor.departed.${departure.reason}`, { who: named(departure.figureId) ?? "", number }), next === null ? t("floor.nobodyYet") : t("floor.tookOver", { who: next })].join(" ");
  }, [t, nameOf]);
};

/** Everyone who left an item of a shift before it was done, as its records stand now. */
export const departuresOf = (shift: Pick<ShiftDetail, "items" | "models">, timeline: Night): { readonly cast: Cast; readonly departures: readonly Departure[] } => {
  // Who left is told by agent, so no character is needed.
  const cast = castOf(timeline.events, timeline.seats.map((seat) => ({ ...seat, character: null })), ownModelOf(shift));
  const at = Number.MAX_SAFE_INTEGER;
  // A line about an item needs no number to tell an agent from another of its model.
  return { cast: { ...cast, figures: cast.figures.map((figure) => ({ ...figure, twin: null })) }, departures: stageAt(floorAt(shift.items, timeline.events, at, timeline.after), cast, at).departures };
};
