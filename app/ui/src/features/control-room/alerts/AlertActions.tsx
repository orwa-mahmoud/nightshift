import { ALERT_KINDS, type AlertKind } from "@contracts/alerts";
import { ACTION_KINDS, NO_ARGUMENTS } from "@contracts/catalog";
import { QUERY_KEYS } from "@core/constants";
import { useAction } from "@shared/catalog/context";
import { useQueryClient } from "@tanstack/react-query";
import { bringBack, putAside } from "./api";

export const PUT_ASIDE_KEY = "control-room.put-alert-aside";
export const BRING_BACK_KEY = "control-room.show-alerts-again";

/** Putting an alert aside and showing it again, for the person's click and for an agent that asks. */
export const AlertActions = () => {
  const queryClient = useQueryClient();
  useAction(
    () => ({
      descriptor: {
        key: PUT_ASIDE_KEY,
        kind: ACTION_KINDS.preference,
        description: "Put an alert of the control room aside as it stands, for a number of days. It comes back sooner when it gets clearly worse. Nothing it is about is changed.",
        arguments: {
          type: "object",
          properties: {
            kind: { type: "string", enum: Object.values(ALERT_KINDS), description: "Which alert." },
            days: { type: "number", description: "For how many days, 1 or more." },
          },
          required: ["kind", "days"],
          additionalProperties: false,
        },
      },
      run: async ({ kind, days }) => {
        const after = await putAside({ kind: kind as AlertKind, days: Number(days) });
        queryClient.setQueryData(QUERY_KEYS.alerts, after);
        return after;
      },
    }),
    [queryClient],
  );
  useAction(
    () => ({
      descriptor: { key: BRING_BACK_KEY, kind: ACTION_KINDS.preference, description: "Show every alert of the control room again that was put aside.", arguments: NO_ARGUMENTS },
      run: async () => {
        const after = await bringBack();
        queryClient.setQueryData(QUERY_KEYS.alerts, after);
        return after;
      },
    }),
    [queryClient],
  );
  return null;
};
