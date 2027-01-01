import { ALERT_PATHS, type AlertKind, type AlertSessions, type AlertsResponse, type PutAsideRequest } from "@contracts/alerts";
import { QUERY_KEYS } from "@core/constants";
import { MINUTE_MS, SECOND_MS } from "@core/time";
import { getJson, getJsonIfKnown, sendJson } from "@shared/api/client";
import { useAlertSettings } from "@shared/settings/use-settings";
import { useQuery } from "@tanstack/react-query";

/** How often the open page asks what the person is told of, and any other page of the app. */
export const ALERTS_EVERY = { page: 10 * SECOND_MS, elsewhere: MINUTE_MS } as const;

/** What the person is told of their computer now; null from an older core. */
export const useAlerts = (every: number = ALERTS_EVERY.elsewhere) => {
  const { notify } = useAlertSettings();
  return useQuery({
    queryKey: QUERY_KEYS.alerts,
    queryFn: ({ signal }) => getJsonIfKnown<AlertsResponse>(ALERT_PATHS.now, signal),
    staleTime: every,
    refetchInterval: ({ state }) => (state.data === null ? false : every),
    // A page that is not in front is asked too once it may notify.
    refetchIntervalInBackground: notify,
  });
};

/** The sessions the alert `kind` is about; nothing is asked without one. */
export const useAlertSessions = (kind: AlertKind | null) =>
  useQuery({
    queryKey: QUERY_KEYS.alertSessions(kind),
    queryFn: ({ signal }) => getJson<AlertSessions>(`${ALERT_PATHS.sessions}?${new URLSearchParams({ kind: kind ?? "" }).toString()}`, signal),
    enabled: kind !== null,
    // What was chosen once stays chosen while the person looks at it.
    staleTime: Number.POSITIVE_INFINITY,
    gcTime: 0,
  });

export const putAside = (request: PutAsideRequest) => sendJson<AlertsResponse>(ALERT_PATHS.aside, "POST", request);
export const bringBack = () => sendJson<AlertsResponse>(ALERT_PATHS.back, "POST", {});
