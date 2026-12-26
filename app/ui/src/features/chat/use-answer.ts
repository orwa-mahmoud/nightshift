import type { AnswerRequest, PermissionDecision } from "@contracts/chat";
import { QUERY_KEYS } from "@core/constants";
import { reportUnexplained, useFailureText } from "@shared/api/failure";
import { answerAsk } from "@shared/chat/api";
import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";

/** Answers one thing an agent waits on: the answer on its way, so a second press sends nothing twice, and why it did not go. */
export const useAnswer = (sessionId: string, requestId: string) => {
  const failure = useFailureText();
  const queryClient = useQueryClient();
  const [error, setError] = useState<string | null>(null);
  const [sent, setSent] = useState<PermissionDecision | null>(null);
  const send = (decision: PermissionDecision, said: Pick<AnswerRequest, "answers" | "message"> = {}) => {
    setError(null);
    setSent(decision);
    answerAsk(sessionId, { requestId, decision, ...said }).then(
      () => void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.chatSession(sessionId) }),
      (cause: unknown) => {
        reportUnexplained(cause, "chat.answer");
        setError(failure(cause));
        setSent(null);
      },
    );
  };
  return { send, sent, error };
};
