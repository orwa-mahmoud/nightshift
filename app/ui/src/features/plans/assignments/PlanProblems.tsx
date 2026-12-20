import type { AssignmentProblem, MisreadLine, Plan, PlanAgent, Seat } from "@contracts/plans";
import { ASSIGNMENT_ORIGINS, ASSIGNMENT_PROBLEMS, NO_CHARACTER, PLAN_PLACES } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Button, Group, Stack, Text } from "@mantine/core";
import { flagOf } from "@shared/agents/model-choices";
import { ModelFlag } from "@shared/agents/ModelFlag";
import { AGENT_STANDINGS, standingOf, useAgents } from "@shared/agents/use-agents";
import { useCharacterLookup } from "@shared/characters/characters";
import { useModelPreferences } from "@shared/settings/use-settings";
import { StateView } from "@shared/ui/StateView";
import { IconAlertCircle } from "@tabler/icons-react";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { usePlanInHand } from "./context";
import { lineFrom, type LineRef, reviewerSaid, sameLine, saidAt, widerThan } from "./lines";
import { actingAs, switching } from "./said";
import { useLine } from "./use-line";
import { seatOfAgent, useAgentWords } from "./use-words";

/** A character or a skill the line asks for, which is not there to use. */
interface MissingPart {
  readonly kind: "part";
  readonly line: LineRef;
  readonly problem: AssignmentProblem;
  readonly agent: PlanAgent;
}

/** An agent that is not installed, or a model it does not offer. */
interface Unusable {
  readonly kind: "seat";
  readonly line: LineRef;
  readonly seat: Seat;
  readonly gone: boolean;
}

type Found = MissingPart | Unusable;

/** The line to change for a problem: a skill the character has by itself is switched off where the character is named. */
const lineOf = (plan: Plan, agent: PlanAgent, problem: AssignmentProblem): LineRef =>
  lineFrom(plan, agent, problem.from === ASSIGNMENT_ORIGINS.character ? (agent.character?.from ?? ASSIGNMENT_ORIGINS.assignment) : problem.from);

const subjectOf = (found: Found): string => (found.kind === "seat" ? JSON.stringify(found.seat) : JSON.stringify(found.problem.kind === ASSIGNMENT_PROBLEMS.missingSkill ? found.problem.skill : found.problem.character.id));

/**
 * Everything that stands in the way of who a plan names, each once for the line that says it: a
 * character or a skill that is missing, a model its agent does not offer, and a line that cannot
 * be read.
 */
export const usePlanProblems = (): readonly Found[] => {
  const { plan, agents = [] } = usePlanInHand();
  const { agents: hosts } = useAgents();
  const preferences = useModelPreferences();
  const found = agents.flatMap((agent): readonly Found[] => {
    const seat = seatOfAgent(agent);
    const host = seat === null ? undefined : hosts.find((each) => each.host === seat.host);
    const gone = host !== undefined && standingOf(host) === AGENT_STANDINGS.missing;
    const from = agent.model?.from === ASSIGNMENT_ORIGINS.character ? agent.character?.from : agent.host?.from;
    const isPlans = from !== undefined && from !== ASSIGNMENT_ORIGINS.project;
    const unusable: readonly Found[] = seat !== null && (gone || flagOf(hosts, preferences, seat) !== null) ? [{ kind: "seat", line: lineFrom(plan, agent, isPlans ? from : ASSIGNMENT_ORIGINS.assignment), seat, gone }] : [];
    return [...agent.problems.map((problem): Found => ({ kind: "part", line: lineOf(plan, agent, problem), problem, agent })), ...unusable];
  });
  return found.filter((each, at) => found.findIndex((other) => other.kind === each.kind && sameLine(other.line, each.line) && subjectOf(other) === subjectOf(each)) === at);
};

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

/** Each problem with the clicks that solve it: another choice, or the part that is missing taken off. Nothing is replaced by itself. */
export const PlanProblems = ({ misread, onPick }: Readonly<{ misread: readonly MisreadLine[]; /** Opens the fields of a line. */ onPick: (line: LineRef) => void }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { projectId, plan } = usePlanInHand();
  const words = useAgentWords(projectId);
  const lookup = useCharacterLookup();
  const { write, pending, problem: failed } = useLine(projectId, plan);
  const found = usePlanProblems();
  if (found.length === 0 && misread.length === 0) return null;
  const who = (line: LineRef): string => {
    if (!("item" in line)) return words.role(line);
    return line.item === null ? t("agents.everyItem", { role: words.role(line) }) : t("agents.onItem", { role: words.role(line), item: line.item });
  };
  const clear = ({ line, problem, agent }: MissingPart) => {
    const own = reviewerSaid(saidAt(plan, line));
    if (problem.kind === ASSIGNMENT_PROBLEMS.missingSkill) {
      const id = agent.character?.value;
      const character = lookup(id === undefined || id === NO_CHARACTER ? null : id.id);
      write(line, switching([own, ...widerThan(plan, line)], character, problem.skill, false));
      return;
    }
    write(line, actingAs(own, undefined) ?? (line.place === PLAN_PLACES.anyBuilder || line.place === PLAN_PLACES.judge ? { character: NO_CHARACTER } : null));
  };
  const clearWords = (problem: AssignmentProblem) => (problem.kind === ASSIGNMENT_PROBLEMS.missingSkill ? t("agents.problems.switchOff") : t("agents.problems.clear"));
  return (
    <Stack gap="sm" data-testid="plan-problems">
      {found.map((each) => (
        <Row
          key={`${each.kind}-${JSON.stringify(each.line)}-${subjectOf(each)}`}
          who={who(each.line)}
          text={each.kind === "part" ? <Text size="sm" c="dimmed">{words.problem(each.problem)}</Text> : each.gone ? <Text size="sm" c="dimmed">{t("agents.problems.host", { agent: words.nameOf({ host: each.seat.host }) })}</Text> : <ModelFlag seat={each.seat} />}
        >
          <Button size="compact-xs" variant="light" aria-label={`${t("agents.problems.choose")}: ${who(each.line)}`} onClick={() => { onPick(each.line); }}>
            {t("agents.problems.choose")}
          </Button>
          {each.kind === "part" && (
            <Button size="compact-xs" variant="subtle" disabled={pending} aria-label={`${clearWords(each.problem)}: ${who(each.line)}`} onClick={() => { clear(each); }}>
              {clearWords(each.problem)}
            </Button>
          )}
        </Row>
      ))}
      {misread.map((line) => (
        <Row key={`${String(line.item)}-${line.line}-${line.why}`} who={line.item === null ? t("agents.misread.plan", { line: line.line }) : t("agents.misread.item", { line: line.line, item: line.item })} text={<Text size="sm" c="dimmed">{t("agents.misread.why")} <bdi dir="ltr">{line.why}</bdi></Text>} />
      ))}
      {failed !== null && <StateView state={{ kind: "failed", message: failed }} />}
    </Stack>
  );
};
