import { CHAT_PATHS } from "@contracts/chat";
import { sendJson } from "@shared/api/client";
import type { contextOf, windowFor } from "@shared/chat/context";
import { shareOf } from "@shared/chat/context";
import { ACTION_KINDS, NO_ARGUMENTS } from "@contracts/catalog";
import { useAction } from "@shared/catalog/context";
import { onSession } from "./on-session";

interface ContextInUse {
  readonly sessionId: string | null;
  readonly context: ReturnType<typeof contextOf>;
  readonly window: ReturnType<typeof windowFor>;
  readonly model: string | null;
  /** Whether its agent can compact it. */
  readonly canCompact: boolean;
}

/** What an agent can read of the room the open conversation has left, and do about it. */
export const useContextActions = ({ sessionId, context, window, model, canCompact }: ContextInUse): void => {
  useAction(
    () => ({
      descriptor: {
        key: "chat.context",
        kind: ACTION_KINDS.read,
        description: "How much room the open conversation has left: the tokens it holds in its model's window, the window and where its size comes from, the share in use, and the parts the agent reports. A figure nobody reported is null.",
        arguments: NO_ARGUMENTS,
      },
      isAvailable: () => sessionId !== null,
      run: () => ({ used: context.used, window: window?.tokens ?? null, windowSource: window?.source ?? null, share: shareOf(context.used, window), model, parts: context.parts, canCompact }),
    }),
    [sessionId, context, window?.tokens, window?.source, model, canCompact],
  );
  useAction(
    () => ({
      descriptor: {
        key: "chat.compact",
        kind: ACTION_KINDS.write,
        description: "Ask the open conversation's agent to compact it now: it sums up the conversation so far and carries on from the summary. Only where the agent has a way to.",
        arguments: NO_ARGUMENTS,
        ...onSession(sessionId),
      },
      isAvailable: () => sessionId !== null && canCompact,
      run: async () => {
        if (sessionId === null) throw new Error("no conversation is open");
        await sendJson<undefined>(CHAT_PATHS.compact(sessionId), "POST");
        return { asked: true };
      },
    }),
    [sessionId, canCompact],
  );
};
