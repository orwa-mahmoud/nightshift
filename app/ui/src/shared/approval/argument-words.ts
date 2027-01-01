import { seatOf } from "@contracts/agents";
import { isoOf } from "@core/time";
import { PROPOSAL_SCOPES, PROPOSAL_STAGES, PROPOSAL_STATES, ROUTE_MODES } from "@contracts/board";
import type { CatalogAction } from "@contracts/catalogs";
import { CATALOG_ACTIONS, CATALOG_SCOPES } from "@contracts/catalogs";
import { QUEUE_MODES, RECORD_ATTACHMENTS } from "@contracts/chat";
import type { CharacterScope } from "@contracts/characters";
import { CHARACTER_EXAMPLES, CHARACTER_SCOPES } from "@contracts/characters";
import { COUNCIL_ACTIONS, COUNCIL_AUTONOMY, COUNCIL_CONTEXTS, COUNCIL_EDITING, COUNCIL_PACES, COUNCIL_VERIFYING } from "@contracts/council";
import { DRAFT_KINDS, DRAFT_MOVES } from "@contracts/drafts";
import { FINDING_DISPOSITIONS } from "@contracts/findings";
import type { Assignment, BudgetLimit, ShiftChecks, ShiftQuestions } from "@contracts/plans";
import { AGREEMENTS, COMMIT_POLICIES, NO_CHARACTER, PLAN_PLACES, REVIEW_CHOICES, SEAT_ROLES } from "@contracts/plans";
import { RECORDS_WAYS, SETUP_CHOICES } from "@contracts/projects";
import { ITEM_CLOSINGS } from "@contracts/punch-list";
import { CADENCES, SCHEDULE_ACCESS, WEEKDAYS } from "@contracts/schedules";
import { COMPETITION_PACES, ITEM_BECOMES, type ItemBecomes } from "@contracts/shifts";
import { STRATEGIES } from "@contracts/timeline";
import { NAMESPACES } from "@core/constants";
import { seatFrom } from "@shared/agents/seat-from";
import { useAgentTitle } from "@shared/agents/use-agents";
import { useAssignmentName } from "@shared/agents/use-assignment-name";
import { useConnectionLabel, useSeatName } from "@shared/agents/use-seat-name";
import { useActionName } from "@shared/attestation/action-names";
import { isRecord, textArgument } from "@shared/catalog/arguments";
import { useCatalogTitle } from "@shared/catalogs/words";
import { useCharacterLookup } from "@shared/characters/characters";
import { EXAMPLE_KEYS } from "@shared/characters/examples";
import { ANSWERS } from "@shared/decisions/answer";
import { useFormat } from "@shared/format";
import { useLimitWords } from "@shared/records/use-limit-words";
import { HISTORY_SKILLS } from "@shared/history/skills";
import { modelNameOf } from "@shared/models/models";
import { useBudgetWords } from "@shared/items/use-budget-words";
import { useShiftLines } from "@shared/records/shift-lines";
import { CLEAN_MODES, MISSED, OVERLAPS } from "@shared/schedules/choices";
import { useTranslation } from "react-i18next";

type Args = Readonly<Record<string, unknown>>;

/** The arguments the card leaves out: the project is said by its name above the others, and a revision, like what an agent says it read, only guards the change. */
export const LEFT_OUT: readonly string[] = ["projectId", "revision", "was"];

/** The words the card has for an argument's name. */
const FACTS = [
  "answer", "note", "plan", "priority", "tags", "title", "what", "verify", "evidence", "shows", "limits", "receipt", "commit", "commands", "checks", "questions", "hours", "coordinator", "builders", "seat", "heading", "place", "builder", "review",
  "fallback", "count", "pace", "groupSize", "candidates", "judge", "strategy", "names", "body", "text", "reason", "instructions", "prompt", "branch", "host", "model", "name", "computer", "path", "as", "trustFolder", "kind",
  "effort", "character", "decision", "draft", "finding", "item", "conversation", "council", "participant", "question", "message", "proposal", "schedule", "library", "notice", "shift", "connection", "file", "role", "newPlan",
  "issues", "way", "folder", "shareLink", "recordsFolder", "losing", "program", "teamCopies",
] as const;
type FactName = (typeof FACTS)[number];
const isFact = (name: string): name is FactName => (FACTS as readonly string[]).includes(name);

