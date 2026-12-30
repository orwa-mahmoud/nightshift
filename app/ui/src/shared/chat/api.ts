import { ERROR_CODES } from "@contracts/api";
import type { ApprovalPolicy } from "@contracts/catalog";
import type {
  AnswerRequest,
  AskBeforeRequest,
  AttachRecordRequest,
  AttachmentsRefused,
  ChangeSessionRequest,
  ChatAttachment,
  ChatSessionSummary,
  MessageAccepted,
  RenameSessionRequest,
  RewindRequest,
  RewindResponse,
  SendMessageRequest,
  SessionDetail,
  SessionSkillsRequest,
  StartSessionRequest,
} from "@contracts/chat";
import { ATTACHMENT_NAME_PARAM, CHAT_PATHS } from "@contracts/chat";
import type { SkillRef } from "@contracts/skills";
import { QUERY_KEYS } from "@core/constants";
import { ApiError, getJson, sendJson } from "../api/client";
import { PERSON_CLICK } from "../delegation/api";
import { useQuery } from "@tanstack/react-query";

export interface SessionsResponse {
  readonly hosts: readonly string[];
  readonly sessions: readonly ChatSessionSummary[];
}

export const useSessions = () => useQuery({ queryKey: QUERY_KEYS.chatSessions, queryFn: ({ signal }) => getJson<SessionsResponse>(CHAT_PATHS.sessions, signal) });

/** A conversation as it was read, and when it was asked for: the answer holds everything the server had sent by then. */
export interface ReadSession extends SessionDetail {
  readonly askedAt: number;
}

export const useSessionDetail = (sessionId: string | null) =>
  useQuery({
    queryKey: QUERY_KEYS.chatSession(sessionId ?? ""),
    queryFn: async ({ signal }): Promise<ReadSession> => {
      const askedAt = performance.now();
      return { ...(await getJson<SessionDetail>(CHAT_PATHS.session(sessionId ?? ""), signal)), askedAt };
    },
    enabled: sessionId !== null,
  });

/** Starts a conversation; when it asks before a change is taken only as the person's own choice. */
export const startSession = (request: StartSessionRequest) =>
  sendJson<ChatSessionSummary>(CHAT_PATHS.sessions, "POST", request, undefined, request.askBefore === undefined ? undefined : PERSON_CLICK);

/** Changes when a conversation asks before a change, which only the person does. */
export const setAskBefore = (sessionId: string, askBefore: ApprovalPolicy) => sendJson<ChatSessionSummary>(CHAT_PATHS.session(sessionId), "PATCH", { askBefore } satisfies AskBeforeRequest, undefined, PERSON_CLICK);

/** Chooses the skills of a conversation, all of them. Its agent is told with the next message. */
export const setSessionSkills = (sessionId: string, skills: readonly SkillRef[]) =>
  sendJson<ChatSessionSummary>(CHAT_PATHS.session(sessionId), "PATCH", { skills: skills.map(({ source, key }) => ({ source, key })) } satisfies SessionSkillsRequest);

const messageOf = (text: string, attachments: readonly string[]): SendMessageRequest => (attachments.length === 0 ? { text } : { text, attachments });

/** Sends a message an action or an agent wrote, with what it carries, by attachment id. */
export const sendMessage = (sessionId: string, text: string, attachments: readonly string[] = []) =>
  sendJson<MessageAccepted>(CHAT_PATHS.messages(sessionId), "POST", messageOf(text, attachments));

/** Sends what the person typed, marked as theirs: only their own yes signs a decision as them. */
export const sendTyped = (sessionId: string, text: string, attachments: readonly string[] = []) =>
  sendJson<MessageAccepted>(CHAT_PATHS.messages(sessionId), "POST", messageOf(text, attachments), undefined, PERSON_CLICK);

/** The type a file with no type of its own is uploaded as. */
const UNKNOWN_FILE_TYPE = "application/octet-stream";

/** Uploads one file to a conversation as its own bytes, named as the person sees it. */
export const uploadAttachment = (sessionId: string, file: File) =>
  sendJson<ChatAttachment>(`${CHAT_PATHS.attachments(sessionId)}?${ATTACHMENT_NAME_PARAM}=${encodeURIComponent(file.name)}`, "POST", file, file.type === "" ? UNKNOWN_FILE_TYPE : file.type);

/** Attaches one of the project's records by its path inside the project; the record stays where it is. */
export const attachRecord = (sessionId: string, request: AttachRecordRequest) => sendJson<ChatAttachment>(CHAT_PATHS.attachments(sessionId), "POST", request);

/** Takes an attachment off before any message carries it. */
export const removeAttachment = (sessionId: string, attachmentId: string) => sendJson<undefined>(CHAT_PATHS.attachment(sessionId, attachmentId), "DELETE");

const isRefusedBody = (body: unknown): body is AttachmentsRefused =>
  typeof body === "object" && body !== null && "attachments" in body && Array.isArray(body.attachments);

/** The attachments a refused upload or message names, each as it stands; null for any other failure. */
export const refusedAttachments = (cause: unknown): readonly ChatAttachment[] | null =>
  cause instanceof ApiError && cause.code === ERROR_CODES.attachmentsRefused && isRefusedBody(cause.body) ? cause.body.attachments : null;

export const answerAsk = (sessionId: string, answer: AnswerRequest) => sendJson<undefined>(CHAT_PATHS.answers(sessionId), "POST", answer);

export const changeSession = (sessionId: string, change: ChangeSessionRequest) => sendJson<ChatSessionSummary>(CHAT_PATHS.session(sessionId), "PATCH", change);

export const renameSession = (sessionId: string, title: string) => sendJson<ChatSessionSummary>(CHAT_PATHS.session(sessionId), "PATCH", { title } satisfies RenameSessionRequest);

/** Deletes the app's copy of a conversation. */
export const deleteSession = (sessionId: string) => sendJson<undefined>(CHAT_PATHS.session(sessionId), "DELETE");

export const stopSession = (sessionId: string) => sendJson<undefined>(CHAT_PATHS.stop(sessionId), "POST");

/** Carries the conversation on from one of the person's earlier messages, as a conversation of its own. */
export const rewindSession = (sessionId: string, request: RewindRequest) => sendJson<RewindResponse>(CHAT_PATHS.rewind(sessionId), "POST", request);
