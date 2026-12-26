import type { AgentInfo } from "@contracts/agents";
import type { ChatSessionSummary } from "@contracts/chat";
import type { SkillRef } from "@contracts/skills";
import { QUERY_KEYS } from "@core/constants";
import { setPlanMode, setSessionSkills } from "@shared/chat/api";
import { PLAIN_PLANNING, type Planning } from "@shared/planning/planning";
import { useQueryClient } from "@tanstack/react-query";
import { useMemo, useState } from "react";

interface Props {
  readonly sessionId: string | null;
  readonly session: ChatSessionSummary | null;
  /** The agent it runs on, or will start on; null while that is not known. */
  readonly agent: AgentInfo | null;
  /** Runs one request and shows its failure in the conversation. */
  readonly run: (work: () => Promise<unknown>) => Promise<boolean>;
}

/** How a conversation plans: as it is kept once it has started, and as the person chose for it before that. */
export const usePlanning = ({ sessionId, session, agent, run }: Props) => {
  const queryClient = useQueryClient();
  const [picked, setPicked] = useState<Planning>(PLAIN_PLANNING);
  // Picked for one agent, a plan mode does not go with the conversation to one that has none.
  const picksPlanMode = picked.planMode && agent?.capabilities.chatPlanMode === true;
  const planning = useMemo<Planning>(
    () => (session === null ? { planMode: picksPlanMode, skills: picked.skills } : { planMode: session.planMode, skills: session.skills }),
    [session, picksPlanMode, picked.skills],
  );
  const keep = async (id: string, work: () => Promise<unknown>): Promise<boolean> => {
    const kept = await run(work);
    await queryClient.invalidateQueries({ queryKey: QUERY_KEYS.chatSession(id) });
    return kept;
  };
  const onPlanMode = (on: boolean): void => {
    if (sessionId === null) setPicked((now) => ({ ...now, planMode: on }));
    else void keep(sessionId, () => setPlanMode(sessionId, on));
  };
  const onSkills = (skills: readonly SkillRef[]): Promise<boolean> => {
    if (sessionId !== null) return keep(sessionId, () => setSessionSkills(sessionId, skills));
    setPicked((now) => ({ ...now, skills }));
    return Promise.resolve(true);
  };
  return { planning, onPlanMode, onSkills };
};