/** The arguments that go by another of those words: an id by the record it names, a folder by whichever name it has. */
const FACT_OF: Readonly<Record<string, FactName>> = {
  decisionId: "decision",
  noticeIds: "notice",
  draftId: "draft",
  drafts: "draft",
  draftIds: "draft",
  findingId: "finding",
  findingIds: "finding",
  planKey: "plan",
  itemId: "item",
  items: "item",
  sessionId: "conversation",
  sessionIds: "conversation",
  councilId: "council",
  councilIds: "council",
  shiftId: "shift",
  shiftIds: "shift",
  paths: "path",
  dir: "path",
  archive: "path",
  branchInstruction: "branch",
};

/** An argument nobody gave the card a word for, by the name it has. */
const spaced = (name: string): string => name.replaceAll(/[A-Z]/g, (letter) => ` ${letter.toLowerCase()}`).replace(/^./, (letter) => letter.toUpperCase());

/** What the card says of an argument that is given empty: it takes off what was there. */
const NOTHING = "—";

/** How an argument is said: its name, and its value where the app has words for it. */
interface Wording {
  readonly label?: string;
  /** The value in words: null for one that reads as it is, and empty for one that adds nothing to the card. */
  readonly says?: (value: unknown, args: Args) => string | null;
}
type Wordings = Readonly<Record<string, Wording>>;

/** Says a value that is one of a few; null for any other. */
const oneOf =
  <Value extends string>(values: readonly Value[], say: (value: Value) => string) =>
  (value: unknown): string | null => {
    const chosen = values.find((each) => each === value);
    return chosen === undefined ? null : say(chosen);
  };

/** Says a text that is there; null for an empty one or anything else. */
const text =
  (say: (value: string) => string) =>
  (value: unknown): string | null =>
    typeof value === "string" && value !== "" ? say(value) : null;

/** Says each entry of a list; null for an empty one or anything else. */
const each =
  (say: (value: unknown) => string, between: string) =>
  (value: unknown): string | null =>
    Array.isArray(value) && value.length > 0 ? value.map((entry) => say(entry)).join(between) : null;

/** One limit of an item's budget, as a call gives it. */
const limitIn = (value: unknown): BudgetLimit => {
  const { seconds, tokens } = isRecord(value) ? value : {};
  return { seconds: typeof seconds === "number" ? seconds : null, tokens: typeof tokens === "number" ? tokens : null };
};

/** A place counted from 0, as a person counts it. */
const fromOne = (value: unknown): string | null => (typeof value === "number" ? String(value + 1) : null);

const joined = (parts: readonly (string | null)[]): string => parts.filter((part) => part !== null && part !== "").join(" · ");

/** Says a value as the app's pages do: an agent and its model, who a line of a plan names, a character, and any other in plain words, with the names of the records it mentions. */
const useValueWords = (projectId: string | null, names: Readonly<Record<string, string>>) => {
  const { t } = useTranslation(NAMESPACES.approval);
  const { t: tPlans } = useTranslation(NAMESPACES.plans);
  const format = useFormat();
  const characterOf = useCharacterLookup();
  const assignmentName = useAssignmentName(projectId ?? undefined);
  const nameOf = useSeatName(projectId ?? undefined);
  const named = new Map(Object.entries(names));

  const plainly = (value: unknown): string => {
    if (Array.isArray(value)) return format.names(value.map(plainly).filter((part) => part !== ""));
    if (isRecord(value)) return joined(Object.values(value).map(plainly));
    if (typeof value === "boolean") return t(value ? "yes" : "no");
    if (typeof value === "number") return format.number(value);
    return typeof value === "string" ? (named.get(value) ?? value) : "";
  };
  const character = (id: string): string => characterOf(id)?.name ?? id;
  /** An agent and its model by the names the pickers give them. */
  const seat = (value: unknown): string => {
    const read = typeof value === "string" ? seatOf(value) : null;
    return read === null ? plainly(value) : nameOf(read);
  };
  /** Who a line of a plan names: the agent, the character by name and the skills it switches. */
  const agent = (value: unknown): string => {
    if (value === null) return NOTHING;
    if (value === REVIEW_CHOICES.none) return tPlans("reviewNone");
    if (!isRecord(value)) return seat(value);
    const said = value as Assignment;
    const id: unknown = value.character;
    const acts = typeof id === "string" && id !== NO_CHARACTER ? { id, name: character(id) } : said.character;
    const skills = (said.skills ?? []).map((skill) => `${skill.on ? "+" : "−"} ${skill.key}`);
    return [assignmentName(acts === undefined ? said : { ...said, character: acts }), ...skills].join(" · ");
  };
  /** An agent given by its parts, each in a field of its own. */
  const seatIn = (value: Args): string => {
    const part = (name: string): string | null => textArgument(value[name]) || null;
    return nameOf(seatFrom({ host: textArgument(value.host), connection: part("connection"), model: part("model"), effort: part("effort") }));
  };
  return { plainly, character, seat, agent, seatIn };
};
type ValueWords = ReturnType<typeof useValueWords>;

