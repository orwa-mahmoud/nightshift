import { AGENT_PATHS, type AgentsOverview, type Seat, seatText } from "@contracts/agents";
import { QUERY_KEYS } from "@core/constants";
import { connectionOf, isOffered, isSetUp, useAgents } from "@shared/agents/use-agents";
import { sendJson } from "@shared/api/client";
import { takeAnswer } from "@shared/api/take-answer";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { useCallback, useEffect, useRef } from "react";

/** Saves what a schedule that names no agent runs on, a seat as its text; null leaves it to the first installed agent that can. */
export const useSaveScheduleAgent = () => {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (seat: string | null) => sendJson<AgentsOverview>(AGENT_PATHS.scheduleDefault, "PUT", { seat }),
    onSuccess: (saved) => { takeAnswer(queryClient, QUERY_KEYS.agents, saved); },
  });
};

/**
 * Refuses a seat whose agent is not installed or whose connection is not set up, with the ones that
 * are, which the Settings page offers. An agent that has not been read yet is the core's to check.
 */
export const useScheduleSeatCheck = (): ((seat: Seat) => void) => {
  const { agents } = useAgents();
  const latest = useRef(agents);
  useEffect(() => {
    latest.current = agents;
  });
  return useCallback((seat) => {
    const agent = latest.current.find((each) => each.host === seat.host);
    if (agent === undefined) return;
    const connection = connectionOf(agent, seat.connection);
    if (agent.installed && connection !== undefined && (seat.connection === undefined || isSetUp(connection))) return;
    const ready = latest.current.filter((each) => each.installed).flatMap((each) => each.connections.filter(isOffered).map((own) => seatText({ host: each.host, connection: own.id })));
    throw new Error(`${seatText({ host: seat.host, connection: seat.connection ?? "" })} is not installed or not set up; those that are: ${ready.join(", ")}`);
  }, []);
};
