import { ALERT_KINDS, type AlertKind, MEMORY_ALERTS } from "@contracts/alerts";
import { CONTROL_ROOM_PAGE_PATHS } from "@shared/control-room-paths";
import { useAddressParams } from "@shared/hooks/use-address-params";

/** How an address names the alert whose entries are shown. */
const ALERT_PARAM = "alert";

/** The kinds about some of the sessions, which the list of sessions shows alone and chosen. */
const SESSION_ALERTS: readonly AlertKind[] = [ALERT_KINDS.largeConversation, ALERT_KINDS.unusedConversations];
/** The kinds about something that runs, which the crew marks. */
const CREW_ALERTS: readonly AlertKind[] = MEMORY_ALERTS;

const named = (kind: AlertKind): string => `?${new URLSearchParams({ [ALERT_PARAM]: kind }).toString()}`;

/** The page with what the alert `kind` is about. One about the whole disk opens the list of sessions, the largest first. */
export const alertPath = (kind: AlertKind): string => {
  if (CREW_ALERTS.includes(kind)) return `${CONTROL_ROOM_PAGE_PATHS.all}${named(kind)}`;
  return `${CONTROL_ROOM_PAGE_PATHS.sessions}${SESSION_ALERTS.includes(kind) ? named(kind) : ""}`;
};

/** The alert among `kinds` the address names, with a way to show everything again. */
const useNamed = (kinds: readonly AlertKind[]) => {
  const [params, setParams] = useAddressParams();
  const asked = params.get(ALERT_PARAM);
  const clear = () => {
    setParams((now) => {
      const next = new URLSearchParams(now);
      next.delete(ALERT_PARAM);
      return next;
    }, { replace: true });
  };
  return { kind: kinds.find((kind) => kind === asked) ?? null, clear };
};

/** The alert whose sessions the list shows. */
export const useSessionAlert = () => useNamed(SESSION_ALERTS);
/** The alert whose agents or programs the crew marks. */
export const useCrewAlert = () => useNamed(CREW_ALERTS);
