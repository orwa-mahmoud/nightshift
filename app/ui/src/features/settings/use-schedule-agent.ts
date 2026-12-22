import { AGENT_PATHS, type AgentsOverview } from "@contracts/agents";
import { QUERY_KEYS } from "@core/constants";
import { sendJson } from "@shared/api/client";
import { useMutation, useQueryClient } from "@tanstack/react-query";

/** Saves what a schedule that names no agent runs on, a seat as its text; null leaves it to the first installed agent that can. */
export const useSaveScheduleAgent = () => {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (seat: string | null) => sendJson<AgentsOverview>(AGENT_PATHS.scheduleDefault, "PUT", { seat }),
    onSuccess: (saved) => { queryClient.setQueryData(QUERY_KEYS.agents, saved); },
  });
};
