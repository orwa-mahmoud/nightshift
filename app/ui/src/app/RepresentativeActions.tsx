import type { ArgumentSchema } from "@contracts/catalog";
import { ACTION_KINDS, NO_ARGUMENTS } from "@contracts/catalog";
import type { ChatSessionSummary, SessionPurpose } from "@contracts/chat";
import { CHAT_PATHS, SESSION_PURPOSES } from "@contracts/chat";
import type { CouncilDetail, ParticipantRequest } from "@contracts/council";
import { COUNCIL_PATHS } from "@contracts/council";
import type { RunDetail } from "@contracts/runs";
import { QUERY_KEYS } from "@core/constants";
import { addParticipant, startCouncil } from "@features/plans/council/api";
import { startPlan } from "@features/plans/api";
import { stopRun } from "@features/runs/api";
import { getJson } from "@shared/api/client";
import { isRecord, requiredTextArgument, textArgument } from "@shared/catalog/arguments";
import { useAction, useCatalog } from "@shared/catalog/context";
import { type SessionsResponse, sendMessage, startSession } from "@shared/chat/api";
import { ASSISTANT, useChatPanel } from "@shared/chat/panel";
import { findDestinations } from "@shared/delegation/api";
import { dispatchAllowed, isAppPath, REPRESENTATIVE_KEYS } from "@shared/delegation/guidance";
import { runQuery } from "@shared/records/api";
import { useQueryClient } from "@tanstack/react-query";
import { useLocation, useNavigate } from "react-router";
import { until } from "./FrameActions";
import { useBeside } from "./use-beside";

const PROJECT = { type: "string", description: "The project it acts on, by id. Always named, so the project is never guessed." } as const;
const RUN = { type: "string", description: "The run, by id." } as const;

const schema = (properties: ArgumentSchema["properties"], required: readonly string[]): ArgumentSchema => ({ type: "object", properties, required, additionalProperties: false });

/** One session as it is now, checked to belong to the project the call names. */
const sessionIn = async (projectId: string, sessionId: string): Promise<ChatSessionSummary> => {
  const { sessions } = await getJson<SessionsResponse>(CHAT_PATHS.sessions);
  const session = sessions.find((candidate) => candidate.id === sessionId);
  if (session === undefined) throw new Error(`no session ${sessionId}`);
  if ((session.projectId ?? "") !== projectId) throw new Error(`the session ${sessionId} belongs to ${session.projectId ?? "no project"}, not ${projectId === "" ? "no project" : projectId}`);
  return session;
};

/** A participant as a convene or a join names it. */
const participantOf = (value: unknown, name: string): ParticipantRequest => {
  if (!isRecord(value) || typeof value.host !== "string" || value.host === "") throw new Error(`${name} must name its host`);
  const optional = (field: "model" | "label" | "character"): Partial<ParticipantRequest> => {
    const entry = value[field];
    if (entry === undefined) return {};
    if (typeof entry !== "string") throw new Error(`${name}.${field} must be text`);
    return { [field]: entry };
  };
  return { host: value.host, ...optional("model"), ...optional("label"), ...optional("character") };
};

const PARTICIPANT_FIELDS = {
  host: { type: "string", description: "The agent, as the agents discovery names it." },
  model: { type: "string", description: "Its model; left out, its default." },
  label: { type: "string", description: "What the person calls it." },
  character: { type: "string", description: "The character it acts as, by id." },
} as const;

/** What a run's progress is: how far it is, and what it is on. */
const progressOf = (run: RunDetail) => ({ runId: run.id, title: run.title, state: run.state, open: run.open, ticked: run.ticked, stopped: run.stopped, openItemId: run.openItemId });

/** What a run actually came to: its state and each item's, and each check's result, as the records say. */
const reportOf = (run: RunDetail) => ({
  ...progressOf(run),
  items: run.items.map((item) => ({ number: item.number, id: item.id, title: item.title, state: item.state })),
  checks: run.checks.map((check) => ({ command: check.command, itemId: check.itemId, result: check.result })),
});

/**
 * What a representative finds, guides and works with, on every page. Each names the project, run
 * and session it is for, and goes through the same catalog as a click, so the delegations decide an
 * agent's call when it would run. A replay dispatches nothing: there, only finding and guiding stay.
 */
