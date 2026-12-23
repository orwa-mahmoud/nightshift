import type { BoardDetail } from "@contracts/board";
import { BOARD_PATHS } from "@contracts/board";
import type { ActionCall, ActionDescriptor, AskAbout } from "@contracts/catalog";
import { projectNamedBy } from "@contracts/catalog";
import type { CharactersResponse } from "@contracts/characters";
import { CHARACTER_PATHS, CHARACTER_SCOPES } from "@contracts/characters";
import type { SessionDetail } from "@contracts/chat";
import { CHAT_PATHS } from "@contracts/chat";
import type { CouncilDetail, CouncilSummary } from "@contracts/council";
import { COUNCIL_ENTRY_KINDS, COUNCIL_PATHS } from "@contracts/council";
import type { DraftsResponse } from "@contracts/drafts";
import { DRAFT_PATHS } from "@contracts/drafts";
import type { FindingsResponse } from "@contracts/findings";
import { FINDING_PATHS } from "@contracts/findings";
import type { PlansResponse } from "@contracts/plans";
import { PLAN_PATHS } from "@contracts/plans";
import type { SchedulesResponse } from "@contracts/schedules";
import { SCHEDULE_PATHS } from "@contracts/schedules";
import { SHIFT_PATHS, type ShiftDetail, type ShiftsResponse } from "@contracts/shifts";
import type { SkillsResponse } from "@contracts/skills";
import { SKILL_PATHS } from "@contracts/skills";
import { QUERY_KEYS } from "@core/constants";
import { getJson } from "@shared/api/client";
import { fillPath } from "@shared/api/paths";
import { reportError } from "@shared/api/report-error";
import { readVerification } from "@shared/attestation/verification";
import type { SessionsResponse } from "@shared/chat/api";
import { excerptOf, parseMessage } from "@shared/chat/quoting";
import { decisionsQuery } from "@shared/decisions/use-open-decisions";
import { parseInline, plainText } from "@shared/markdown/parse";
import { projectNames } from "@shared/project-names";
import { projectsQuery } from "@shared/projects/use-projects";
import { scheduleKeyOf } from "@shared/schedules/key";
import type { QueryClient } from "@tanstack/react-query";

type Args = Readonly<Record<string, unknown>>;

/** Records by the id a call names them with, each with the name a person knows. */
type Names = readonly (readonly [string, string])[];

/** What a call says before anything is read: its project, and its arguments over the open records its action belongs to. */
interface Said {
  readonly projectId: string | null;
  readonly args: Args;
}

/** How the records an argument names are read by name; null when the call does not say enough to find them. */
type Finder = (said: Said) => ((client: QueryClient) => Promise<Names>) | null;

const textOf = (value: unknown): string | null => (typeof value === "string" && value !== "" ? value : null);

const plain = (title: string): string => plainText(parseInline(title));

/** The opening of what the person wrote in a message, without what it answers or quotes. */
const openingOf = (text: string): string => excerptOf(parseMessage(text).body);

const inProject = (read: (projectId: string, client: QueryClient) => Promise<Names>): Finder => ({ projectId }) =>
  projectId === null ? null : (client) => read(projectId, client);

const inPlan = (read: (at: { readonly projectId: string; readonly planKey: string }) => Promise<Names>): Finder => ({ projectId, args }) => {
  const planKey = textOf(args.planKey);
  return projectId === null || planKey === null ? null : () => read({ projectId, planKey });
};

const inConversation = (read: (detail: SessionDetail) => Names): Finder => ({ args }) => {
  const id = textOf(args.sessionId);
  return id === null ? null : async () => read(await getJson<SessionDetail>(CHAT_PATHS.session(id)));
};

const councilOf = (client: QueryClient, id: string): Promise<CouncilDetail> =>
  client.query({ queryKey: QUERY_KEYS.council(id), queryFn: ({ signal }) => getJson<CouncilDetail>(COUNCIL_PATHS.council(id), signal), staleTime: 0 });

const inCouncil = (read: (detail: CouncilDetail) => Names): Finder => ({ args }) => {
  const id = textOf(args.councilId);
  return id === null ? null : async (client) => read(await councilOf(client, id));
};

const labelsOf = ({ participants }: CouncilDetail): Names => participants.map((participant) => [participant.id, participant.label]);

