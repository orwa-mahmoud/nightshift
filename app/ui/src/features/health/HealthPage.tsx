import type { ProjectHealth } from "@contracts/health";
import { HEALTH_STATES } from "@contracts/health";
import { NAMESPACES } from "@core/constants";
import { Alert, Anchor, Badge, Button, Group, Loader, SimpleGrid, Skeleton, Stack, Text } from "@mantine/core";
import { useAgents, useAgentTitle } from "@shared/agents/use-agents";
import { useFormat } from "@shared/format";
import { projectSetUpPath, projectTabPath } from "@shared/project-tabs";
import { PageHeading } from "@shared/ui/PageActions";
import { QueryState } from "@shared/ui/QueryState";
import { Section } from "@shared/ui/Section";
import { StateView } from "@shared/ui/StateView";
import { UpdateList } from "@shared/updates/UpdateList";
import { useUpdates, waiting } from "@shared/updates/use-updates";
import { IconCircleCheck, IconRefresh } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { agentProblems } from "./agent-health";
import { useProjectNames } from "@shared/project-names";
import { AgentsHealth } from "./AgentsHealth";
import { useHealth } from "./api";
import { LEVEL_COLOURS, ownFindings, problemsIn, troubledFirst, worstOf } from "./health";

/** One project in a line: how many problems it has. Its own Health tab names them. */
const ProjectLine = ({ health, name }: Readonly<{ health: ProjectHealth; name: string }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const problems = problemsIn(health);
  const standing = (): { readonly colour: string; readonly words: string } => {
    if (health.state === HEALTH_STATES.failed) return { colour: "orange", words: t("projects.unread") };
    if (health.state === HEALTH_STATES.notSetUp) return { colour: "gray", words: t("projects.notSetUp") };
    return problems === 0 ? { colour: "teal", words: t("projects.fine") } : { colour: LEVEL_COLOURS[worstOf(health)], words: t("projects.problems", { count: problems }) };
  };
  const { colour, words } = standing();
  return (
    <Group justify="space-between" wrap="nowrap" gap="md" data-testid="health-project" data-project={health.projectId} data-problems={problems}>
      <Anchor component={Link} size="sm" fw={600} truncate to={health.state === HEALTH_STATES.notSetUp ? projectSetUpPath(health.projectId) : projectTabPath(health.projectId, "health")}>
        {name}
      </Anchor>
      <Badge variant="light" color={colour} style={{ flex: "none" }}>{words}</Badge>
    </Group>
  );
};

/** The height of a version's line, kept while it is read. */
const VERSION_LINE = 22;

const Version = ({ name, version, reading }: Readonly<{ name: string; version: string | null | undefined; reading: boolean }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  return (
    <Stack gap={0}>
      <Text size="xs" c="dimmed">{name}</Text>
      {reading ? <Skeleton height={VERSION_LINE} width="60%" radius="sm" /> : <Text size="sm" fw={600}>{version ?? t("nightshift.noVersion")}</Text>}
    </Stack>
  );
};

/**
 * How Nightshift itself stands on this computer: its versions and the agents it works through, each
 * problem with what sets it right. Below, each project in a line that opens its own Health tab.
 */
export const HealthPage = () => {
  const { t } = useTranslation(NAMESPACES.health);
  const health = useHealth();
  const names = useProjectNames();
  const format = useFormat();
  const agents = useAgents({ fresh: true });
  const titleOf = useAgentTitle();
  const updates = useUpdates();
  const report = updates.data;
  const projects = troubledFirst(health.read.map(ownFindings));
  const troubled = projects.filter((project) => problemsIn(project) > 0 || project.state === HEALTH_STATES.failed).length;
  const installed = agents.agents.filter((agent) => agent.installed);
  // An agent that could not be read is one to look at: nothing is known of it.
  const unread = agents.entries.filter(({ query }) => query.data === undefined && query.isError).length + (agents.overview.data === undefined && agents.overview.isError ? 1 : 0);
  const problems = installed.reduce((sum, agent) => sum + agentProblems(agent).length, 0) + unread + (report === undefined ? 0 : waiting(report));
  const reading = health.isPending || health.reading.length > 0 || agents.overview.isPending || agents.entries.some(({ query }) => query.isPending);
  const calm = !reading && health.error === null && problems === 0 && troubled === 0;
  const again = () => { void Promise.all([health.refetch(), updates.refetch(), ...agents.entries.map(({ query }) => query.refetch())]); };
  return (
    <Stack gap="lg">
      <PageHeading name={t("title")} info={t("intro")} />
      <Group justify="space-between" gap="md">
        {calm ? (
          <Alert color="teal" variant="light" icon={<IconCircleCheck size={18} />} role="status" data-testid="health-calm" py="xs">{t("calm")}</Alert>
        ) : (
          <Text size="sm" role="status">{reading ? t("checking") : t("summary", { problems, projects: troubled })}</Text>
        )}
        <Button size="xs" variant="default" leftSection={<IconRefresh size={14} />} loading={health.isFetching} onClick={again}>
          {t("refresh")}
        </Button>
      </Group>
      <Section title={t("nightshift.title")}>
        <Stack gap="md" data-testid="health-nightshift">
          <SimpleGrid cols={{ base: 1, xs: 3 }} spacing="md">
            <Version name={t("nightshift.plugin")} version={agents.overview.data?.runtime.version} reading={agents.overview.isPending} />
            <Version name={t("nightshift.core")} version={report?.core} reading={updates.isPending} />
            <Version name={t("nightshift.screens")} version={report?.screens.version} reading={updates.isPending} />
          </SimpleGrid>
          {report !== undefined && <UpdateList report={report} />}
          {(report?.failed === true || (report === undefined && updates.isError)) && <Text size="xs" c="dimmed">{t("nightshift.unknown")}</Text>}
        </Stack>
      </Section>
      <Section title={t("agents.title")}>
        <QueryState isPending={agents.overview.isPending} error={agents.overview.error} hasData={agents.overview.data !== undefined} onRetry={() => void agents.overview.refetch()}>
          <AgentsHealth entries={agents.entries} titleOf={titleOf} />
        </QueryState>
      </Section>
      <Section title={t("projects.title")}>
        <QueryState isPending={health.isPending} error={health.error} hasData={health.read.length > 0 || health.reading.length > 0} onRetry={() => void health.refetch()}>
          <Stack gap="sm">
            {projects.length === 0 && health.reading.length === 0 && <StateView state={{ kind: "empty", message: t("none") }} />}
            {projects.map((project) => <ProjectLine key={project.projectId} health={project} name={names.get(project.projectId) ?? project.name} />)}
            {health.reading.length > 0 && (
              <Group gap="xs" role="status" data-testid="health-reading">
                <Loader size="xs" />
                <Text size="sm" c="dimmed">{t("reading", { names: format.list(health.reading.map((project) => names.get(project.id) ?? project.name)) })}</Text>
              </Group>
            )}
          </Stack>
        </QueryState>
      </Section>
    </Stack>
  );
};