/** How an argument is said wherever it is given. */
const useSharedWordings = ({ plainly, character, seat, agent }: ValueWords): Wordings => {
  const { t } = useTranslation(NAMESPACES.approval);
  const { t: tDecisions } = useTranslation(NAMESPACES.decisions);
  const { t: tPlans } = useTranslation(NAMESPACES.plans);
  const { t: tDrafts } = useTranslation(NAMESPACES.drafts);
  const { t: tCharacters } = useTranslation(NAMESPACES.characters);
  const format = useFormat();
  const limitWords = useLimitWords();
  const lines = useShiftLines();
  const titleOf = useAgentTitle();
  const connectionLabel = useConnectionLabel();
  const builders = (value: Args): string => {
    const seats = Array.isArray(value.seats) ? value.seats.filter(isRecord) : [];
    return lines.helpers(Number(value.atOnce), seats.map((entry) => `${plainly(entry.count)} × ${agent(entry.seat)}.`));
  };
  const judge = (value: Args): string =>
    [...(value.coordinator === true ? [tPlans("agents.places.coordinator")] : []), ...(Array.isArray(value.agents) ? value.agents.map((entry) => agent(entry)) : []), ...(value.person === true ? [tPlans("competition.you")] : [])].join("; ");
  const agents = each(agent, "; ");
  return {
    answer: { says: oneOf(ANSWERS, (answer) => tDecisions(`answer.${answer}`)) },
    change: { label: tDecisions("change.label") },
    checks: { says: (value) => (isRecord(value) ? lines.checks({ count: null, ...value } as ShiftChecks) : null) },
    questions: { says: (value) => (isRecord(value) ? lines.questions({ minutes: null, onTimeout: "default", ...value } as ShiftQuestions) : null) },
    hours: { says: (value) => (typeof value === "number" ? lines.hours(value) : null) },
    builders: { says: (value) => (isRecord(value) ? builders(value) : null) },
    coordinator: { says: agent },
    builder: { says: agent },
    review: { says: (value) => text((said) => (said === REVIEW_CHOICES.none ? agent(said) : format.names(said.split(";").map((entry) => seat(entry.trim())))))(value) ?? (Array.isArray(value) ? agents(value) : agent(value)) },
    reviewing: { label: tPlans("reviewers.agree.label"), says: oneOf(Object.values(AGREEMENTS), (way) => tPlans(`reviewers.agree.${way}.name`)) },
    reviewRounds: { label: tPlans("reviewers.limits.label"), says: (value) => (isRecord(value) ? limitWords({ soft: null, hard: null, ...value }) : null) },
    reviewMessage: { label: tPlans("reviewers.limits.message") },
    fallback: { says: (value) => text((list) => format.names(list.split(";").map((entry) => seat(entry.trim()))))(value) ?? agents(value) },
    candidates: { says: agents },
    judge: { says: (value) => (isRecord(value) ? judge(value) : null) },
    strategy: { says: oneOf(Object.values(STRATEGIES), (strategy) => tPlans(`competition.strategy.${strategy}.name`)) },
    pace: { says: oneOf(Object.values(COMPETITION_PACES), (pace) => tPlans(`competition.pace.${pace}`)) },
    kind: { says: oneOf(Object.values(DRAFT_KINDS), (kind) => tDrafts(`kind.${kind}`)) },
    character: { says: text(character) },
    seat: { says: text(seat) },
    host: { says: text(titleOf) },
    connection: { says: (value, args) => text((connection) => connectionLabel(textArgument(args.host), connection))(value) },
    model: { says: text((model) => modelNameOf(model) ?? model) },
    trustFolder: { says: (value) => (value === true ? t("trusts") : "") },
    description: { label: tCharacters("skills.description") },
  };
};