const decisions = inProject(async (projectId, client) => (await client.query(decisionsQuery(projectId))).decisions.map((decision) => [decision.id, decision.title]));
const drafts = inProject(async (projectId) => (await getJson<DraftsResponse>(fillPath(DRAFT_PATHS.drafts, { projectId }))).drafts.map((draft) => [draft.id, draft.title]));
const findings = inProject(async (projectId) => (await getJson<FindingsResponse>(fillPath(FINDING_PATHS.findings, { projectId }))).findings.map((finding) => [finding.id, finding.title]));
const plans = inProject(async (projectId) => (await getJson<PlansResponse>(fillPath(PLAN_PATHS.plans, { projectId }))).plans.map((plan) => [plan.key, plan.name]));
const shifts = inProject(async (projectId) => (await getJson<ShiftsResponse>(fillPath(SHIFT_PATHS.shifts, { projectId }))).shifts.map((shift) => [shift.id, shift.title]));
/** What the project's signed actions are, by the name each is signed under. */
const signed = inProject(async (projectId) => (await readVerification(projectId)).actions.map(({ payload }) => [payload.actionId, payload.action]));
const items = inPlan(async ({ projectId, planKey }) =>
  (await getJson<PlansResponse>(fillPath(PLAN_PATHS.plans, { projectId }))).plans
    .filter((plan) => plan.key === planKey)
    .flatMap((plan) => plan.items.flatMap((item) => [...(item.id === null ? [] : [[item.id, item.title] as const]), [String(item.number), item.title] as const])),
);
const proposals = inPlan(async (at) => (await getJson<BoardDetail>(fillPath(BOARD_PATHS.board, at))).proposals.map((proposal) => [proposal.id, proposal.title]));

const projects: Finder = () => async (client) => [...projectNames((await client.query(projectsQuery)).projects)];
const conversations: Finder = () => async () => (await getJson<SessionsResponse>(CHAT_PATHS.sessions)).sessions.map((session) => [session.id, session.title]);
const characters: Finder = () => async () => (await getJson<CharactersResponse>(CHARACTER_PATHS.characters)).characters.map((character) => [character.id, character.name]);
const libraries: Finder = () => async () => (await getJson<SkillsResponse>(SKILL_PATHS.skills)).sources.map((source) => [source.id, source.name]);
const schedules: Finder = () => async () => (await getJson<SchedulesResponse>(SCHEDULE_PATHS.schedules)).schedules.map((schedule) => [scheduleKeyOf(schedule), schedule.name]);

const council = inCouncil((detail) => [[detail.council.id, detail.council.title]]);
const councils = inProject(async (projectId) =>
  (await getJson<{ councils: readonly CouncilSummary[] }>(`${COUNCIL_PATHS.councils}?${new URLSearchParams({ projectId }).toString()}`)).councils.map((each) => [each.id, each.title]),
);
const participants = inCouncil(labelsOf);
const questions = inCouncil(({ entries }) => entries.flatMap((entry) => (entry.kind === COUNCIL_ENTRY_KINDS.asked ? [[String(entry.question), excerptOf(entry.text)] as const] : [])));

/** The messages waiting in a conversation's line; one that only carries files goes by their names. */
const waiting = inConversation(({ queue }) =>
  queue.messages.map((message) => [message.id, message.text.trim() === "" ? message.attachments.map((attachment) => attachment.name).join(", ") : openingOf(message.text)]),
);
const written = inConversation(({ events }) => events.flatMap(({ seq, event }) => (event.kind === "message" && event.role === "user" ? [[String(seq), openingOf(event.text)] as const] : [])));

/** Who a proposal is sent to: the participants of the council its board works with. */
const routedTo: Finder = ({ projectId, args }) => {
  const planKey = textOf(args.planKey);
  if (projectId === null || planKey === null) return null;
  return async (client) => {
    const { councilId } = await getJson<BoardDetail>(fillPath(BOARD_PATHS.board, { projectId, planKey }));
    return councilId === null ? [] : labelsOf(await councilOf(client, councilId));
  };
};

/** Finds what a choice of character names, whose `council` is the council's id. */
const ofChoice = (find: Finder): Finder => ({ projectId, args }) => find({ projectId, args: { ...args, councilId: args.council } });
/** Where a character is chosen for: a project, a conversation or a participant. */
const chosenFor: Finder = (said) => {
  if (said.args.scope === CHARACTER_SCOPES.project) return projects(said);
  if (said.args.scope === CHARACTER_SCOPES.session) return conversations(said);
  return said.args.scope === CHARACTER_SCOPES.participant ? ofChoice(participants)(said) : null;
};

type Finders = Readonly<Record<string, Finder>>;

/** The arguments that name what a call acts on, in the order a person reads them. */
const RECORDS: Finders = {
  sessionId: conversations,
  sessionIds: conversations,
  councilId: council,
  councilIds: councils,
  decisionId: decisions,
  noticeIds: decisions,
  draftId: drafts,
  drafts,
  draftIds: drafts,
  findingId: findings,
  findingIds: findings,
  planKey: plans,
  item: items,
  itemId: items,
  shiftIds: shifts,
};

/** The arguments that name what a call acts on only in some actions, by how their keys begin. */
const RECORDS_OF: Readonly<Record<string, Finders>> = {
  "council.": { participant: participants, question: questions },
  "chat.": { id: waiting, seq: written },
  "board.": { id: proposals, ids: proposals },
  "plan.accept-suggestions": { items },
  "character.": { id: characters, council: ofChoice(council), target: chosenFor },
  "skill.library.": { id: libraries },
  "schedule.": { schedule: schedules },
};

