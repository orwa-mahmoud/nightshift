import type { PlanAgent, ReviewAssignment, UnreadWords } from "@contracts/plans";
import { ASSIGNMENT_ORIGINS, NO_CHARACTER, PLAN_PLACES, REVIEW_CHOICES } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { ActionIcon, Button, Code, Group, Stack, Text, Tooltip } from "@mantine/core";
import { flagOf } from "@shared/agents/model-choices";
import { useAgents } from "@shared/agents/use-agents";
import { CharacterAvatar, useCharacterLookup, usePlainView } from "@shared/characters/characters";
import { useModelPreferences } from "@shared/settings/use-settings";
import { StateView } from "@shared/ui/StateView";
import { IconAlertCircle, IconX } from "@tabler/icons-react";
import { type ReactNode, useState } from "react";
import { useTranslation } from "react-i18next";
import { AssignmentFields } from "./AssignmentFields";
import { modelRoleOf, useAgentAt, usePlanInHand } from "./context";
import classes from "./assignments.module.css";
import { type LineRef, reviewerSaid, saidAt, widerThan } from "./lines";
import { characterSaid, namedIn, seatSaid } from "./said";
import { useLine } from "./use-line";
import { seatOfAgent, useAgentWords } from "./use-words";

/** The candidate an item's own Builder makes, which says who that Builder is in a competition. */
const useUnnamedCandidate = (line: LineRef) => {
  const { plan, agents = [] } = usePlanInHand();
  if (line.place !== PLAN_PLACES.builder || line.item === null) return undefined;
  const candidates = plan.items.find((item) => item.number === line.item)?.competition?.candidates ?? [];
  const open = candidates.indexOf(null) + 1;
  return open === 0 ? undefined : agents.find((agent) => agent.place === PLAN_PLACES.candidate && agent.item === line.item && agent.number === open);
};

/** Whether something stands in the way of who works at a line: its agent, its model, its character or a skill. */
const useTroubled = (agent: PlanAgent | undefined, said: ReviewAssignment | null): boolean => {
  const { agents: hosts } = useAgents();
  const preferences = useModelPreferences();
  const seat = agent === undefined ? seatSaid(reviewerSaid(said)) : seatOfAgent(agent);
  return (agent?.problems.length ?? 0) > 0 || flagOf(hosts, preferences, seat) !== null;
};

/** A line nobody can read, as it is written, with what is wrong with it. */
export const UnreadLine = ({ unread }: Readonly<{ unread: UnreadWords }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  return (
    <Stack gap={0} data-testid="unread-line">
      <Group gap={6} wrap="nowrap" align="flex-start">
        <IconAlertCircle size={16} color="var(--mantine-color-orange-text)" style={{ flex: "none", marginTop: 2 }} aria-hidden />
        <Code style={{ overflowWrap: "anywhere" }}><bdi>{unread.words}</bdi></Code>
      </Group>
      <Text size="xs" c="dimmed">{t("agents.misread.why")} <bdi dir="ltr">{unread.why}</bdi></Text>
    </Stack>
  );
};

/** Who works at a line in the end, in one line: the agent and model, the character, and how many skills it has. */
export const AssignmentSummary = ({ line, said }: Readonly<{ line: LineRef; said: ReviewAssignment | null }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { projectId, plan } = usePlanInHand();
  const placed = useAgentAt(line);
  const unnamedCandidate = useUnnamedCandidate(line);
  const agent = placed ?? unnamedCandidate;
  const words = useAgentWords(projectId);
  const lookup = useCharacterLookup();
  const plain = usePlainView();
  const troubled = useTroubled(agent, said);
  if (said === REVIEW_CHOICES.none) return <Text size="sm" c="dimmed">{t("reviewNone")}</Text>;
  const own = reviewerSaid(said);
  if (own?.unread !== undefined) return <UnreadLine unread={own.unread} />;
  const seat = agent === undefined ? seatSaid(own) : seatOfAgent(agent);
  const chosen = agent?.character?.value ?? characterSaid([own, ...widerThan(plan, line)]);
  const character = namedIn(chosen);
  const item = line.place === PLAN_PLACES.builder && line.item !== null ? plan.items.find((each) => each.number === line.item) : undefined;
  /** Who it is when neither the line nor a wider one names an agent. */
  const unnamed = (): string => {
    if (item?.competition?.candidates.every((each) => each !== null) === true) return t("competition.everyNamed");
    if (line.place === PLAN_PLACES.coordinator) return t("agents.startersChoice");
    if (agent !== undefined || own !== null) return t("agents.coordinatorsChoice");
    if (line.place === PLAN_PLACES.reviewer) return t("agents.nobodyReviews");
    if (item === undefined) return t("agents.noOne");
    return t(item.assigned.coordinator > 0 ? "agents.coordinatorBuilds" : "agents.oneOfTheBuilders");
  };
  const inherits = agent !== undefined && agent.host?.from !== ASSIGNMENT_ORIGINS.assignment;
  return (
    <Group gap={8} style={{ minInlineSize: 0, rowGap: 2 }} data-testid="assignment-summary">
      {!plain && character !== null && (
        <Group gap={6} wrap="nowrap">
          <CharacterAvatar character={{ name: character.name, avatar: lookup(character.id)?.avatar ?? "" }} />
          <Text size="sm" fw={500}><bdi>{character.name}</bdi></Text>
        </Group>
      )}
      <Text size="sm" {...(inherits || seat === null ? { c: "dimmed" } : {})}>
        {seat === null ? unnamed() : words.nameOf(seat)}
      </Text>
      {seat !== null && agent?.host?.from === ASSIGNMENT_ORIGINS.coordinator && <Text size="xs" c="dimmed">{t("agents.asCoordinator")}</Text>}
      {troubled && <IconAlertCircle size={16} color="var(--mantine-color-orange-text)" style={{ flex: "none" }} role="img" aria-label={t("agents.troubled")} data-testid="assignment-troubled"><title>{t("agents.troubled")}</title></IconAlertCircle>}
      {!plain && chosen === NO_CHARACTER && <Text size="xs" c="dimmed">{t("agents.noCharacter")}</Text>}
      {!plain && agent !== undefined && agent.skills.length > 0 && <Text size="xs" c="dimmed">{t("agents.skills.count", { count: agent.skills.length })}</Text>}
    </Group>
  );
};