/** How a council's participants and its settings are said. */
const useCouncilWordings = ({ plainly, character, seatIn }: ValueWords): Readonly<Record<string, Wordings>> => {
  const { t } = useTranslation(NAMESPACES.approval);
  const { t: tPlans } = useTranslation(NAMESPACES.plans);
  const context = oneOf(Object.values(COUNCIL_CONTEXTS), (told) => tPlans(`council.settings.contexts.${told}`));
  const editing = oneOf(Object.values(COUNCIL_EDITING), (who) => tPlans(`council.settings.editings.${who}`));
  const verifying = oneOf(Object.values(COUNCIL_VERIFYING), (who) => tPlans(`council.settings.verifyings.${who}`));
  const settings: Wordings = {
    context: { label: tPlans("council.settings.context"), says: context },
    independentFirst: { label: tPlans("council.settings.independentFirst") },
    turns: { label: tPlans("council.settings.turns"), says: (value) => (Array.isArray(value) && value.length === 0 ? tPlans("council.settings.ownOrder") : null) },
    pace: { label: tPlans("council.settings.pace"), says: oneOf(Object.values(COUNCIL_PACES), (pace) => tPlans(`council.settings.paces.${pace}`)) },
    autonomy: { label: tPlans("council.settings.autonomy"), says: oneOf(Object.values(COUNCIL_AUTONOMY), (autonomy) => tPlans(`council.settings.autonomies.${autonomy}`)) },
    ownerDecides: { label: tPlans("council.settings.ownerDecides") },
    editing: { label: tPlans("council.settings.editing"), says: (value) => (isRecord(value) ? joined([editing(value.mode), plainly(value.editors)]) : null) },
    verifying: { label: tPlans("council.settings.verifying"), says: (value) => (isRecord(value) ? joined([verifying(value.mode), value.mode === COUNCIL_VERIFYING.others ? plainly(value.count) : plainly(value.verifiers)]) : null) },
    warnAtTokens: { label: tPlans("council.settings.warnAtTokens") },
    budgetTokens: { label: tPlans("council.settings.budgetTokens") },
  };
  const participant = (value: unknown): string =>
    isRecord(value) ? joined([textArgument(value.label), seatIn(value), text(character)(value.character), plainly(value.groups), context(value.context)]) : plainly(value);
  const set = (value: unknown, args: Args): string | null =>
    isRecord(value) ? Object.entries(value).map(([name, part]) => `${settings[name]?.label ?? spaced(name)}: ${settings[name]?.says?.(part, args) ?? (plainly(part) || NOTHING)}`).join("; ") : null;
  const council: Wordings = {
    context: { label: tPlans("council.seat.context"), says: context },
    label: { label: tPlans("council.seat.label") },
    groups: { label: tPlans("council.seat.groups") },
    participants: { label: tPlans("council.participants.label"), says: each(participant, "; ") },
    settings: { label: tPlans("council.settings.label"), says: set },
    action: { label: t("facts.kind"), says: oneOf(Object.values(COUNCIL_ACTIONS), (action) => tPlans(`council.actions.${action}`)) },
    to: { label: tPlans("council.composer.to") },
  };
  return { "council.": council, "assistant.council.": council, "council.settings": settings };
};

