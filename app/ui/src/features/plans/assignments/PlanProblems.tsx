import type { AssignmentProblem, MisreadLine, Plan, PlanAgent, PlanPlace, Seat } from "@contracts/plans";
import { ASSIGNMENT_ORIGINS, ITEM_STATES, NO_CHARACTER, PLAN_PLACES } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Button, Group, Stack, Text } from "@mantine/core";
import { useFormat } from "@shared/format";
import { flagOf } from "@shared/agents/model-choices";
import { ModelFlag } from "@shared/agents/ModelFlag";
import { useAgents } from "@shared/agents/use-agents";
import { useCharacterLookup } from "@shared/characters/characters";
import { useModelPreferences } from "@shared/settings/use-settings";
import { StateView } from "@shared/ui/StateView";
import { IconAlertCircle } from "@tabler/icons-react";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { UnreadLine } from "./AssignmentRow";
import { usePlanInHand } from "./context";
import { unknownRepositories } from "./ItemRepositories";
import { lineFrom, type LineRef, reviewerSaid, sameLine, saidAt, widerThan } from "./lines";
import { actingAs, switching } from "./said";
import { useLine } from "./use-line";
import { seatOfAgent, useAgentWords } from "./use-words";

/** An agent, a character or a skill the line asks for, which is not there to use. */
interface MissingPart {
  readonly kind: "part";
  readonly line: LineRef;
  readonly problem: AssignmentProblem;
  readonly agent: PlanAgent;
}

/** A model its agent does not offer. */
interface GoneModel {
  readonly kind: "seat";
  readonly line: LineRef;
  readonly seat: Seat;
}

type Found = MissingPart | GoneModel;

/** The line to change for a problem: a skill the character has by itself is switched off where the character is named. */
const lineOf = (plan: Plan, agent: PlanAgent, problem: AssignmentProblem): LineRef =>
  lineFrom(plan, agent, problem.from === ASSIGNMENT_ORIGINS.character ? (agent.character?.from ?? ASSIGNMENT_ORIGINS.assignment) : problem.from);

const subjectOf = (found: Found): string => {
  if (found.kind === "seat") return JSON.stringify(found.seat);
  if ("host" in found.problem) return found.problem.host;
  return JSON.stringify("skill" in found.problem ? found.problem.skill : found.problem.character.id);
};

/** Everything that stands in the way of who a plan names, each once for the line that says it. */
const useAgentProblems = (): readonly Found[] => {
  const { plan, agents = [] } = usePlanInHand();
  const { agents: hosts } = useAgents();
  const preferences = useModelPreferences();
  const found = agents.flatMap((agent): readonly Found[] => {
    const seat = seatOfAgent(agent);
    const from = agent.model?.from === ASSIGNMENT_ORIGINS.character ? agent.character?.from : agent.host?.from;
    const isPlans = from !== undefined && from !== ASSIGNMENT_ORIGINS.project;
    const gone: readonly Found[] = seat !== null && flagOf(hosts, preferences, seat) !== null ? [{ kind: "seat", line: lineFrom(plan, agent, isPlans ? from : ASSIGNMENT_ORIGINS.assignment), seat }] : [];
    return [...agent.problems.map((problem): Found => ({ kind: "part", line: lineOf(plan, agent, problem), problem, agent })), ...gone];
  });
  return found.filter((each, at) => found.findIndex((other) => other.kind === each.kind && sameLine(other.line, each.line) && subjectOf(other) === subjectOf(each)) === at);
};

/**
 * Everything to settle before a start: who the plan names and cannot have, the lines nobody can
 * read, the competitions that can find no winner and the items that name a repository the project
 * does not work in.
 */
export const usePlanProblems = (misread: readonly MisreadLine[]) => {
  const { plan } = usePlanInHand();
  const agents = useAgentProblems();
  const open = plan.items.filter((item) => item.state === ITEM_STATES.open);
  const judging = open.flatMap(({ number, competition }) => (competition?.unworkable == null ? [] : [{ item: number, why: competition.unworkable }]));
  const repositories = open.flatMap((item) => {
    const names = unknownRepositories(plan, item);
    return names.length === 0 ? [] : [{ item: item.number, names }];
  });
  return { agents, misread, judging, repositories, none: agents.length + misread.length + judging.length + repositories.length === 0 };
};

/** Where a click on a problem leads: the fields of a line, or the repositories of an item. */
export type ProblemPlace = LineRef | { readonly repositories: number };

const Row = ({ who, text, children }: Readonly<{ who: string; text: ReactNode; children?: ReactNode }>) => (
  <Group gap="sm" wrap="nowrap" align="flex-start" data-testid="plan-problem">
    <IconAlertCircle size={18} color="var(--mantine-color-orange-text)" style={{ flex: "none", marginTop: 2 }} aria-hidden />
    <Group gap="xs" justify="space-between" style={{ flex: 1, minInlineSize: 0 }}>
      <Stack gap={0} style={{ flex: "1 1 16rem", minInlineSize: 0 }}>
        <Text size="sm" fw={500}>{who}</Text>
        {text}
      </Stack>
      <Group gap={4}>{children}</Group>
    </Group>
  </Group>
);