/** One agent of a plan: who it is in one line, what stands in its way, and on demand the fields that change it. */
export const AssignmentRow = ({ line, label, onRemove, keptBecause, needsAgent = false, offersNobody = false, openAsk, children }: Readonly<{
  line: LineRef;
  /** The role, when the place alone does not name it. */
  label?: string;
  /** Takes the entry off its list. */
  onRemove?: () => void;
  /** Why it cannot be taken off now; said on the button that would. */
  keptBecause?: string | undefined;
  needsAgent?: boolean;
  offersNobody?: boolean;
  /** Grows each time something elsewhere asks for these fields. */
  openAsk?: number;
  children?: ReactNode;
}>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { t: tCommon } = useTranslation();
  const { projectId, plan, choices } = usePlanInHand();
  const words = useAgentWords(projectId);
  const agent = useAgentAt(line);
  const { write, pending, problem } = useLine(projectId, plan);
  const [opened, setOpened] = useState(false);
  const [answered, setAnswered] = useState<number | undefined>(undefined);
  if (openAsk !== answered) {
    setAnswered(openAsk);
    if (openAsk !== undefined) setOpened(true);
  }
  const said = saidAt(plan, line);
  const name = label ?? words.role(line);
  return (
    <Stack gap={6} className={classes.row} role="group" aria-label={name} data-testid="assignment" data-place={line.place}>
      <Group justify="space-between" wrap="nowrap" gap="sm" align="flex-start">
        <div className={classes.who}>
          <Text size="sm" c="dimmed" className={classes.role}>{name}</Text>
          <Group gap="xs">
            {children}
            <AssignmentSummary line={line} said={said} />
          </Group>
        </div>
        <Group gap={2} wrap="nowrap" style={{ flex: "none" }}>
          <Button size="compact-xs" variant="subtle" aria-expanded={opened} aria-label={`${opened ? tCommon("actions.close") : t("changeRoles")}: ${name}`} onClick={() => { setOpened(!opened); }}>
            {opened ? tCommon("actions.close") : t("changeRoles")}
          </Button>
          {onRemove !== undefined && (
            <Tooltip label={keptBecause} disabled={keptBecause === undefined} multiline maw={260} withinPortal>
              <ActionIcon variant="subtle" size="sm" color="gray" disabled={pending} {...(keptBecause === undefined ? {} : { "data-disabled": true, "aria-disabled": true })} aria-label={keptBecause === undefined ? t("agents.remove", { name }) : `${t("agents.remove", { name })}. ${keptBecause}`} onClick={() => { if (keptBecause === undefined) onRemove(); }}>
                <IconX size={14} />
              </ActionIcon>
            </Tooltip>
          )}
        </Group>
      </Group>
      {(agent?.problems ?? []).map((each) => (
        <Group key={words.problem(each)} gap={6} wrap="nowrap" align="flex-start" data-testid="assignment-problem">
          <IconAlertCircle size={16} color="var(--mantine-color-orange-text)" style={{ flex: "none", marginTop: 2 }} aria-hidden />
          <Text size="xs">{words.problem(each)}</Text>
        </Group>
      ))}
      {opened && (
        <AssignmentFields projectId={projectId} name={name} said={said} wider={widerThan(plan, line)} agent={agent} unset={line.place === PLAN_PLACES.reviewer && agent === undefined ? t("agents.nobodyReviews") : words.inherited(agent)} choices={choices[modelRoleOf(line.place)]} needsAgent={needsAgent} offersNobody={offersNobody} disabled={pending} skillsElsewhere={line.place === PLAN_PLACES.coordinator} onChange={(next) => { write(line, next); }} />
      )}
      {problem !== null && <StateView state={{ kind: "failed", message: problem }} />}
    </Stack>
  );
};
