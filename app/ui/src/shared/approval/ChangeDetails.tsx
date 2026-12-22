import type { HeldCall } from "@contracts/catalog";
import type { Assignment, ShiftChecks, ShiftQuestions } from "@contracts/plans";
import { NO_CHARACTER, REVIEW_CHOICES } from "@contracts/plans";
import { COMPETITION_PACES } from "@contracts/shifts";
import { STRATEGIES } from "@contracts/timeline";
import { seatOf } from "@contracts/agents";
import { DRAFT_KINDS } from "@contracts/drafts";
import { RECORDS_WAYS } from "@contracts/projects";
import { NAMESPACES } from "@core/constants";
import { ScrollArea, Stack, Text } from "@mantine/core";
import { useAssignmentName } from "@shared/agents/use-assignment-name";
import { useAgentTitle } from "@shared/agents/use-agents";
import { useSeatName } from "@shared/agents/use-seat-name";
import { isRecord } from "@shared/catalog/arguments";
import { useCharacterLookup } from "@shared/characters/characters";
import { ANSWERS } from "@shared/decisions/answer";
import { useChangeWords } from "@shared/delegation/change-words";
import { modelNameOf } from "@shared/models/models";
import { projectById, useProjects } from "@shared/projects/use-projects";
import { useShiftLines } from "@shared/records/shift-lines";
import { useTranslation } from "react-i18next";
import { NAMES_A_RECORD, shiftOf } from "./about";
import classes from "./approval.module.css";
import { useShiftTarget } from "./shift-target";

/** The arguments with a name of their own in the card; another shows under the name it has, as words. */
const FACTS = ["answer", "note", "plan", "priority", "tags", "title", "what", "verify", "evidence", "commit", "commands", "checks", "questions", "hours", "coordinator", "builders", "seat", "heading", "place", "builder", "review", "fallback", "count", "pace", "groupSize", "candidates", "judge", "strategy", "names", "body", "text", "reason", "instructions", "prompt", "branch", "host", "model", "name", "computer", "path", "as", "trustFolder", "kind", "effort", "character", "way", "folder", "shareLink", "recordsFolder"] as const;
type FactName = (typeof FACTS)[number];
const spaced = (name: string): string => name.replaceAll(/[A-Z]/g, (letter) => ` ${letter.toLowerCase()}`).replace(/^./, (letter) => letter.toUpperCase());
const isFact = (name: string): name is FactName => (FACTS as readonly string[]).includes(name);

/** An argument's value as a person reads it: words, a list between commas, or the parts of what nests. */
const readable = (value: unknown): string => {
  if (Array.isArray(value)) return value.map(readable).join(", ");
  if (typeof value === "object" && value !== null) return Object.values(value).map(readable).filter((part) => part !== "").join(" · ");
  return typeof value === "string" || typeof value === "number" || typeof value === "boolean" ? String(value) : "";
};

const isAnswer = (value: unknown): value is (typeof ANSWERS)[number] => (ANSWERS as readonly unknown[]).includes(value);

