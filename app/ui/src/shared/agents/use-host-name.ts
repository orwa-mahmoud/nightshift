import { CONNECTION_IDS, CONNECTION_KINDS, seatOf, seatText } from "@contracts/agents";
import { NAMESPACES } from "@core/constants";
import { useCallback } from "react";
import { useTranslation } from "react-i18next";
import { useAgentsOverview } from "./use-agents";

/** Where a record says an agent ran. */
interface Ran {
  readonly host: string;
  /** Null or left out when the record names none. */
  readonly connection?: string | null | undefined;
}

/** Where an agent ran as one text, `host` or `host/connection`. */
export const placeOf = ({ host, connection }: Ran): string => seatText({ host, ...(connection == null ? {} : { connection }) });

/**
 * Where an agent ran, by the text `placeOf` gives, as a person reads it: the agent, and the account or
 * key it was on beside its own subscription. It asks no agent, so a page of records opens at once.
 */
export const useHostName = (): ((place: string) => string) => {
  const { t } = useTranslation(NAMESPACES.agents);
  const labels = useAgentsOverview().data?.labels;
  return useCallback((place) => {
    const { host = place, connection } = seatOf(place) ?? {};
    const title = t(`hosts.${host}`, { defaultValue: host });
    if (connection === undefined || connection === CONNECTION_IDS.signIn) return title;
    const kind = connection === CONNECTION_IDS.apiKey ? t(`connections.kind.${CONNECTION_KINDS.apiKey}`) : connection;
    return `${title} · ${labels?.[place] ?? kind}`;
  }, [t, labels]);
};