/** The arguments that mention records a call does not act on, or that the card words itself from what they are, by how their actions' keys begin. */
const MENTIONS_OF: Readonly<Record<string, Finders>> = {
  "attestation.": { actionId: signed },
  "draft.": { after: drafts },
  "council.": { to: participants, turns: participants, editing: participants, verifying: participants },
  "board.add": { target: items },
  "board.route": { to: routedTo },
  "skill.customize": { source: libraries },
};

const ownOf = (table: Readonly<Record<string, Finders>>, key: string): readonly (readonly [string, Finder])[] =>
  Object.entries(table).flatMap(([start, finders]) => (key.startsWith(start) ? Object.entries(finders) : []));

/** Every id an argument holds, however it nests. */
const idsIn = (value: unknown): readonly string[] => {
  if (typeof value === "number") return [String(value)];
  if (typeof value === "string") return value === "" ? [] : [value];
  return typeof value === "object" && value !== null ? Object.values(value).flatMap(idsIn) : [];
};

/** An argument that names records: the ids it gives, and how their names are read. */
interface Naming {
  readonly argument: string;
  readonly ids: readonly string[];
  readonly read: (client: QueryClient) => Promise<Names>;
}

const namingsOf = (finders: readonly (readonly [string, Finder])[], said: Said): readonly Naming[] =>
  finders.flatMap(([argument, find]) => {
    const ids = idsIn(said.args[argument]);
    const read = ids.length === 0 ? null : find(said);
    return read === null ? [] : [{ argument, ids, read }];
  });

const saidBy = (call: ActionCall, descriptor: ActionDescriptor, projectId: string | null): Said => ({ projectId, args: { ...descriptor.on, ...call.args } });

const recordsOf = (call: ActionCall, said: Said): readonly Naming[] => namingsOf([...Object.entries(RECORDS), ...ownOf(RECORDS_OF, call.key)], said);

/** The arguments of a call that name what it acts on, so they read as its title and never as an id. */
export const recordArguments = (call: ActionCall, descriptor: ActionDescriptor, projectId: string | null): readonly string[] =>
  recordsOf(call, saidBy(call, descriptor, projectId)).map((naming) => naming.argument);

/** Each id the arguments give, with its name in plain text; one that is not there has none. */
const namesOf = async (client: QueryClient, namings: readonly Naming[]): Promise<readonly (readonly [string, string | undefined])[]> => {
  const all = await Promise.all(
    namings.map(async ({ ids, read }) => {
      const names = new Map(await read(client));
      return ids.map((id) => [id, names.get(id)] as const);
    }),
  );
  return all.flat().map(([id, name]) => [id, name === undefined ? undefined : plain(name)] as const);
};

/** The shift a call acts on: the one its arguments name, or the open one of the screen it belongs to. */
export const shiftOf = (call: ActionCall, descriptor: ActionDescriptor): string | null =>
  [call.args.shiftId, descriptor.on?.shiftId].find((id): id is string => typeof id === "string" && id !== "") ?? null;

/** What a call acts on, by the names a person knows. */
const readAbout = async (client: QueryClient, call: ActionCall, descriptor: ActionDescriptor, projectId: string | null): Promise<AskAbout> => {
  const said = saidBy(call, descriptor, projectId);
  const [acted, mentioned] = await Promise.all([namesOf(client, recordsOf(call, said)), namesOf(client, namingsOf(ownOf(MENTIONS_OF, call.key), said))]);
  const records = acted.map(([id, name]) => name ?? id);
  const names = mentioned.flatMap(([id, name]) => (name === undefined ? [] : [[id, name] as const]));
  const shiftId = shiftOf(call, descriptor);
  const shift = records.length > 0 || shiftId === null || projectId === null ? null : plain((await getJson<ShiftDetail>(fillPath(SHIFT_PATHS.shift, { projectId, shiftId }))).title);
  const given = [call.args.title, call.args.name].find((value): value is string => typeof value === "string" && value !== "");
  return { projectId, records, subject: records.length > 0 ? records.join(", ") : (shift ?? given ?? null), ...(names.length === 0 ? {} : { names: Object.fromEntries(names) }) };
};

/** What a call acts on, for the person who is asked about it: in the project it says, or else its session's own. A record that cannot be read is still asked about, by what the call itself says. */
export const aboutOf = async (client: QueryClient, call: ActionCall, descriptor: ActionDescriptor, sessionProject: string | null): Promise<AskAbout> => {
  const projectId = projectNamedBy(call, descriptor) ?? sessionProject;
  try {
    return await readAbout(client, call, descriptor, projectId);
  } catch (error) {
    reportError(error, `approval:${call.key}`);
    return { projectId, records: [], subject: null };
  }
};
