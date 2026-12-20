import type { ReviewAssignment } from "@contracts/plans";
import { ASSIGNMENT_ORIGINS, NO_CHARACTER, PLAN_PLACES, REVIEW_CHOICES } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { ActionIcon, Button, Group, Stack, Text } from "@mantine/core";
import { CharacterAvatar, useCharacterLookup, usePlainView } from "@shared/characters/characters";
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

/** Who works at a line in the end, in one line: the agent and model, the character, and how many skills it has. */
export const AssignmentSummary = ({ line, said }: Readonly<{ line: LineRef; said: ReviewAssignment | null }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { projectId, plan } = usePlanInHand();
  const agent = useAgentAt(line);
  const words = useAgentWords(projectId);
  const lookup = useCharacterLookup();
  const plain = usePlainView();
  if (said === REVIEW_CHOICES.none) return <Text size="sm" c="dimmed">{t("reviewNone")}</Text>;
  const own = reviewerSaid(said);
  const seat = agent === undefined ? seatSaid(own) : seatOfAgent(agent);
  const chosen = agent?.character?.value ?? characterSaid([own, ...widerThan(plan, line)]);
  const character = namedIn(chosen);
  const item = line.place === PLAN_PLACES.builder && line.item !== null ? plan.items.find((each) => each.number === line.item) : undefined;
  /** Who it is when neither the line nor a wider one names an agent. */
  const unnamed = (): string => {
    if (agent !== undefined || own !== null) return t("agents.coordinatorsChoice");
    if (item === undefined) return t(line.place === PLAN_PLACES.coordinator ? "agents.startersChoice" : "inherit");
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
      {!plain && chosen === NO_CHARACTER && <Text size="xs" c="dimmed">{t("agents.noCharacter")}</Text>}
      {!plain && agent !== undefined && agent.skills.length > 0 && <Text size="xs" c="dimmed">{t("agents.skills.count", { count: agent.skills.length })}</Text>}
    </Group>
  );
};

/** One agent of a plan: who it is in one line, what stands in its way, and on demand the fields that change it. */
export const AssignmentRow = ({ line, label, onRemove, needsAgent = false, offersNobody = false, openAsk, children }: Readonly<{
  line: LineRef;
  /** The role, when the place alone does not name it. */
  label?: string;
  /** Takes the entry off its list. */
  onRemove?: () => void;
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
            <ActionIcon variant="subtle" size="sm" color="gray" disabled={pending} aria-label={t("agents.remove", { name })} onClick={onRemove}>
              <IconX size={14} />
            </ActionIcon>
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
        <AssignmentFields projectId={projectId} name={name} said={said} wider={widerThan(plan, line)} agent={agent} choices={choices[modelRoleOf(line.place)]} needsAgent={needsAgent} offersNobody={offersNobody} disabled={pending} onChange={(next) => { write(line, next); }} />
      )}
      {problem !== null && <StateView state={{ kind: "failed", message: problem }} />}
    </Stack>
  );
};
