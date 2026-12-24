import { useShown } from "@shared/hooks/use-shown";
import { ACTION_KINDS } from "@contracts/catalog";
import { type RewindResponse, SESSION_PURPOSES, type SessionPurpose } from "@contracts/chat";
import { QUERY_KEYS } from "@core/constants";
import { requiredTextArgument, wholeNumberArgument } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { rewindSession } from "@shared/chat/api";
import { useQueryClient } from "@tanstack/react-query";
import { useCallback } from "react";
import { onSession } from "./on-session";

/** Whether a conversation can go on from an earlier message. A shift has one agent: its conversation is never rewound into a second one. */
export const canRewind = (sessionId: string | null, purpose: SessionPurpose): boolean => sessionId !== null && purpose !== SESSION_PURPOSES.shift;

/**
 * Carries a conversation on from one of the person's earlier messages, as a new conversation that
 * opens in its place, by hand or by an agent. Only the conversation goes back; the one rewound stays
 * in the list.
 */
export const useRewind = (sessionId: string | null, purpose: SessionPurpose, onStarted?: (sessionId: string) => void): ((seq: number, text: string) => Promise<RewindResponse>) => {
  const queryClient = useQueryClient();
  const isShown = useShown();
  const carryOn = useCallback(
    async (seq: number, text: string) => {
      if (sessionId === null) throw new Error("no conversation is open");
      const carried = await rewindSession(sessionId, { seq, text });
      void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.chatSessions });
      if (isShown()) onStarted?.(carried.session.id);
      return carried;
    },
    [sessionId, queryClient, isShown, onStarted],
  );
  useAction(
    () => ({
      descriptor: {
        key: "chat.rewind",
        kind: ACTION_KINDS.write,
        description:
          "Carry the open conversation on from one of the person's own earlier messages, with other words in its place, as a new conversation that opens here. Only the conversation goes back: files, commits and what tools did stay as they are, and the conversation rewound stays in the list. The answer says whether the agent forked its own conversation or was told the history.",
        arguments: {
          type: "object",
          properties: {
            seq: { type: "number", description: "The number, in the conversation, of the person's message to replace." },
            text: { type: "string", description: "The words to send in its place." },
          },
          required: ["seq", "text"],
          additionalProperties: false,
        },
        ...onSession(sessionId),
      },
      isAvailable: () => canRewind(sessionId, purpose),
      run: (args) => carryOn(wholeNumberArgument(args, "seq"), requiredTextArgument(args, "text")),
    }),
    [sessionId, purpose, carryOn],
  );
  return carryOn;
};