export const RepresentativeActions = () => {
  const catalog = useCatalog();
  const navigate = useNavigate();
  const location = useLocation();
  const panel = useChatPanel();
  const beside = useBeside();
  const queryClient = useQueryClient();
  const allowed = dispatchAllowed(location.pathname);
  const readRun = (projectId: string, runId: string) => queryClient.query({ ...runQuery(projectId, runId), staleTime: 0 });

  useAction(
    () => ({
      descriptor: {
        key: REPRESENTATIVE_KEYS.find,
        kind: ACTION_KINDS.read,
        description: "Find the places a request in the person's words may mean: projects, runs, items, receipts, evidence, decisions, plans, sessions and councils, best first, each with its path and when it happened. Several mean the person picks.",
        arguments: schema({ request: { type: "string", description: "The request, in the person's words." } }, ["request"]),
      },
      run: (args) => findDestinations(requiredTextArgument(args, "request")),
    }),
    [],
  );

  useAction(
    () => ({
      descriptor: {
        key: REPRESENTATIVE_KEYS.go,
        kind: ACTION_KINDS.navigate,
        description: "Take this window to a path of the app, which opens and highlights what it names. With the revision from the last receipt, it is refused when the window moved since.",
        arguments: schema({ path: { type: "string", description: "The destination's path, from a find." } }, ["path"]),
      },
      run: async (args, _signal, onBehalf) => {
        const path = requiredTextArgument(args, "path");
        if (!isAppPath(path)) throw new Error(`${path} is not a path inside the app`);
        const pathname = new URL(path, window.location.origin).pathname;
        beside(onBehalf);
        await navigate(path);
        await until(() => catalog.state().path === pathname, `the page ${path} did not open`);
      },
    }),
    [navigate, catalog, beside],
  );

  useAction(
    () => ({
      descriptor: {
        key: REPRESENTATIVE_KEYS.conversation,
        kind: ACTION_KINDS.navigate,
        description: "Open a conversation in the assistant's panel: resume one by its session id, or start a new one for a project and purpose. An empty project is the assistant's own; an empty session starts a new one.",
        arguments: schema(
          {
            projectId: PROJECT,
            sessionId: { type: "string", description: "The conversation to resume; empty for a new one." },
            purpose: { type: "string", enum: Object.values(SESSION_PURPOSES), description: "What a new conversation is for." },
          },
          ["projectId", "sessionId", "purpose"],
        ),
      },
      isAvailable: () => allowed,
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
    [allowed, panel.open],
  );

  useAction(
    () => ({
      descriptor: {
        key: REPRESENTATIVE_KEYS.relay,
        kind: ACTION_KINDS.write,
        description: "Relay the person's instruction to one selected session of a project, as a message it reads next.",
        arguments: schema({ projectId: PROJECT, sessionId: { type: "string", description: "The session to relay to." }, text: { type: "string", description: "The instruction." } }, ["projectId", "sessionId", "text"]),
        projectArgument: "projectId",
      },
      isAvailable: () => allowed,
      run: async (args) => {
        const session = await sessionIn(textArgument(args.projectId), requiredTextArgument(args, "sessionId"));
        return sendMessage(session.id, requiredTextArgument(args, "text"));
      },
    }),
    [allowed],
  );

  useAction(
    () => ({
      descriptor: {
        key: REPRESENTATIVE_KEYS.convene,
        kind: ACTION_KINDS.write,
        description: "Convene a planning council on one waiting plan of a project, with the participants named.",
        arguments: NO_ARGUMENTS,
        jsonSchema: {
          type: "object",
          properties: {
            projectId: PROJECT,
            planKey: { type: "string", description: "The waiting plan, by key." },
            participants: { type: "array", items: { type: "object", properties: PARTICIPANT_FIELDS, required: ["host"], additionalProperties: false } },
          },
          required: ["projectId", "planKey", "participants"],
          additionalProperties: false,
        },
        projectArgument: "projectId",
      },
      isAvailable: () => allowed,
      run: async (args) => {
        const listed = args.participants;
        if (!Array.isArray(listed) || listed.length === 0) throw new Error("participants must name at least one participant");
        const participants = listed.map((entry, index) => participantOf(entry, `participants[${String(index)}]`));
        const result = await startCouncil({ projectId: requiredTextArgument(args, "projectId"), planKey: requiredTextArgument(args, "planKey"), participants });
        void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.everyCouncilList });
        return { councilId: result.council.id };
      },
    }),
    [allowed],
  );

  useAction(
    () => ({
      descriptor: {
        key: REPRESENTATIVE_KEYS.join,
        kind: ACTION_KINDS.write,
        description: "Join a project's council as one more participant.",
        arguments: schema(
          { projectId: PROJECT, councilId: { type: "string", description: "The council, by id." }, ...PARTICIPANT_FIELDS },
          ["projectId", "councilId", "host"],
        ),
        projectArgument: "projectId",
      },
      isAvailable: () => allowed,
      run: async (args) => {
        const councilId = requiredTextArgument(args, "councilId");
        const projectId = requiredTextArgument(args, "projectId");
        const detail = await getJson<CouncilDetail>(COUNCIL_PATHS.council(councilId));
        if (detail.council.projectId !== projectId) throw new Error(`the council ${councilId} belongs to ${detail.council.projectId}, not ${projectId}`);
        const result = await addParticipant(councilId, participantOf(args, "the participant"));
        void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.council(councilId) });
        return result;
      },
    }),
    [allowed],
  );

  useAction(
    () => ({
      descriptor: {
        key: REPRESENTATIVE_KEYS.prepare,
        kind: ACTION_KINDS.write,
        description: "Prepare a shift: start a plan conversation for a project on the agent named, and give it the person's instructions for the plan.",
        arguments: schema(
          { projectId: PROJECT, host: { type: "string", description: "The agent that plans." }, instructions: { type: "string", description: "What the shift should do, in the person's words." } },
          ["projectId", "host", "instructions"],
        ),
        projectArgument: "projectId",
      },
      isAvailable: () => allowed,
      run: async (args) => {
        const session = await startSession({ host: requiredTextArgument(args, "host"), purpose: SESSION_PURPOSES.plan, projectId: requiredTextArgument(args, "projectId") });
        await sendMessage(session.id, requiredTextArgument(args, "instructions"));
        void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.chatSessions });
        return { sessionId: session.id };
      },
    }),
    [allowed],
  );

  useAction(
    () => ({
      descriptor: {
        key: REPRESENTATIVE_KEYS.progress,
        kind: ACTION_KINDS.read,
        description: "How far one run of a project is: its state, items open, ticked and stopped, and the item it is on.",
        arguments: schema({ projectId: PROJECT, runId: RUN }, ["projectId", "runId"]),
        projectArgument: "projectId",
      },
      isAvailable: () => allowed,
      run: async (args) => progressOf(await readRun(requiredTextArgument(args, "projectId"), requiredTextArgument(args, "runId"))),
    }),
    [allowed],
  );

  useAction(
    () => ({
      descriptor: {
        key: REPRESENTATIVE_KEYS.startRun,
        kind: ACTION_KINDS.write,
        description: "Start a waiting plan of a project as a shift, on the branch and agent named, in the background. Answers with the run it began; report its actual result with the report action.",
        arguments: schema(
          {
            projectId: PROJECT,
            planKey: { type: "string", description: "The waiting plan, by key." },
            branch: { type: "string", description: "The branch the shift works on. Always named." },
            host: { type: "string", description: "The agent that coordinates." },
            model: { type: "string", description: "Its model; left out, its default." },
          },
          ["projectId", "planKey", "branch", "host"],
        ),
        projectArgument: "projectId",
      },
      isAvailable: () => allowed,
      run: async (args) => {
        const projectId = requiredTextArgument(args, "projectId");
        const model = textArgument(args.model);
        const seat = { host: requiredTextArgument(args, "host"), ...(model === "" ? {} : { model }) };
        const result = await startPlan(projectId, requiredTextArgument(args, "planKey"), { seat, branch: requiredTextArgument(args, "branch"), settings: null });
        void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.runs(projectId) });
        return result;
      },
    }),
    [allowed],
  );

  useAction(
    () => ({
      descriptor: {
        key: REPRESENTATIVE_KEYS.report,
        kind: ACTION_KINDS.read,
        description: "What one run of a project actually came to, read from its records: its state, each item's state and each check's result.",
        arguments: schema({ projectId: PROJECT, runId: RUN }, ["projectId", "runId"]),
        projectArgument: "projectId",
      },
      isAvailable: () => allowed,
      run: async (args) => reportOf(await readRun(requiredTextArgument(args, "projectId"), requiredTextArgument(args, "runId"))),
    }),
    [allowed],
  );

  useAction(
    () => ({
      descriptor: {
        key: REPRESENTATIVE_KEYS.stopRun,
        kind: ACTION_KINDS.destructive,
        description: "Issue a stop-work order to one run of a project; unfinished items stay open.",
        arguments: schema({ projectId: PROJECT, runId: RUN, reason: { type: "string", description: "Why, in one line; empty for none." } }, ["projectId", "runId"]),
        projectArgument: "projectId",
      },
      isAvailable: () => allowed,
      run: async (args) => {
        const projectId = requiredTextArgument(args, "projectId");
        const reason = textArgument(args.reason);
        const result = await stopRun(projectId, requiredTextArgument(args, "runId"), reason === "" ? null : reason);
        void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.runs(projectId) });
        return result;
      },
    }),
    [allowed],
  );

  return null;
};