/** Says an argument's value: a choice the app has words for, in those words; any other as it is. */
const useArgumentWords = (projectId: string | null) => {
  const { t } = useTranslation(NAMESPACES.approval);
  const { t: tDecisions } = useTranslation(NAMESPACES.decisions);
  const { t: tPlans } = useTranslation(NAMESPACES.plans);
  const { t: tDrafts } = useTranslation(NAMESPACES.drafts);
  const { t: tProjects } = useTranslation(NAMESPACES.projects);
  const characterOf = useCharacterLookup();
  const assignmentName = useAssignmentName(projectId ?? undefined);
  const lines = useShiftLines();
  const nameOf = useSeatName(projectId ?? undefined);
  const titleOf = useAgentTitle();
  /** An agent and its model by the names the pickers give them. */
  const seatWords = (value: unknown): string => {
    const seat = typeof value === "string" ? seatOf(value) : null;
    return seat === null ? readable(value) : nameOf(seat);
  };
  /** Who a line of a plan names: the agent, the character by name and the skills it switches. */
  const agentWords = (value: unknown): string => {
    if (value === null) return "—";
    if (value === REVIEW_CHOICES.none) return tPlans("reviewNone");
    if (!isRecord(value)) return seatWords(value);
    const said = value as Assignment;
    const id: unknown = value.character;
    const character = typeof id === "string" && id !== NO_CHARACTER ? { id, name: characterOf(id)?.name ?? id } : said.character;
    const skills = (said.skills ?? []).map((skill) => `${skill.on ? "+" : "−"} ${skill.key}`);
    return [assignmentName(character === undefined ? said : { ...said, character }), ...skills].join(" · ");
  };
  const listWords = (value: unknown): string | null => (Array.isArray(value) ? value.map((each) => agentWords(each)).join("; ") : null);
  const builderWords = (value: Readonly<Record<string, unknown>>): string => {
    const seats = Array.isArray(value.seats) ? value.seats.filter(isRecord) : [];
    return lines.helpers(Number(value.atOnce), seats.map((each) => `${String(each.count)} × ${agentWords(each.seat)}.`));
  };
  const judgeWords = (value: Readonly<Record<string, unknown>>): string =>
    [...(value.coordinator === true ? [tPlans("agents.places.coordinator")] : []), ...(Array.isArray(value.agents) ? value.agents.map((each) => agentWords(each)) : []), ...(value.person === true ? [tPlans("competition.you")] : [])].join("; ");
  const words = new Map<string, (value: unknown) => string | null>([
    ["answer", (value) => (isAnswer(value) ? tDecisions(`answer.${value}`) : null)],
    ["checks", (value) => (isRecord(value) ? lines.checks({ count: null, ...value } as ShiftChecks) : null)],
    ["questions", (value) => (isRecord(value) ? lines.questions({ minutes: null, onTimeout: "default", ...value } as ShiftQuestions) : null)],
    ["builders", (value) => (isRecord(value) ? builderWords(value) : null)],
    ["coordinator", agentWords],
    ["builder", agentWords],
    ["review", agentWords],
    ["candidates", listWords],
    ["judge", (value) => (isRecord(value) ? judgeWords(value) : null)],
    ["strategy", (value) => { const strategy = Object.values(STRATEGIES).find((each) => each === value); return strategy === undefined ? null : tPlans(`competition.strategy.${strategy}.name`); }],
    ["pace", (value) => { const pace = Object.values(COMPETITION_PACES).find((each) => each === value); return pace === undefined ? null : tPlans(`competition.pace.${pace}`); }],
    ["kind", (value) => { const kind = Object.values(DRAFT_KINDS).find((each) => each === value); return kind === undefined ? null : tDrafts(`kind.${kind}`); }],
    ["character", (value) => (typeof value === "string" ? (characterOf(value)?.name ?? value) : null)],
    ["seat", seatWords],
    ["host", (value) => (typeof value === "string" ? titleOf(value) : null)],
    ["model", (value) => (typeof value === "string" ? modelNameOf(value) : null)],
    ["fallback", (value) => (typeof value === "string" ? value.split(";").map((each) => seatWords(each.trim())).join(", ") : listWords(value))],
    ["way", (value) => { const way = Object.values(RECORDS_WAYS).find((each) => each === value); return way === undefined ? null : tProjects(`records.ways.${way}.label`); }],
    ["shareLink", (value) => (value === true ? tProjects("records.share.label") : "")],
    ["trustFolder", (value) => (value === true ? t("trusts") : "")],
    ["hours", (value) => (typeof value === "number" ? lines.hours(value) : null)],
  ]);
  return (name: string, value: unknown): string => words.get(name)?.(value) ?? readable(value);
};

/** What a call would change, in the person's words: what it does, the record by its title, its project, and each thing said. */
export const ChangeDetails = ({ ask }: Readonly<{ ask: Pick<HeldCall, "call" | "descriptor" | "about"> }>) => {
  const { t } = useTranslation(NAMESPACES.approval);
  const says = useChangeWords();
  const projects = useProjects();
  const ShiftTarget = useShiftTarget();
  const { call, descriptor, about } = ask;
  const { projectId } = about;
  const shiftId = shiftOf(call, descriptor);
  const does = says(call.key, descriptor.description, about.records.length > 0);
  const project = projectId === null ? undefined : projectById(projects.data, projectId)?.name;
  // A revision only guards the change: it tells a person nothing.
  const named = new Set([...NAMES_A_RECORD, "projectId", "shiftId", "revision"]);
  const inWords = useArgumentWords(projectId);
  const facts = Object.entries(call.args).flatMap(([name, value]) => {
    const text = inWords(name, value);
    return named.has(name) || text === "" ? [] : [{ label: isFact(name) ? t(`facts.${name}`) : spaced(name), text }];
  });
  return (
    <Stack gap="xs">
      {projectId !== null && shiftId !== null ? <ShiftTarget projectId={projectId} shiftId={shiftId} action={call.key} does={does} /> : <Text fw={600}>{does}</Text>}
      {about.records.map((name) => (
        <Text key={name} className={classes.record} data-testid="approval-record">
          <bdi>{name}</bdi>
        </Text>
      ))}
      <ScrollArea.Autosize mah={220} type="auto">
        <dl className={classes.facts}>
          {project !== undefined && (
            <>
              <dt>{t("facts.project")}</dt>
              <dd><bdi>{project}</bdi></dd>
            </>
          )}
          {facts.map((fact) => (
            <div key={fact.label} className={classes.fact}>
              <dt>{fact.label}</dt>
              <dd><bdi>{fact.text}</bdi></dd>
            </div>
          ))}
        </dl>
      </ScrollArea.Autosize>
    </Stack>
  );
};