/** The place a plan's line is about, by the word it opens with. */
const LINE_PLACES: Readonly<Record<string, PlanPlace>> = { Main: PLAN_PLACES.coordinator, Builders: PLAN_PLACES.anyBuilder, Builder: PLAN_PLACES.builder, Review: PLAN_PLACES.reviewer, Reviewing: PLAN_PLACES.reviewer, Fallback: PLAN_PLACES.fallback, Candidates: PLAN_PLACES.candidate, Judge: PLAN_PLACES.judge };

/** Each problem with the clicks that solve it: another choice, or the part that is missing taken off. Nothing is replaced by itself. */
export const PlanProblems = ({ misread, onPick }: Readonly<{ misread: readonly MisreadLine[]; /** Opens the fields of a line. */ onPick: (place: ProblemPlace) => void }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const format = useFormat();
  const { projectId, plan } = usePlanInHand();
  const words = useAgentWords(projectId);
  const lookup = useCharacterLookup();
  const { write, pending, problem: failed } = useLine(projectId, plan);
  const problems = usePlanProblems(misread);
  if (problems.none) return null;
  const who = (line: LineRef): string => {
    if (!("item" in line)) return words.role(line);
    return line.item === null ? t("agents.everyItem", { role: words.role(line) }) : t("agents.onItem", { role: words.role(line), item: line.item });
  };
  const clear = ({ line, problem, agent }: MissingPart) => {
    if ("host" in problem) return;
    const own = reviewerSaid(saidAt(plan, line));
    if ("skill" in problem) {
      const id = agent.character?.value;
      const character = lookup(id === undefined || id === NO_CHARACTER ? null : id.id);
      write(line, switching([own, ...widerThan(plan, line)], character, problem.skill, false));
      return;
    }
    write(line, actingAs(own, undefined) ?? (line.place === PLAN_PLACES.anyBuilder || line.place === PLAN_PLACES.judge ? { character: NO_CHARACTER } : null));
  };
  const onItem = (item: number, what: string) => t("agents.onItem", { item, role: what });
  const choose = (who: string, place: ProblemPlace) => (
    <Button size="compact-xs" variant="light" aria-label={`${t("agents.problems.choose")}: ${who}`} onClick={() => { onPick(place); }}>
      {t("agents.problems.choose")}
    </Button>
  );
  /** The line nobody could read, where its place has fields to write it again. */
  const placeOf = ({ item, line, entry }: MisreadLine): LineRef | null => {
    const place = Object.entries(LINE_PLACES).find(([word]) => word === line)?.[1];
    if (place === undefined) return null;
    if (place === PLAN_PLACES.coordinator) return { place };
    if (place === PLAN_PLACES.anyBuilder) return entry === null ? null : { place, entry };
    if (place === PLAN_PLACES.builder) return { place, item };
    if (place === PLAN_PLACES.reviewer || place === PLAN_PLACES.fallback) return { place, item, entry: entry ?? 1 };
    return item === null ? null : { place, item, entry: entry ?? 1 };
  };
  const clearWords = (problem: AssignmentProblem) => ("skill" in problem ? t("agents.problems.switchOff") : t("agents.problems.clear"));
  return (
    <Stack gap="sm" data-testid="plan-problems">
      {problems.agents.map((each) => (
        <Row
          key={`${each.kind}-${JSON.stringify(each.line)}-${subjectOf(each)}`}
          who={who(each.line)}
          text={each.kind === "part" ? <Text size="sm" c="dimmed">{words.problem(each.problem)}</Text> : <ModelFlag seat={each.seat} />}
        >
          {choose(who(each.line), each.line)}
          {each.kind === "part" && !("host" in each.problem) && (
            <Button size="compact-xs" variant="subtle" disabled={pending} aria-label={`${clearWords(each.problem)}: ${who(each.line)}`} onClick={() => { clear(each); }}>
              {clearWords(each.problem)}
            </Button>
          )}
        </Row>
      ))}
      {misread.map((line) => {
        const place = placeOf(line);
        const unnamed = line.item === null ? t("agents.misread.plan", { line: line.line }) : t("agents.misread.item", { line: line.line, item: line.item });
        const named = place === null ? unnamed : who(place);
        return (
          <Row key={`${String(line.item)}-${line.line}-${String(line.entry)}`} who={named} text={<UnreadLine unread={line} />}>
            {place !== null && choose(named, place)}
          </Row>
        );
      })}
      {problems.judging.map(({ item, why }) => {
        const named = onItem(item, t("competition.strategy.label"));
        return (
          <Row key={`judging-${String(item)}`} who={named} text={<Text size="sm" c="dimmed">{t(`competition.unworkable.${why.kind}`, { words: why.words ?? "" })}</Text>}>
            {choose(named, { place: PLAN_PLACES.judge, item, entry: 1 })}
          </Row>
        );
      })}
      {problems.repositories.map(({ item, names }) => {
        const named = onItem(item, t("repositories.label"));
        return (
          <Row key={`repositories-${String(item)}`} who={named} text={<Text size="sm" c="dimmed">{t("repositories.unknown", { names: format.names(names) })}</Text>}>
            {choose(named, { repositories: item })}
          </Row>
        );
      })}
      {failed !== null && <StateView state={{ kind: "failed", message: failed }} />}
    </Stack>
  );
};
