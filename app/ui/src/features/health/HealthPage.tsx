import type { ProjectHealth } from "@contracts/health";
import { HEALTH_STATES } from "@contracts/health";
import { NAMESPACES } from "@core/constants";
import { Anchor, Badge, Button, Group, Loader, Stack, Text } from "@mantine/core";
import { projectSetUpPath, projectTabPath } from "@shared/project-tabs";
import { PageHeading } from "@shared/ui/PageActions";
import { QueryState } from "@shared/ui/QueryState";
import { Section } from "@shared/ui/Section";
import { StateView } from "@shared/ui/StateView";
import { IconRefresh } from "@tabler/icons-react";
import { useTranslation } from "react-i18next";
import { Link } from "react-router";
import { useHealth } from "./api";
import { Findings } from "./Findings";
import { LEVEL_COLOURS, splitComputer, worstOf } from "./health";


/** One project on the Health page: how it stands at a glance, then its findings. */
const ProjectHealthSection = ({ health }: Readonly<{ health: ProjectHealth }>) => {
  const { t } = useTranslation(NAMESPACES.health);
  const worst = worstOf(health);
  return (
    <Section title={health.name}>
      <Stack gap="sm" data-testid="health-project" data-project={health.projectId} data-state={health.state}>
        <Group gap="sm" wrap="wrap">
          {health.state === HEALTH_STATES.read && (
            <Badge variant="light" color={LEVEL_COLOURS[worst]} data-testid="health-worst">
              {t(`levels.${worst}`)}
            </Badge>
          )}
          <Anchor component={Link} size="sm" to={health.state === HEALTH_STATES.notSetUp ? projectSetUpPath(health.projectId) : projectTabPath(health.projectId, "health")}>
            {health.state === HEALTH_STATES.notSetUp ? t("setUp") : t("open")}
          </Anchor>
        </Group>
        {health.state === HEALTH_STATES.read && <Findings health={health} />}
        {health.state === HEALTH_STATES.notSetUp && (
          <Text size="sm" c="dimmed">
            {t("notSetUp")}
          </Text>
        )}
        {health.state === HEALTH_STATES.failed && <StateView state={{ kind: "failed", message: t("unread") }} />}
      </Stack>
    </Section>
  );
};

/** Every listed project's health. Doctor reads; a fix runs only when its button is pressed. */
export const HealthPage = () => {
  const { t } = useTranslation(NAMESPACES.health);
  const health = useHealth();
  const { computer, projects } = splitComputer(health.read);
  return (
    <Stack gap="lg">
      <PageHeading name={t("title")} info={t("intro")} />
      <Group justify="flex-end">
        <Button size="xs" variant="default" leftSection={<IconRefresh size={14} />} loading={health.isFetching} onClick={() => void health.refetch()}>
          {t("refresh")}
        </Button>
      </Group>
      <QueryState isPending={health.isPending} error={health.error} hasData={health.read.length > 0 || health.reading.length > 0} onRetry={() => void health.refetch()}>
        {computer !== null && (
          <Section title={t("computer.title")}>
            <Stack gap="sm" data-testid="health-computer">
              <Text size="sm" c="dimmed">
                {t("computer.intro")}
              </Text>
              <Findings health={computer} />
            </Stack>
          </Section>
        )}
        {projects.length === 0 && health.reading.length === 0 && <StateView state={{ kind: "empty", message: t("none") }} />}
        {projects.map((project) => <ProjectHealthSection key={project.projectId} health={project} />)}
        {health.reading.length > 0 && (
          <Group gap="xs" role="status" data-testid="health-reading">
            <Loader size="xs" />
            <Text size="sm" c="dimmed">{t("reading", { names: health.reading.join(", ") })}</Text>
          </Group>
        )}
      </QueryState>
    </Stack>
  );
};
