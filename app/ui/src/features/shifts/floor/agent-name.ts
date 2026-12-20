import { NAMESPACES } from "@core/constants";
import { useCallback } from "react";
import { useTranslation } from "react-i18next";
import type { Cast, Figure } from "./cast";
import { useFigureName } from "./departures";
import type { FloorWorker } from "./replay";

const turnAt = (cast: Cast, worker: Pick<FloorWorker, "id">, at: number) => cast.turns.findLast((each) => each.workerId === worker.id && each.from <= at);

/** The figure somebody at work is at a moment of the shift. */
export const figureAt = (cast: Cast, worker: Pick<FloorWorker, "id">, at: number): Figure | undefined => {
  const turn = turnAt(cast, worker, at);
  return cast.figures.find((each) => each.id === turn?.figureId);
};

/** The character, the model and the agent somebody at work is at a moment of the shift; null when the records do not say. */
export const useAgentName = (cast: Cast): ((worker: Pick<FloorWorker, "id">, at: number) => string | null) => {
  const { t: tAgents } = useTranslation(NAMESPACES.agents);
  const figureName = useFigureName();
  return useCallback((worker, at) => {
    const turn = turnAt(cast, worker, at);
    const figure = figureAt(cast, worker, at);
    if (figure === undefined || figure.host === "") return null;
    const host = tAgents(`hosts.${figure.host}`, { defaultValue: figure.host });
    const agent = figure.name === null ? host : `${figureName(figure)} · ${host}`;
    return turn?.character == null ? agent : `${turn.character.name} · ${agent}`;
  }, [cast, tAgents, figureName]);
};