/** How the changes to a plan, to its board and to the drafts and findings it takes are said. */
const usePlanWordings = ({ plainly, agent }: ValueWords): Readonly<Record<string, Wordings>> => {
  const { t } = useTranslation(NAMESPACES.approval);
  const { t: tPlans } = useTranslation(NAMESPACES.plans);
  const { t: tDrafts } = useTranslation(NAMESPACES.drafts);
  const { t: tFindings } = useTranslation(NAMESPACES.findings);
  const { t: tShifts } = useTranslation(NAMESPACES.shifts);
  const { t: tCharacters } = useTranslation(NAMESPACES.characters);
  const lines = useShiftLines();
  const budgetWords = useBudgetWords();
  const stage = oneOf(Object.values(PROPOSAL_STAGES), (name) => tPlans(`board.stages.${name}`));
  const place: Wording = { label: t("facts.place"), says: fromOne };
  const moved = oneOf(DRAFT_MOVES, (move) => tDrafts(`actions.${move}`));
  const closed = oneOf(Object.values(ITEM_CLOSINGS), (closing) => tShifts(`closings.${closing}`));
  const itemUse: Wordings = { touches: { label: tPlans("edit.touches") }, budget: { label: tPlans("edit.budget") }, limits: { says: (value) => (isRecord(value) ? budgetWords({ soft: limitIn(value.soft), hard: limitIn(value.hard) }) : null) } };
  /** What a waiting plan and a started shift take alike. */
  const section: Wordings = { to: { label: t("facts.newHeading") } };
  const team: Wordings = { onlyDirects: { label: tPlans("team.directs.label"), says: (value) => tPlans(`team.directs.${value === true ? "only" : "both"}`) } };
  const agentLine: Wordings = {
    at: { label: t("facts.role"), says: (value, { entry }) => oneOf(Object.values(PLAN_PLACES), (at) => tPlans(`agents.places.${at}`, { number: typeof entry === "number" ? entry : t("added") }))(value) },
    entry: { says: () => "" },
    to: { label: t("facts.seat"), says: agent },
    count: { label: t("facts.builders") },
  };
  const atOnce: Wordings = { atOnce: { label: tPlans("team.builders.label"), says: (value) => (typeof value === "number" ? lines.helpers(value, []) : tPlans("team.builders.says.contract")) } };
  const commits: Wordings = { commits: { label: tPlans("team.commits.label"), says: oneOf(Object.values(COMMIT_POLICIES), (who) => tPlans(`team.commits.${who}`)) } };
  const leaves: Wordings = { to: { label: tPlans("manage.item.plan") }, draft: { label: t("facts.toDraft") }, takeOff: { label: t("facts.takeOff") } };
  return {
    "agents.set": { role: { says: oneOf(Object.values(SEAT_ROLES), (role) => tPlans(`defaults.${role}`)) } },
    "plan.create": { contract: { label: tPlans("new.choose.contract") }, itemTemplate: { label: tPlans("new.choose.items") }, profile: { label: tPlans("new.choose.profile") }, skills: { label: tCharacters("fields.skills"), says: each((value) => (isRecord(value) ? plainly(value.key) : plainly(value)), ", ") } },
    "plan.add-item": itemUse,
    "plan.change-item": itemUse,
    "plan.set-section": section,
    "shift.set-section": section,
    "shift.add-item": itemUse,
    "shift.change-item": itemUse,
    "shift.remove-item": leaves,
    "shift.item-to-plan": leaves,
    "plan.set-team": team,
    "shift.set-team": team,
    "plan.start": { settings: { label: tPlans("start.settings") }, profile: { label: tPlans("start.profile.label") } },
    "plan.set-shift": { commit: { label: tPlans("shift.commit.label") }, push: { label: tPlans("shift.push.label") }, bugs: { label: tPlans("shift.bugs.label") } },
    "plan.set-agent": agentLine,
    "shift.set-agent": agentLine,
    "plan.set-builders-at-once": atOnce,
    "shift.set-builders-at-once": atOnce,
    "plan.set-commits": commits,
    "shift.set-commits": commits,
    "plan.delete": { keepItems: { label: tPlans("manage.delete.keep") } },
    "plan.item-to-plan": { to: { label: tPlans("manage.item.plan") }, copy: { label: tPlans("manage.item.copy") } },
    "board.": {
      stage: { label: tPlans("board.route.stage"), says: stage },
      mode: { label: tPlans("board.route.mode"), says: oneOf(Object.values(ROUTE_MODES), (mode) => tPlans(`board.route.modes.${mode}`)) },
      to: { label: tPlans("board.route.to") },
      state: { label: t("facts.as"), says: oneOf(Object.values(PROPOSAL_STATES), (state) => tPlans(`board.states.${state}`)) },
      scope: { label: tPlans("board.add.scope"), says: oneOf(Object.values(PROPOSAL_SCOPES), (scope) => tPlans(`board.scopes.${scope}`)) },
      target: { label: tPlans("board.add.target") },
      stages: { label: tPlans("board.workflow.label"), says: (value) => (value === null ? tPlans("board.workflow.follows") : (each((name) => stage(name) ?? plainly(name), ", ")(value) ?? tPlans("board.workflow.none"))) },
      id: { label: t("facts.proposal") },
      ids: { label: t("facts.proposal") },
    },
    "board.move": { to: place },
    "draft.": {
      after: { label: tDrafts("edit.after") },
      move: { label: t("facts.as"), says: (value) => moved(value) ?? closed(value) },
    },
    finding: { as: { says: oneOf(FINDING_DISPOSITIONS, (disposition) => tFindings(`disposition.${disposition}`)) } },
  };
};

