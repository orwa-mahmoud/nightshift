import { CHAT_PATHS, type MessageQueue, QUEUE_MODES, type QueueChange, type QueueResponse, type SessionDetail } from "@contracts/chat";
import { QUERY_KEYS } from "@core/constants";
import { getJson, sendJson } from "@shared/api/client";
import { sendMessage } from "@shared/chat/api";
import { useMutation, useQueryClient } from "@tanstack/react-query";

/** How a line sends its messages: all together when that is asked for, else one a turn. */
export const modeOf = (value: unknown): MessageQueue["mode"] => (value === QUEUE_MODES.together ? QUEUE_MODES.together : QUEUE_MODES.each);

export const changeQueue = (sessionId: string, change: QueueChange) => sendJson<QueueResponse>(CHAT_PATHS.queue(sessionId), "POST", change);

/** Sends one change to a session's line, and has every screen read the line again. A change made from an older view is refused. */
export const useQueueChange = (sessionId: string) => {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (change: QueueChange) => changeQueue(sessionId, change),
    onSettled: () => queryClient.invalidateQueries({ queryKey: QUERY_KEYS.chatSession(sessionId) }),
  });
};

/** Puts the message with this text, just added to the end of a session's line, at its front. */
const moveToFront = async (sessionId: string, text: string): Promise<void> => {
  const { queue } = await getJson<SessionDetail>(CHAT_PATHS.session(sessionId));
  const added = queue.messages.findLast((message) => message.text === text);
  if (added !== undefined && added.id !== queue.messages[0]?.id) await changeQueue(sessionId, { op: "move", id: added.id, to: 0, revision: queue.revision });
};

/** Sends words as a session's next message: at once while its agent is free, else at the front of its line. `onTaken` follows as soon as the words are in the conversation or its line. */
export const useSendNext = (sessionId: string) => {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async ({ words, onTaken }: Readonly<{ words: string; onTaken: () => void }>) => {
      const { queued } = await sendMessage(sessionId, words);
      onTaken();
      if (queued) await moveToFront(sessionId, words);
    },
    onSettled: () => queryClient.invalidateQueries({ queryKey: QUERY_KEYS.chatSession(sessionId) }),
  });
};
