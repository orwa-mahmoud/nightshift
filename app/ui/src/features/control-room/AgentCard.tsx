import type { ControlAgent } from "@contracts/control-room";
import { classNames } from "@core/class-names";
import { NAMESPACES } from "@core/constants";
import { SECOND_MS } from "@core/time";
import { Anchor, Button, Collapse, Group, Paper, Stack, Text } from "@mantine/core";
import { HostMark } from "@shared/agents/HostMark";
import { useModelName } from "@shared/agents/use-agents";
import { Figure, Figures } from "@shared/computer-use/Figure";
import { useFigureWords } from "@shared/computer-use/figure-words";
import { agentSessionPath } from "@shared/control-room-paths";
import { useFormat } from "@shared/format";
import { projectShiftPath } from "@shared/project-tabs";
import { useProjectNames } from "@shared/project-names";
import surfaces from "@shared/ui/surfaces.module.css";
import { IconBook2, IconChevronDown, IconPower } from "@tabler/icons-react";
import { useId, useState } from "react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { modelsOf, roleOf, workOf } from "./agent-words";
import classes from "./crew.module.css";
import { useIsAlerted } from "./alerts/alerted";
import { FigureLine } from "./FigureLine";
import { ProcessList } from "./ProcessList";
import { DOING_TONES, Swatch } from "./tones";
import type { StopTarget } from "./use-stopping";
import { isOnlyOpen, stateOf, useLiveWords } from "./words";

/** Readings of an agent further apart than this are not joined: with this page closed there is one a minute. */
const JOINED_MS = 90 * SECOND_MS;

/** Where it works: its shift with its role there, else its project, else its folder. */
const Place = ({ agent }: Readonly<{ agent: ControlAgent }>) => {
  const { t } = useTranslation(NAMESPACES.controlRoom);
  const names = useProjectNames();
  const { project, shift, folder } = agent;
  const role = roleOf(agent);
  const named = project === null ? null : (names.get(project.id) ?? project.name);
  return (
    <Stack gap={0} style={{ overflowWrap: "anywhere" }}>
      {named !== null && <Text size="xs" c="dimmed" dir="auto">{named}</Text>}
      {named === null && folder !== null && <Text size="xs" c="dimmed"><bdi dir="ltr">{folder}</bdi></Text>}
      {shift !== null && (
        <Text size="xs" c="dimmed">
          {role !== null && <>{t(`roles.${role}`)} · </>}
          <Anchor component={Link} to={projectShiftPath(shift.projectId, shift.shiftId)} inherit dir="auto">{shift.title}</Anchor>
        </Text>
      )}
    </Stack>
  );
};

/** The conversations of an application that holds several, each with what it does and the way to read it. */
const Conversations = ({ agent }: Readonly<{ agent: ControlAgent }>) => {
  const { t } = useTranslation(NAMESPACES.controlRoom);
  if (agent.conversations.length < 2) return null;
  return (
    <Stack gap={4}>
      {agent.conversations.map((one) => (
        <Group key={one.id} gap={8} wrap="nowrap">
          <Swatch tone={DOING_TONES[one.doing]} />
          <Anchor component={Link} to={agentSessionPath(agent.host, one.id)} size="xs" truncate dir="auto" title={one.title ?? undefined}>{one.title ?? t("crew.untitled")}</Anchor>
          <Text size="xs" c="dimmed" style={{ marginInlineStart: "auto", whiteSpace: "nowrap" }}>{t(`state.${one.doing}`)}</Text>
        </Group>
      ))}
    </Stack>
  );
};

/** One running agent: what it works on and where, what it does, its figures with all it started, and its processes one click away. */
export const AgentCard = ({ agent, at, onStop, busy }: Readonly<{ agent: ControlAgent; at: number; onStop: (target: StopTarget) => void; busy: number | null }>) => {
  const { t } = useTranslation(NAMESPACES.controlRoom);
  const { name } = useFigureWords();
  const { say } = useLiveWords();
  const format = useFormat();
  const modelName = useModelName();
  const [open, setOpen] = useState(false);
  const processes = useId();
  const isAlerted = useIsAlerted();
  const work = workOf(agent);
  const [only, ...more] = agent.conversations;
  const runsFor = agent.startedAt === null ? null : t("crew.runsFor", { time: format.duration(Math.max(0, (at - agent.startedAt) / SECOND_MS)) });
  const facts = [agent.hostTitle, ...modelsOf(agent).map(modelName), ...(runsFor === null ? [] : [runsFor])];
  return (
    <Paper component="article" aria-label={work} className={classNames(classes.card, surfaces.glass)} data-testid="agent" data-alerted={isAlerted(agent.pid) || undefined} data-pid={agent.pid} data-doing={agent.doing}>
      <Group gap="xs" wrap="nowrap" align="flex-start">
        <HostMark host={agent.host} size={22} />
        <Stack gap={2} style={{ flex: 1, minWidth: 0 }}>
          <Text component="h3" fw={600} size="sm" lineClamp={2} dir="auto" title={work}>{work}</Text>
          <Text size="xs" c="dimmed">{facts.join(" · ")}</Text>
          <Place agent={agent} />
        </Stack>
        <Group gap={6} wrap="nowrap" className={classes.doing}>
          {!isOnlyOpen(agent) && <Swatch tone={DOING_TONES[agent.doing]} />}
          <Text size="xs" fw={500}>{t(`state.${stateOf(agent)}`)}</Text>
        </Group>
      </Group>
      <Conversations agent={agent} />
      <Figures>
        <Figure label={name("memory")} words={say("memory", agent.memory)} unread={agent.memory === null} leads />
        <Figure label={name("processor")} words={say("processor", agent.processor)} unread={agent.processor === null} />
      </Figures>
      <FigureLine
        moments={agent.line}
        valueOf={(moment) => moment.memory}
        joinedWithin={JOINED_MS}
        label={t("crew.minutes", { measure: name("memory") })}
        say={(value) => say("memory", value)}
        highest={(amount) => t("crew.highest", { amount })}
        testId="last-minutes"
      />
      <Group justify="space-between" gap="xs" mt="auto">
        <Button variant="subtle" size="compact-sm" color="gray" aria-expanded={open} aria-controls={processes} rightSection={<IconChevronDown size={14} className={classes.chevron} data-open={open || undefined} />} onClick={() => { setOpen((was) => !was); }}>
          {t("processes", { count: agent.processes.length })}
        </Button>
        {only !== undefined && more.length === 0 && (
          <Button component={Link} to={agentSessionPath(agent.host, only.id)} variant="subtle" size="compact-sm" ms="auto" leftSection={<IconBook2 size={14} />} aria-label={t("read.openOf", { name: work })}>
            {t("read.open")}
          </Button>
        )}
        <Button variant="light" size="compact-sm" color="red" leftSection={<IconPower size={14} />} loading={busy === agent.pid} aria-label={t("stop.agentOf", { name: work })} onClick={() => { onStop({ agent }); }}>
          {t("stop.agent")}
        </Button>
      </Group>
      <Collapse expanded={open} id={processes}>
        {open && <ProcessList processes={agent.processes} onStop={onStop} busy={busy} />}
      </Collapse>
    </Paper>
  );
};