/** How the changes to a conversation, to a character and to a skill are said. */
const useChatWordings = ({ plainly, seatIn }: ValueWords): Readonly<Record<string, Wordings>> => {
  const { t } = useTranslation(NAMESPACES.approval);
  const { t: tChat } = useTranslation(NAMESPACES.chat);
  const { t: tCharacters } = useTranslation(NAMESPACES.characters);
  const appliesTo: Readonly<Record<CharacterScope, string>> = { person: tCharacters("choices.person"), project: t("facts.project"), session: t("facts.conversation"), participant: t("facts.participant") };
  const example = (value: unknown): string | null => {
    const key = EXAMPLE_KEYS.find((each) => CHARACTER_EXAMPLES[each] === value);
    return key === undefined ? null : tCharacters(`examples.${key}.name`);
  };
  const skill = (value: unknown): string => {
    if (!isRecord(value)) return plainly(value);
    const mark = value.enabled === false ? "−" : "+";
    return `${mark} ${plainly(value.key)}`;
  };
  return {
    "chat.": {
      id: { label: t("facts.message") },
      seq: { label: t("facts.message") },
      to: { label: t("facts.place"), says: fromOne },
      mode: { label: tChat("queue.mode.label"), says: oneOf(Object.values(QUEUE_MODES), (mode) => tChat(`queue.mode.${mode}`)) },
      record: { label: t("facts.kind"), says: oneOf(Object.values(RECORD_ATTACHMENTS), (record) => tChat(`attachments.kind.${record}`)) },
      path: { label: t("facts.file") },
    },
    "chat.skills": { skills: { label: tCharacters("fields.skills"), says: each(plainly, ", ") } },
    "chat.character.seat": { seat: { says: (value) => (typeof value === "number" ? tCharacters("fields.seatOf", { number: value }) : null) } },
    "character.": {
      id: { label: t("facts.character") },
      avatar: { label: tCharacters("fields.avatar") },
      instructions: { label: tCharacters("fields.instructions") },
      preferredSeats: { label: tCharacters("fields.seats"), says: each((value) => (isRecord(value) ? seatIn(value) : plainly(value)), "; ") },
      skills: { label: tCharacters("fields.skills"), says: each(skill, ", ") },
      example: { label: tCharacters("new.fromExample"), says: example },
      target: { label: t("facts.target") },
      scope: { label: tCharacters("choices.label"), says: oneOf(Object.values(CHARACTER_SCOPES), (scope) => appliesTo[scope]) },
    },
    "skill.": { key: { label: tCharacters("skills.key") }, source: { label: t("facts.library") }, as: { label: tCharacters("skills.copyKey") }, folder: { label: tCharacters("skills.libraryPath") } },
    "skill.library.": { id: { label: t("facts.library") }, name: { label: tCharacters("skills.libraryName") } },
  };
};

