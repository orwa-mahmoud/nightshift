import type { AnswerRequest, ChangeSessionRequest, ChatHost, ChatSessionSummary, SessionDetail, SessionPurpose } from "@contracts/chat";
import { CHAT_PATHS } from "@contracts/chat";
import { QUERY_KEYS } from "@core/constants";
import { getJson, sendJson } from "@shared/api/client";
import { useQuery } from "@tanstack/react-query";

export interface SessionsResponse {
  readonly hosts: readonly ChatHost[];
  readonly sessions: readonly ChatSessionSummary[];
}

export const useSessions = () => useQuery({ queryKey: QUERY_KEYS.chatSessions, queryFn: () => getJson<SessionsResponse>(CHAT_PATHS.sessions) });

export const useSessionDetail = (sessionId: string | null) =>
  useQuery({
    queryKey: QUERY_KEYS.chatSession(sessionId ?? ""),
    queryFn: () => getJson<SessionDetail>(CHAT_PATHS.session(sessionId ?? "")),
    enabled: sessionId !== null,
  });

export const startSession = (request: { host: ChatHost; purpose: SessionPurpose; projectId?: string; model?: string }) =>
  sendJson<ChatSessionSummary>(CHAT_PATHS.sessions, "POST", request);

export const sendMessage = (sessionId: string, text: string) => sendJson<undefined>(CHAT_PATHS.messages(sessionId), "POST", { text });

export const answerAsk = (sessionId: string, answer: AnswerRequest) => sendJson<undefined>(CHAT_PATHS.answers(sessionId), "POST", answer);

export const changeSession = (sessionId: string, change: ChangeSessionRequest) => sendJson<ChatSessionSummary>(CHAT_PATHS.session(sessionId), "PATCH", change);

export const stopSession = (sessionId: string) => sendJson<undefined>(CHAT_PATHS.stop(sessionId), "POST");
