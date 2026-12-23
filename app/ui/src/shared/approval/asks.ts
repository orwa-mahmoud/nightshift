import type { HeldCall, HeldCallsResponse } from "@contracts/catalog";
import { APPROVAL_MODES } from "@contracts/catalog";
import type { AnswerAskRequest } from "@contracts/chat";
import { CHAT_PATHS } from "@contracts/chat";
import { QUERY_KEYS } from "@core/constants";
import { useQuery } from "@tanstack/react-query";
import { getJson, sendJson } from "../api/client";
import { PERSON_CLICK } from "../delegation/api";

/** What agents wait on the person for. */
const useAsks = () => useQuery({ queryKey: QUERY_KEYS.asks, queryFn: ({ signal }) => getJson<HeldCallsResponse>(CHAT_PATHS.catalogAsks, signal) });

const NONE: readonly HeldCall[] = [];

/** Whether a held call is asked about inside its conversation; a draft, and a call from outside the app, are not. */
const inConversation = (ask: HeldCall): boolean => ask.sessionId !== null && ask.mode === APPROVAL_MODES.approve;

/** The changes one conversation's agent waits for the person to answer, oldest first. */
export const useAsksOf = (sessionId: string | null): readonly HeldCall[] => {
  const asks = useAsks().data?.asks ?? NONE;
  return asks.filter((ask) => inConversation(ask) && ask.sessionId === sessionId);
};

/** The changes no conversation asks about: an outside agent's, and a representative's drafts. */
export const useOutsideAsks = (): readonly HeldCall[] => (useAsks().data?.asks ?? NONE).filter((ask) => !inConversation(ask));

/** The colour of the mark on a conversation whose agent waits for the person. */
export const WAITS_COLOR = "orange";

/** The conversations whose agent waits for the person, for a change or for what its host asks, the longest waiting first. */
export const useWaitingSessions = (): readonly string[] => {
  const { data } = useAsks();
  return [...new Set([...(data?.asks ?? NONE).flatMap((ask) => (inConversation(ask) && ask.sessionId !== null ? [ask.sessionId] : [])), ...(data?.sessions ?? [])])];
};

/** The person's own answer to a held call, with what it allows from now on; the screen that runs calls carries it out. */
export const answerHeld = (callId: string, answer: AnswerAskRequest) => sendJson<undefined>(CHAT_PATHS.catalogAsk(callId), "POST", answer, undefined, PERSON_CLICK);
