import { PLUGIN_INSTALL_URL } from "@contracts/plugin";
import type { ProjectState } from "@contracts/projects";
import { PROJECT_STATES } from "@contracts/projects";
import { NAMESPACES } from "@core/constants";
import { Alert, Anchor, Badge, Card, Group, Stack, Text } from "@mantine/core";
import { PageToolbar } from "@shared/ui/PageToolbar";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import surfaces from "@shared/ui/surfaces.module.css";
import { useState } from "react";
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
        <Group gap="xs">
          <Text size="sm">{t("plugin.missing")}</Text>
          <Anchor href={PLUGIN_INSTALL_URL} target="_blank" rel="noreferrer" size="sm">
            {t("plugin.install")}
          </Anchor>
        </Group>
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
  const [search, setSearch] = useState("");
  const query = search.trim().toLowerCase();
  const shown = (projects.data?.projects ?? []).filter(
    (project) => query === "" || project.name.toLowerCase().includes(query) || project.path.toLowerCase().includes(query),
  );
  return (
    <Stack gap="md">
      <PageToolbar search={{ value: search, onChange: setSearch }} actions={<PluginNotice />} />
      <QueryState isPending={projects.isPending} error={projects.error} onRetry={() => void projects.refetch()}>
        <Stack gap="xs">
          {projects.data !== undefined && (
            <Text size="xs" c="dimmed">
              {t("listFile", { path: projects.data.listPath })}
            </Text>
          )}
          {shown.length === 0 && <StateView state={{ kind: "empty", message: t("empty") }} />}
          {shown.map((project) => (
            <Card key={project.id} padding="sm" className={`${surfaces.glass} ${surfaces.lift}`} data-testid="project">
              <Group justify="space-between" wrap="nowrap">
                <Stack gap={2}>
                  <Text fw={600}>{project.name}</Text>
                  <Text size="xs" c="dimmed" ff="monospace" dir="ltr">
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
      </QueryState>
    </Stack>
  );
};