/** How the changes to the schedules, to an agent's models, to a project's setup, its history and its signed actions, and to the catalogs are said. */
const useAppWordings = ({ plainly, seat }: ValueWords): Readonly<Record<string, Wordings>> => {
  const { t } = useTranslation(NAMESPACES.approval);
  const { t: tSchedules } = useTranslation(NAMESPACES.schedules);
  const { t: tAgents } = useTranslation(NAMESPACES.agents);
  const { t: tProjects } = useTranslation(NAMESPACES.projects);
  const { t: tHistory } = useTranslation(NAMESPACES.history);
  const { t: tCatalogs } = useTranslation(NAMESPACES.catalogs);
  const { t: tHealth } = useTranslation(NAMESPACES.health);
  const { t: tControlRoom } = useTranslation(NAMESPACES.controlRoom);
  const actionName = useActionName();
  const catalogTitle = useCatalogTitle();
  const format = useFormat();
  const weekday = oneOf(WEEKDAYS, (day) => tSchedules(`weekdays.${day}`));
  const changes: Readonly<Record<CatalogAction, string>> = {
    folder: tCatalogs("add.folder"),
    move: tCatalogs("entry.move"),
    copy: tCatalogs("dialog.confirm.copy"),
    new: tCatalogs("add.entry"),
    save: tCatalogs("form.save"),
    hide: tCatalogs("entry.hide"),
    show: tCatalogs("entry.show"),
    delete: tCatalogs("entry.delete"),
    use: tCatalogs("entry.use"),
    order: tCatalogs("sort.label"),
  };
  return {
    "schedule.": {
      cadence: { label: tSchedules("form.repeats"), says: oneOf(CADENCES, (cadence) => tSchedules(`cadence.${cadence}`)) },
      every: { label: tSchedules("form.every") },
      time: { label: tSchedules("form.time") },
      weekdays: { label: tSchedules("form.weekdays"), says: text((days) => format.list(days.split(",").map((day) => weekday(day.trim()) ?? day.trim()))) },
      monthday: { label: tSchedules("form.monthday") },
      date: { label: tSchedules("form.date") },
      clean: { label: tSchedules("form.clean"), says: oneOf(CLEAN_MODES, (clean) => tSchedules(`cleanMode.${clean}`)) },
      skill: { label: tSchedules("form.skill") },
      host: { says: text(seat) },
      overlap: { label: tSchedules("form.overlap"), says: oneOf(OVERLAPS, (overlap) => tSchedules(overlap === "skip" ? "form.overlapSkip" : "form.overlapQueue")) },
      missed: { label: tSchedules("form.missed"), says: oneOf(MISSED, (missed) => tSchedules(missed === "run" ? "form.missedRun" : "form.missedSkip")) },
      limit: { label: tSchedules("form.limit") },
      timezone: { label: tSchedules("form.timezone") },
      context: { label: tSchedules("form.context") },
      access: { label: tSchedules("form.access"), says: oneOf(Object.values(SCHEDULE_ACCESS), (access) => tSchedules(`access.${access}`)) },
    },
    "agent.model.": {
      alias: { label: tAgents("models.alias") },
      contextWindow: { label: tAgents("models.window") },
      capabilities: { label: tAgents("models.capabilities") },
      efforts: { label: tAgents("models.efforts") },
    },
    "project.": {
      mode: { label: tProjects("setup.mode.label"), says: oneOf(SETUP_CHOICES.mode, (mode) => tProjects(`setup.mode.options.${mode}`)) },
      verificationProfile: { label: tProjects("setup.verificationProfile.label"), says: oneOf(SETUP_CHOICES.verificationProfile, (profile) => tProjects(`setup.verificationProfile.options.${profile}`)) },
      execution: { label: tProjects("setup.execution.label"), says: oneOf(SETUP_CHOICES.execution, (execution) => tProjects(`setup.execution.options.${execution}`)) },
      toolingPolicy: { label: tProjects("setup.toolingPolicy.label"), says: oneOf(SETUP_CHOICES.toolingPolicy, (policy) => tProjects(`setup.toolingPolicy.options.${policy}`)) },
      hours: { label: tProjects("setup.hours.label"), says: (value) => (typeof value === "number" ? format.number(value) : tProjects("setup.hours.none")) },
      worktree: { label: tProjects("setup.worktree.label") },
      autoRemoveMergedWorktrees: { label: tProjects("setup.autoRemoveMergedWorktrees.label") },
      own: { label: tProjects("add.own") },
      way: { says: oneOf(Object.values(RECORDS_WAYS), (way) => tProjects(`records.ways.${way}.label`)) },
      shareLink: { says: (value) => (value === true ? tProjects("records.share.label") : "") },
    },
    "history.organize": { skill: { label: tHistory("cleanup.delete"), says: oneOf(Object.values(HISTORY_SKILLS), (skill) => t(skill === HISTORY_SKILLS.cleanup ? "yes" : "no")) } },
    "control-room.": {
      pid: { label: tControlRoom("asks.pid") },
      startedAt: { label: tControlRoom("asks.startedAt"), says: (at) => (typeof at === "number" ? format.dateTime(isoOf(at)) : null) },
      whole: { label: tControlRoom("asks.whole") },
      force: { label: tHealth("running.endNow") },
    },
    "program.": { id: { label: t("facts.program") }, force: { label: tHealth("running.endNow") } },
    "attestation.": { actionId: { label: t("facts.signedAction"), says: (value) => actionName(plainly(value)) } },
    "catalogs.": {
      catalog: { label: tCatalogs("title"), says: text(catalogTitle) },
      action: { label: t("facts.kind"), says: oneOf(Object.values(CATALOG_ACTIONS), (action) => changes[action]) },
      scope: { label: tCatalogs("keep.for"), says: oneOf(Object.values(CATALOG_SCOPES), (scope) => tCatalogs(`scopes.${scope}`)) },
      key: { label: tCatalogs("dialog.name") },
      to: { label: tCatalogs("keep.for") },
      folder: { label: t("facts.path"), says: (value) => (value === true ? null : "") },
      description: { label: tCatalogs("form.description") },
      keys: { label: tCatalogs("sort.label") },
    },
  };
};

