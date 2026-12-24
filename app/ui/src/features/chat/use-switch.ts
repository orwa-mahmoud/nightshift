import type { ChangeSessionRequest, ChatSessionSummary, SessionPurpose } from "@contracts/chat";
import { QUERY_KEYS } from "@core/constants";
import { changeSession } from "@shared/chat/api";
import { switchCheck, windowFor } from "@shared/chat/context";
import { useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { destinationConnection, destinationModel } from "./session-choice";
import type { HeldSwitch } from "./SwitchOver";
import type { useSeat } from "./use-seat";
import { useSessionActions } from "./use-session-actions";

interface Props {
  readonly sessionId: string | null;
  readonly session: ChatSessionSummary | null;
  readonly purpose: SessionPurpose;
  readonly working: boolean;
  readonly on: ReturnType<typeof useSeat>;
  /** Runs one request, shows its failure in place, and says whether it went through. */
  readonly run: (work: () => Promise<unknown>) => Promise<boolean>;
}

/** Moving a conversation to another agent, account or model, held for the person when it is more than fits there. */
export const useSwitch = ({ sessionId, session, purpose, working, on, run }: Props) => {
  const queryClient = useQueryClient();
  const [held, setHeld] = useState<HeldSwitch | null>(null);
  const [startsFresh, setStartsFresh] = useState(false);

  /** Holds a move for the person to decide when the conversation is more than its destination's window; false when it can go ahead. */
  const holdsBack = (update: ChangeSessionRequest): boolean => {
    // Before a switch, only what is carried to the destination is weighed against its window.
    const moves = update.host !== undefined || update.connection !== undefined;
    if (!moves && update.model === undefined) return false;
    const toModel = destinationModel(update, moves, session);
    const check = switchCheck({ purpose, change: update, used: on.context.used, destinationWindow: windowFor(on.ownWindow(update.host ?? on.host, destinationConnection(update, session), toModel), null, toModel) });
    if (check.kind === "over") {
      setHeld({ update, carried: check.carried, window: check.window });
      return true;
    }
    setStartsFresh(check.kind === "fresh");
    return false;
  };

  /** Moves the conversation as asked. */
  const apply = (update: ChangeSessionRequest) => {
    if (sessionId === null) return;
    void run(() => changeSession(sessionId, update)).then((changed) => {
      if (changed) void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.chatSession(sessionId) });
    });
  };

  useSessionActions(session, working, async (update) => {
    if (sessionId === null) throw new Error("no conversation is open");
    if (holdsBack(update)) return false;
    await changeSession(sessionId, update);
    void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.chatSession(sessionId) });
    return true;
  });

  return {
    /** The move that waits for the person. */
    held,
    drop: () => { setHeld(null); },
    /** Moves it all the same. */
    goOn: (update: ChangeSessionRequest) => {
      setHeld(null);
      apply(update);
    },
    /** Whether the agent it moved to starts without what was said before. */
    startsFresh,
    dismissFresh: () => { setStartsFresh(false); },
    change: (update: ChangeSessionRequest) => {
      if (sessionId === null) on.choose(update);
      else if (!holdsBack(update)) apply(update);
    },
  };
};
