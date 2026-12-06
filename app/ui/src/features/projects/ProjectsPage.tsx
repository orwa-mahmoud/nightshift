import { PLUGIN_INSTALL_URL } from "@contracts/plugin";
import type { ProjectState } from "@contracts/projects";
import { PROJECT_STATES } from "@contracts/projects";
import { NAMESPACES } from "@core/constants";
import { Alert, Anchor, Badge, Card, Container, Group, Stack, Text, Title } from "@mantine/core";
import { QueryState } from "@shared/ui/QueryState";
import { useTranslation } from "react-i18next";
import { usePlugin, useProjects } from "./api";

const STATE_COLORS: Readonly<Record<ProjectState, string>> = {
  [PROJECT_STATES.ready]: "teal",
  [PROJECT_STATES.missing]: "red",
  [PROJECT_STATES.notSetUp]: "gray",
};

const PluginNotice = () => {
  const { t } = useTranslation(NAMESPACES.projects);
  const plugin = usePlugin();
  if (plugin.data === undefined) return null;
  if (!plugin.data.installed) {
    return (
      <Alert color="yellow" variant="light">
        <Text size="sm">{t("plugin.missing")}</Text>
        <Anchor href={PLUGIN_INSTALL_URL} target="_blank" rel="noreferrer" size="sm">
          {t("plugin.install")}
        </Anchor>
      </Alert>
    );
  }
  return (
    <Text size="xs" c="dimmed">
      {plugin.data.version === null ? t("plugin.installedNoVersion") : t("plugin.installed", { version: plugin.data.version })}
    </Text>
  );
};

export const ProjectsPage = () => {
  const { t } = useTranslation(NAMESPACES.projects);
  const projects = useProjects();
  return (
    <Container size="lg" py="lg">
      <Stack gap="md">
        <Group justify="space-between" align="baseline">
          <Title order={1} size="h4">
            {t("title")}
          </Title>
          <PluginNotice />
        </Group>
        <QueryState isPending={projects.isPending} error={projects.error} onRetry={() => void projects.refetch()}>
          {projects.data && (
            <Stack gap="xs">
              <Text size="xs" c="dimmed">
                {t("listFile", { path: projects.data.listPath })}
              </Text>
              {projects.data.projects.length === 0 && <Text c="dimmed">{t("empty")}</Text>}
              {projects.data.projects.map((project) => (
                <Card key={project.id} withBorder padding="sm" data-testid="project">
                  <Group justify="space-between" wrap="nowrap">
                    <Stack gap={2}>
                      <Text fw={600}>{project.name}</Text>
                      <Text size="xs" c="dimmed" ff="monospace">
                        {project.path}
                      </Text>
                    </Stack>
                    <Badge color={STATE_COLORS[project.state]} variant="light">
                      {t(`state.${project.state}`)}
                    </Badge>
                  </Group>
                </Card>
              ))}
            </Stack>
          )}
        </QueryState>
      </Stack>
    </Container>
  );
};
