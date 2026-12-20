import { API_PATHS } from "@contracts/api";
import type { ArgumentSchema } from "@contracts/catalog";
import { ACTION_KINDS, NO_ARGUMENTS } from "@contracts/catalog";
import type { ChatSessionSummary, SessionPurpose } from "@contracts/chat";
import { CHAT_PATHS, SESSION_PURPOSES } from "@contracts/chat";
import type { CouncilDetail, ParticipantRequest } from "@contracts/council";
import { COUNCIL_PATHS } from "@contracts/council";
import type { OnBehalf } from "@contracts/delegation";
import type { ProjectsResponse } from "@contracts/projects";
import { PROJECT_STATES } from "@contracts/projects";
import type { ShiftDetail, ShiftsResponse } from "@contracts/shifts";
import { SHIFT_PATHS, AGENT_ROLES, SHIFT_STATES } from "@contracts/shifts";
import type { TimelineEvent, TimelineResponse } from "@contracts/timeline";
import { TIMELINE_PATH } from "@contracts/timeline";
import { QUERY_KEYS } from "@core/constants";
import { addParticipant, startCouncil } from "@features/plans/council/api";
import { readPlan, readStartOptions, startPlan } from "@features/plans/api";
import { stopRun } from "@features/runs/api";
import { getJson } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { isRecord, requiredTextArgument, textArgument } from "@shared/catalog/arguments";
import { useAction, useCatalog } from "@shared/catalog/context";
import { type SessionsResponse, sendMessage, startSession } from "@shared/chat/api";
import { ASSISTANT, useChatPanel } from "@shared/chat/panel";
import { findDestinations } from "@shared/delegation/api";
import { dispatchAllowed, isAppPath, REPRESENTATIVE_KEYS, runOnPage, runPagePath } from "@shared/delegation/guidance";
import { runQuery } from "@shared/records/api";
import { useQueryClient } from "@tanstack/react-query";
import { useLocation, useNavigate } from "react-router";
import { until } from "./FrameActions";
import { progressOf, reportOf } from "./run-report";
import { useBeside } from "./use-beside";

/** The two ways a run is shown. */
const RUN_VIEWS = { list: "list", floor: "floor" } as const;

const PROJECT = { type: "string", description: "The project it acts on, by id. Always named, so the project is never guessed." } as const;
const RUN = { type: "string", description: "The shift, by id." } as const;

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

