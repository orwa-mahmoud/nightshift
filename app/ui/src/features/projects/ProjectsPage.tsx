import { PLUGIN_INSTALL_URL } from "@contracts/plugin";
import type { ProjectState, ProjectSummary } from "@contracts/projects";
import { PROJECT_STATES } from "@contracts/projects";
import { ACTION_KINDS } from "@contracts/catalog";
import { NAMESPACES } from "@core/constants";
import { Alert, Anchor, Badge, Group, Stack, Text } from "@mantine/core";
import { fillPath } from "@shared/api/paths";
import { useAction } from "@shared/catalog/context";
import { CatalogTable } from "@shared/table/CatalogTable";
import { PageToolbar } from "@shared/ui/PageToolbar";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { useTranslation } from "react-i18next";
import { useNavigate } from "react-router";
import { useProjects } from "@shared/projects/use-projects";
import { usePlugin } from "./api";
import { PROJECTS_PATHS } from "./paths";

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

/** Every project on the person's list, ready, missing or not set up; a ready one opens its page. */
export const ProjectsPage = () => {
  const { t } = useTranslation(NAMESPACES.projects);
  const projects = useProjects();
  const navigate = useNavigate();
  const ready = (projects.data?.projects ?? []).filter((project) => project.state === PROJECT_STATES.ready);
  const open = (projectId: string) => navigate(fillPath(PROJECTS_PATHS.project, { projectId }));

  useAction(
    () => ({
      descriptor: {
        key: "project.open",
        kind: ACTION_KINDS.navigate,
        description: "Open a project's page: its runs, plans, decisions and history.",
        projectArgument: "projectId",
        arguments: {
          type: "object",
          properties: { projectId: { type: "string", enum: ready.length === 0 ? [""] : ready.map((project) => project.id), description: "The project to open." } },
          required: ["projectId"],
          additionalProperties: false,
        },
      },
      isAvailable: () => ready.length > 0,
      run: async (args) => open(String(args["projectId"])),
    }),
    [ready.map((project) => project.id).join("|"), navigate],
  );

  return (
    <Stack gap="md">
      <PageToolbar actions={<PluginNotice />} />
      <QueryState isPending={projects.isPending} error={projects.error} onRetry={() => void projects.refetch()}>
        <Stack gap="xs">
          {projects.data !== undefined && (
            <Text size="xs" c="dimmed">
              {t("listFile", { path: projects.data.listPath })}
            </Text>
          )}
          {projects.data !== undefined && projects.data.projects.length === 0 ? (
            <StateView state={{ kind: "empty", message: t("empty") }} />
          ) : (
            <CatalogTable<ProjectSummary>
              tableId="projects"
              label={t("title")}
              rows={projects.data?.projects ?? []}
              rowKey={(project) => project.id}
              onRowClick={(project) => project.state === PROJECT_STATES.ready && void open(project.id)}
              columns={[
                { key: "name", header: t("columns.name"), sortable: true },
                { key: "path", header: t("columns.path"), accessor: (project) => <Text size="xs" ff="monospace" dir="ltr">{project.path}</Text> },
                {
                  key: "state",
                  header: t("columns.state"),
                  sortable: true,
                  accessor: (project) => (
                    <Badge color={STATE_COLORS[project.state]} variant="light" data-testid="project-state">
                      {t(`state.${project.state}`)}
                    </Badge>
                  ),
                },
              ]}
            />
          )}
        </Stack>
      </QueryState>
    </Stack>
  );
};