/** How archiving a shift, one or several, is said: what becomes of each item and worktree, and which decisions stay open. */
const useArchiveWordings = ({ plainly }: ValueWords): Readonly<Record<string, Wordings>> => {
  const { t } = useTranslation(NAMESPACES.shifts);
  const { t: tHealth } = useTranslation(NAMESPACES.health);
  const becomes: Readonly<Record<ItemBecomes, string>> = {
    [ITEM_BECOMES.drafts]: t("archiving.toDrafts"),
    [ITEM_BECOMES.alreadyDone]: t(`closings.${ITEM_BECOMES.alreadyDone}`),
    [ITEM_BECOMES.notNeeded]: t(`closings.${ITEM_BECOMES.notNeeded}`),
  };
  const item = (value: unknown): string =>
    isRecord(value) ? `${plainly(value.id)}: ${oneOf(Object.values(ITEM_BECOMES), (each) => becomes[each])(value.becomes) ?? plainly(value.becomes)}` : plainly(value);
  const items = each(item, "; ");
  const kept = each((id) => `${plainly(id)}: ${t("archiving.keep")}`, "; ");
  const worktree = (value: unknown): string => {
    if (!isRecord(value)) return plainly(value);
    const agreed = [
      ...(each(plainly, "")(value.programs) === null ? [] : [t("archiving.worktree.shutDown")]),
      ...(typeof value.approval === "string" ? [t("archiving.worktree.deleteToo")] : []),
      ...(each(plainly, "")(value.commits) === null ? [] : [t("archiving.worktree.toBranch")]),
    ];
    return `${plainly(value.path)}: ${value.stays === true ? t("archiving.worktree.keep") : joined(agreed)}`;
  };
  const worktrees = each(worktree, "; ");
  const ofShift = (value: unknown): string => (isRecord(value) ? joined([plainly(value.shiftId), items(value.items), kept(value.keepDecisions), worktrees(value.worktrees)]) : plainly(value));
  return {
    "shift.archive": { items: { says: items }, keepDecisions: { label: t("archiving.keep") }, worktrees: { label: tHealth("worktrees.title"), says: worktrees } },
    "shifts.archive": { choices: { label: t("archiving.choices"), says: each(ofShift, "; ") } },
  };
};

/** One argument as the card shows it; its text is empty when it adds nothing. */
interface SaidArgument {
  readonly label: string;
  readonly text: string;
}

/** Says an argument of an action in the person's words, by what it means in that action; one the app has no words for reads under its own name, as it is. `names` are those of the records the arguments mention. */
export const useArgumentWords = (projectId: string | null, names: Readonly<Record<string, string>>): ((key: string, name: string, args: Args) => SaidArgument) => {
  const { t } = useTranslation(NAMESPACES.approval);
  const values = useValueWords(projectId, names);
  const shared = useSharedWordings(values);
  const ofCouncils = useCouncilWordings(values);
  const ofPlans = usePlanWordings(values);
  const ofChats = useChatWordings(values);
  const ofArchiving = useArchiveWordings(values);
  const ofTheApp = useAppWordings(values);
  // What an argument means in one action goes over what it means in the actions around it.
  const families = Object.entries({ ...ofCouncils, ...ofPlans, ...ofChats, ...ofArchiving, ...ofTheApp });
  return (key, name, args) => {
    const wording = families.reduce<Wording>((found, [start, wordings]) => (key.startsWith(start) ? { ...found, ...wordings[name] } : found), shared[name] ?? {});
    const fact = isFact(name) ? name : FACT_OF[name];
    const value = args[name];
    return {
      label: wording.label ?? (fact === undefined ? spaced(name) : t(`facts.${fact}`)),
      text: wording.says?.(value, args) ?? (values.plainly(value) || NOTHING),
    };
  };
};