/** Every shift now at work, of one project or of them all. */
const liveRuns = async (projectId: string): Promise<readonly { readonly projectId: string; readonly project: string; readonly shiftId: string; readonly title: string }[]> => {
  const { projects } = await getJson<ProjectsResponse>(API_PATHS.projects);
  const asked = projects.filter((project) => project.state === PROJECT_STATES.ready && (projectId === "" || project.id === projectId));
  const runs = await Promise.all(asked.map(async (project) => (await getJson<ShiftsResponse>(fillPath(SHIFT_PATHS.shifts, { projectId: project.id }))).shifts.filter((run) => run.state === SHIFT_STATES.armed && run.role === AGENT_ROLES.coordinator).map((run) => ({ projectId: project.id, project: project.name, shiftId: run.id, title: run.title }))));
  return runs.flat();
};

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
  const readRun = (projectId: string, shiftId: string) => queryClient.query({ ...runQuery(projectId, shiftId), staleTime: 0 });
  const readEvents = async (projectId: string, shiftId: string) => (await getJson<TimelineResponse>(fillPath(TIMELINE_PATH, { projectId, shiftId }))).events;
  /** A run with its moments, as `told` says it. */
  const tellRun = async <T,>(args: Readonly<Record<string, unknown>>, told: (run: ShiftDetail, events: readonly TimelineEvent[]) => T): Promise<T> => {
    const [projectId, shiftId] = [requiredTextArgument(args, "projectId"), requiredTextArgument(args, "shiftId")];
    const [run, events] = await Promise.all([readRun(projectId, shiftId), readEvents(projectId, shiftId)]);
    return told(run, events);
  };
  // Read when asked: the run on the Floor may have ended since the page opened.
  const allowed = () => dispatchAllowed(location.pathname, (projectId, shiftId) => queryClient.getQueryData<ShiftDetail>(QUERY_KEYS.run(projectId, shiftId))?.state === SHIFT_STATES.armed);
  const show = async (path: string, onBehalf: OnBehalf) => {
    beside(onBehalf);
    await navigate(path);
    await until(() => catalog.state().path === path, `the page ${path} did not open`);
  };

  useAction(
    () => ({
      descriptor: {
        key: REPRESENTATIVE_KEYS.find,
        kind: ACTION_KINDS.read,
        description: "Find the places a request in the person's words may mean: projects, shifts, items, receipts, evidence, decisions, plans, sessions and councils, best first, each with its path and when it happened. Several mean the person picks.",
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
    [location.pathname, panel.open],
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
      isAvailable: allowed,
      run: async (args) => {
        const session = await sessionIn(textArgument(args.projectId), requiredTextArgument(args, "sessionId"));
        return sendMessage(session.id, requiredTextArgument(args, "text"));
      },
    }),
    [location.pathname],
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
      isAvailable: allowed,
      run: async (args) => {
        const listed = args.participants;
        if (!Array.isArray(listed) || listed.length === 0) throw new Error("participants must name at least one participant");
        const participants = listed.map((entry, index) => participantOf(entry, `participants[${String(index)}]`));
        const result = await startCouncil({ projectId: requiredTextArgument(args, "projectId"), planKey: requiredTextArgument(args, "planKey"), participants });
        void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.everyCouncilList });
        return { councilId: result.council.id };
      },
    }),
    [location.pathname],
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
      isAvailable: allowed,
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
    [location.pathname],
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
      isAvailable: allowed,
      run: async (args) => {
        const session = await startSession({ host: requiredTextArgument(args, "host"), purpose: SESSION_PURPOSES.plan, projectId: requiredTextArgument(args, "projectId") });
        await sendMessage(session.id, requiredTextArgument(args, "instructions"));
        void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.chatSessions });
        return { sessionId: session.id };
      },
    }),
    [location.pathname],
  );

  useAction(
    () => ({
      descriptor: {
        key: REPRESENTATIVE_KEYS.progress,
        kind: ACTION_KINDS.read,
        description: "How far one shift of a project is: its state, items open, ticked and stopped, the item it is on, and what each agent does now.",
        arguments: schema({ projectId: PROJECT, shiftId: RUN }, ["projectId", "shiftId"]),
        projectArgument: "projectId",
      },
      isAvailable: allowed,
      run: (args) => tellRun(args, progressOf),
    }),
    [location.pathname],
  );

  useAction(
    () => ({
      descriptor: {
        key: REPRESENTATIVE_KEYS.startShift,
        kind: ACTION_KINDS.write,
        description: "Start a waiting plan of a project as a shift, in the background, and take the person to the live shift. Left out, the agent is the plan's own, else the project's Coordinator, and the Coordinator names the branch, as branchInstruction says when given. Before it, offer to try an agent whose sign-in cannot be read. Answers with the shift it began and its Floor; report its actual result with the report action.",
        arguments: schema(
          {
            projectId: PROJECT,
            planKey: { type: "string", description: "The waiting plan, by key." },
            branch: { type: "string", description: "The branch to work on, used as written; left out, the Coordinator names it from the plan." },
            branchInstruction: { type: "string", description: "How the Coordinator should name the branch, in the person's words; only without branch." },
            host: { type: "string", description: "The agent that coordinates; left out, the plan's own." },
            model: { type: "string", description: "Its model; left out, its default." },
            trustFolder: { type: "boolean", description: "Only when the person said they trust the project's folder, after a start answered folder-untrusted: the agent may then run code there." },
          },
          ["projectId", "planKey"],
        ),
        projectArgument: "projectId",
      },
      isAvailable: allowed,
      run: async (args, _signal, onBehalf) => {
        const projectId = requiredTextArgument(args, "projectId");
        const planKey = requiredTextArgument(args, "planKey");
        const [{ plan }, options] = await Promise.all([readPlan(projectId, planKey), readStartOptions(projectId)]);
        if (options.planRoomOpen) throw new Error("the project's plan room is open, and no shift starts while it is; the person leaves it in the plan's Start window");
        const host = textArgument(args.host);
        const model = textArgument(args.model);
        const own = plan.team.coordinator ?? plan.roles.builder ?? options.coordinator;
        const seat = host === "" ? own : { host, ...(model === "" ? {} : { model }) };
        if (seat.host === "") throw new Error("neither the plan nor the project names an agent to start on; ask which one");
        const result = await startPlan(projectId, planKey, { seat, branch: textArgument(args.branch) || null, branchInstruction: textArgument(args.branchInstruction), settings: null, trustFolder: args.trustFolder === true });
        void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.runs(projectId) });
        await show(runPagePath(projectId, result.shiftId, false), onBehalf);
        return { ...result, link: runPagePath(projectId, result.shiftId, false), floor: runPagePath(projectId, result.shiftId, true), say: "The same work shows in 3D on the Floor; offer it." };
      },
    }),
    [location.pathname],
  );

  useAction(
    () => ({
      descriptor: {
        key: REPRESENTATIVE_KEYS.report,
        kind: ACTION_KINDS.read,
        description: "What one shift of a project actually came to, read from its records: its state, each item's state and who it is meant for, what each agent does or why it left, and each check's result.",
        arguments: schema({ projectId: PROJECT, shiftId: RUN }, ["projectId", "shiftId"]),
        projectArgument: "projectId",
      },
      isAvailable: allowed,
      run: (args) => tellRun(args, reportOf),
    }),
    [location.pathname],
  );

  useAction(
    () => ({
      descriptor: {
        key: REPRESENTATIVE_KEYS.stopShift,
        kind: ACTION_KINDS.destructive,
        description: "Issue a stop-work order to one shift of a project; unfinished items stay open. Answers with what the shift came to, read once it stopped.",
        arguments: schema({ projectId: PROJECT, shiftId: RUN, reason: { type: "string", description: "Why, in one line; empty for none." } }, ["projectId", "shiftId"]),
        projectArgument: "projectId",
      },
      isAvailable: allowed,
      run: async (args) => {
        const projectId = requiredTextArgument(args, "projectId");
        const reason = textArgument(args.reason);
        const result = await stopRun(projectId, requiredTextArgument(args, "shiftId"), reason === "" ? null : reason);
        void queryClient.invalidateQueries({ queryKey: QUERY_KEYS.runs(projectId) });
        return { ...result, ...(await tellRun(args, reportOf)) };
      },
    }),
    [location.pathname],
  );

  useAction(
    () => ({
      descriptor: {
        key: REPRESENTATIVE_KEYS.showShift,
        kind: ACTION_KINDS.navigate,
        description: "Show a shift as its list or on the Floor, the same work in 3D, from any page, when the person asks for either. Left out, the shift is the one on their page, else the only one live; with several live nothing moves and the answer lists them, so ask which one.",
        arguments: schema({ view: { type: "string", enum: Object.values(RUN_VIEWS), description: "list, or floor." }, projectId: { type: "string", description: "The shift's project, by id, when they named one." }, shiftId: RUN }, ["view"]),
      },
      run: async (args, _signal, onBehalf) => {
        const floor = args.view === RUN_VIEWS.floor;
        const shiftId = textArgument(args.shiftId);
        const projectId = textArgument(args.projectId);
        const here = runOnPage(location.pathname);
        if (shiftId !== "" && projectId === "") throw new Error("projectId must name the shift's project");
        const named = shiftId === "" ? here : { projectId, shiftId };
        const live = named === null ? await liveRuns(projectId) : [];
        const only = live.length === 1 ? live[0] : undefined;
        const run = named ?? only;
        if (run === undefined) return { shown: null, live: live.map(({ project, title, ...each }) => ({ project, title, link: runPagePath(each.projectId, each.shiftId, floor) })) };
        const path = runPagePath(run.projectId, run.shiftId, floor);
        await show(path, onBehalf);
        return { shown: path };
      },
    }),
    [location.pathname, navigate, catalog, beside],
  );

  return null;
};
