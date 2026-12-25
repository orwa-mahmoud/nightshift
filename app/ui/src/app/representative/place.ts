import type { ArgumentSchema } from "@contracts/catalog";
import type { OnBehalf } from "@contracts/delegation";
import { type ShiftDetail, SHIFT_STATES } from "@contracts/shifts";
import { QUERY_KEYS } from "@core/constants";
import { useCatalog } from "@shared/catalog/context";
import { dispatchAllowed } from "@shared/delegation/guidance";
import { useQueryClient } from "@tanstack/react-query";
import { useCallback } from "react";
import { useLocation, useNavigate } from "react-router";
import { until } from "../FrameActions";
import { useBeside } from "../use-beside";

/** Which project and shift an action is for, worded the same in each. */
export const PROJECT = { type: "string", description: "The project it acts on, by id. Always named, so the project is never guessed." } as const;
export const SHIFT = { type: "string", description: "The shift, by id." } as const;

/** The arguments of an action, and those it cannot do without. */
export const schema = (properties: ArgumentSchema["properties"], required: readonly string[]): ArgumentSchema => ({ type: "object", properties, required, additionalProperties: false });

/** Whether a representative may start work from the page that is open. */
export const useDispatchAllowed = (): (() => boolean) => {
  const { pathname } = useLocation();
  const queryClient = useQueryClient();
  // Read when asked: the shift on the Floor may have ended since the page opened.
  return () => dispatchAllowed(pathname, (projectId, shiftId) => queryClient.getQueryData<ShiftDetail>(QUERY_KEYS.shift(projectId, shiftId))?.state === SHIFT_STATES.armed);
};

/** Opens a path of the app beside the conversation it was asked in, once its page, `pathname`, is there. */
export const useShowPage = (): ((path: string, pathname: string, onBehalf: OnBehalf) => Promise<void>) => {
  const catalog = useCatalog();
  const navigate = useNavigate();
  const beside = useBeside();
  return useCallback(async (path, pathname, onBehalf) => {
    beside(onBehalf);
    await navigate(path);
    await until(() => catalog.state().path === pathname, `the page ${path} did not open`);
  }, [beside, navigate, catalog]);
};
