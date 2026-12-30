import { ACTION_KINDS } from "@contracts/catalog";
import { type ChatSessionSummary, type SessionPurpose, CHAT_PATHS, SESSION_PURPOSES } from "@contracts/chat";
import { QUERY_KEYS } from "@core/constants";
import { getJson } from "@shared/api/client";
import { noneNamed, requiredTextArgument, textArgument, titled, objectSchema } from "@shared/catalog/arguments";
import { useAction } from "@shared/catalog/context";
import { type SessionsResponse, sendMessage, startSession } from "@shared/chat/api";
import { ASSISTANT, useChatPanel } from "@shared/chat/panel";
import { REPRESENTATIVE_KEYS } from "@shared/delegation/guidance";
import { useQueryClient } from "@tanstack/react-query";
import { useLocation } from "react-router";
import { PROJECT, useDispatchAllowed } from "./place";

/** One session as it is now, checked to belong to the project the call names. */
const sessionIn = async (projectId: string, sessionId: string): Promise<ChatSessionSummary> => {
  const { sessions } = await getJson<SessionsResponse>(CHAT_PATHS.sessions);
  const session = sessions.find((candidate) => candidate.id === sessionId);
  if (session === undefined) throw noneNamed("session", sessionId, sessions.filter((each) => (each.projectId ?? "") === projectId).map((each) => titled(each.id, each.title)));
  if ((session.projectId ?? "") !== projectId) throw new Error(`the session ${sessionId} belongs to ${session.projectId ?? "no project"}, not ${projectId === "" ? "no project" : projectId}`);
  return session;
};

/** The conversations a representative opens, writes in and starts. */
export const useConversations = (): void => {
  const { pathname } = useLocation();
  const allowed = useDispatchAllowed();
  const panel = useChatPanel();
  const queryClient = useQueryClient();

  useAction(
    () => ({
      descriptor: {
        key: REPRESENTATIVE_KEYS.conversation,
        kind: ACTION_KINDS.navigate,
        description: "Open a conversation in the assistant's panel: resume one by its session id, or start a new one for a project and purpose. An empty project is the assistant's own; an empty session starts a new one.",
        arguments: objectSchema(
          {
            projectId: PROJECT,
            sessionId: { type: "string", description: "The conversation to resume; empty for a new one." },
            purpose: { type: "string", enum: Object.values(SESSION_PURPOSES), description: "What a new conversation is for." },
          },
          ["projectId", "sessionId", "purpose"],
        ),
      },
      isAvailable: allowed,
      run: async (args) => {
        const projectId = textArgument(args.projectId);
        const sessionId = textArgument(args.sessionId);
        if (sessionId !== "") {
          await sessionIn(projectId, sessionId);
          panel.open({ sessionId });
          return;
        }
        const purpose = args.purpose as SessionPurpose;
        if (purpose !== SESSION_PURPOSES.assistant && projectId === "") throw new Error(`a ${purpose} conversation needs its project`);
        panel.open(projectId === "" ? { ...ASSISTANT } : { sessionId: null, purpose, projectId });
      },
    }),
    [pathname, panel.open],
  );

  useAction(
    () => ({
      descriptor: {
        key: REPRESENTATIVE_KEYS.relay,
        kind: ACTION_KINDS.write,
        description: "Relay the person's instruction to one selected session of a project, as a message it reads next.",
        arguments: objectSchema({ projectId: PROJECT, sessionId: { type: "string", description: "The session to relay to." }, text: { type: "string", description: "The instruction." } }, ["projectId", "sessionId", "text"]),
        projectArgument: "projectId",
      },
      isAvailable: allowed,
      run: async (args) => {
        const session = await sessionIn(textArgument(args.projectId), requiredTextArgument(args, "sessionId"));
        return sendMessage(session.id, requiredTextArgument(args, "text"));
      },
    }),
    [pathname],
  );

  useAction(
    () => ({
      descriptor: {
        key: REPRESENTATIVE_KEYS.prepare,
        kind: ACTION_KINDS.write,
        description: "Prepare a shift: start a plan conversation for a project on the agent named, and give it the person's instructions for the plan.",
        arguments: objectSchema(
          { projectId: PROJECT, host: { type: "string", description: "The agent that plans." }, instructions: { type: "string", description: "What the shift should do, in the person's words." } },
          ["projectId", "host", "instructions"],
        ),
        projectArgument: "projectId",
      },
      isAvailable: allowed,
      run: async (args) => {
        const session = await startSession({ host: requiredTextArgument(args, "host"), purpose: SESSION_PURPOSES.plan, projectId: requiredTextArgument(args, "projectId") });
        await sendMessage(session.id, requiredTextArgument(args, "instructions"));
        void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.chatSessions });
        return { sessionId: session.id };
      },
    }),
    [pathname],
  );
};
