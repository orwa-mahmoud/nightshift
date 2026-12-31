import type { AgentInfo, ConfirmModelRequest, Seat } from "@contracts/agents";
import { AGENT_PATHS, seatText } from "@contracts/agents";
import { QUERY_KEYS } from "@core/constants";
import { MINUTE_MS } from "@core/time";
import { useQueries, useQueryClient } from "@tanstack/react-query";
import { sendJson } from "../api/client";
import { useModelPreferences } from "../settings/use-settings";
import { CHOSEN_FLAGS, type ChosenFlag, flagOf } from "./model-choices";
import { useAgents } from "./use-agents";

/** How long an agent's second answer about a model stands, as long as the core keeps it. */
const ASKED_AGAIN_MS = 30 * MINUTE_MS;

/** A seat that names a model. */
interface ModelSeat extends Seat {
  readonly model: string;
}

/** What tells one question from another: who is asked, and for which model. */
const askedOf = ({ host, connection = "", model = "" }: Seat): string => seatText({ host, connection, model });

const hasModel = (seat: Seat): seat is ModelSeat => seat.model !== undefined && seat.model !== "";

/**
 * What needs saying about the model of each of `seats`, in their order; null for one in good standing.
 * An agent's list may be older than its account, so before a model is called gone its agent is asked
 * for it once more, and until it answers nothing is said.
 */
export const useSeatFlags = (seats: readonly (Seat | null | undefined)[]): readonly (ChosenFlag | null)[] => {
  const client = useQueryClient();
  const { agents } = useAgents();
  const preferences = useModelPreferences();
  const flags = seats.map((seat) => flagOf(agents, preferences, seat));
  const doubted = new Map(seats.flatMap((seat, at) => (seat != null && hasModel(seat) && flags[at] === CHOSEN_FLAGS.unreported ? [[askedOf(seat), seat] as const] : [])));
  const asked = useQueries({
    queries: [...doubted.values()].map(({ host, connection = "", model }) => ({
      queryKey: QUERY_KEYS.modelAskedAgain(host, connection, model),
      queryFn: async () => {
        const body: ConfirmModelRequest = { model, ...(connection === "" ? {} : { connection }) };
        client.setQueryData(QUERY_KEYS.agent(host), await sendJson<AgentInfo>(AGENT_PATHS.confirmModel(host), "POST", body));
        return true;
      },
      staleTime: ASKED_AGAIN_MS,
      retry: false,
    })),
  });
  const answered = new Set([...doubted.keys()].filter((_, at) => asked[at]?.isPending === false));
  return seats.map((seat, at) => {
    const flag = flags[at] ?? null;
    return flag !== CHOSEN_FLAGS.unreported || seat == null || answered.has(askedOf(seat)) ? flag : null;
  });
};
