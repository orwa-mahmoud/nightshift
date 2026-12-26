import type { ChatSessionSummary } from "@contracts/chat";
import type { SkillRef } from "@contracts/skills";
import { QUERY_KEYS } from "@core/constants";
import { setSessionSkills } from "@shared/chat/api";
import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";

interface Props {
  readonly sessionId: string | null;
  readonly session: ChatSessionSummary | null;
  /** Runs one request and shows its failure in the conversation. */
  readonly run: (work: () => Promise<unknown>) => Promise<boolean>;
}

/** The skills chosen for a conversation: as they are kept once it has started, and as the person picked them before that. */
export const useSessionSkills = ({ sessionId, session, run }: Props) => {
  const queryClient = useQueryClient();
  const [picked, setPicked] = useState<readonly SkillRef[]>([]);
  const onSkills = async (skills: readonly SkillRef[]): Promise<boolean> => {
    if (sessionId === null) {
      setPicked(skills);
      return true;
    }
    const kept = await run(() => setSessionSkills(sessionId, skills));
    await queryClient.invalidateQueries({ queryKey: QUERY_KEYS.chatSession(sessionId) });
    return kept;
  };
  return { skills: session?.skills ?? picked, onSkills };
};
