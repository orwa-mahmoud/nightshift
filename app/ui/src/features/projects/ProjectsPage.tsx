import { useListColumns } from "@shared/table/list-columns";
import { IconFolderPlus } from "@tabler/icons-react";
import { ADD_OUTCOMES, type AddProjectResponse, type FoundProject, PROJECT_STATES, type ProjectSummary } from "@contracts/projects";
import { ACTION_KINDS } from "@contracts/catalog";
import { NAMESPACES } from "@core/constants";
import { Stack, Text } from "@mantine/core";
import { useAction } from "@shared/catalog/context";
import { useClick } from "@shared/catalog/use-click";
import { useLastHighestOf } from "@shared/computer-use/project-use";
import { useFormat } from "@shared/format";
import { useCallback, useEffect, useMemo, useState } from "react";
import { CatalogTable } from "@shared/table/CatalogTable";
import { AddProjectDialog } from "./AddProjectDialog";
import { fillPath } from "@shared/api/paths";
import { useQueryClient } from "@tanstack/react-query";
import { PageHeading, PagePrimary } from "@shared/ui/PageActions";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { useTranslation } from "react-i18next";
import { SET_UP_PARAM } from "@shared/project-tabs";
import { useNavigate } from "react-router";
import { useAddressParams } from "@shared/hooks/use-address-params";
import { useStorageOf } from "@shared/projects/use-project-storage";
import { isToSetUp, projectById, readyProjects, useHome, useProjects } from "@shared/projects/use-projects";
import { usePathInWords } from "@shared/projects/use-shown-path";
import { addProject } from "./api";
import { refreshProjects } from "@shared/projects/records";
import { RecordsFolder } from "@shared/projects/RecordsFolder";
import { RemoveProjectDialog } from "./RemoveProjectDialog";
import { SetupDialog } from "./SetupDialog";
import classes from "./projects.module.css";
import { useProjectsNow } from "./ProjectNow";
import { PROJECTS_PATHS } from "./paths";
import { foldersApart } from "./same-name";
import { enumOf } from "@shared/catalog/arguments";
import { PluginMissing, PluginVersion } from "./PluginNotices";
import { COMPUTER_COLUMN, ProjectCard, projectsColumnsOf, type ProjectTools, SHIFTS_COLUMN } from "./ProjectRow";
import { FoundProjects } from "./FoundProjects";
import { type Notice, ProjectsNotice, removedNotice } from "./ProjectsNotice";
import { useSetupActions } from "./use-setup-actions";

const HIGHEST_FIRST = [COMPUTER_COLUMN, SHIFTS_COLUMN];

/** Every project on the person's list, whatever its state; a ready one opens its page. */
const ProjectsList = () => {
  const { t } = useTranslation(NAMESPACES.projects);
  const format = useFormat();
  const { t: tCommon } = useTranslation();
  const projects = useProjects();
  const navigate = useNavigate();
  const ready = readyProjects(projects.data);
  const open = useCallback((projectId: string) => navigate(fillPath(PROJECTS_PATHS.project, { projectId })), [navigate]);
  const all = projects.data?.projects ?? [];
  const waiting = all.filter(isToSetUp);
  const queryClient = useQueryClient();
  const [adding, setAdding] = useState(false);
  const [notice, setNotice] = useState<Notice | null>(null);
  const [settingUp, setSettingUp] = useState<ProjectSummary | null>(null);
  const [removing, setRemoving] = useState<ProjectSummary | null>(null);
  // A link elsewhere in the app opens a project's setup here, once.
  const [search, setSearch] = useAddressParams();
  const asked = projects.data === undefined ? null : search.get(SET_UP_PARAM);
  useEffect(() => {
    if (asked === null) return;
    const project = projectById(projects.data, asked);
    setSettingUp(project !== undefined && isToSetUp(project) ? project : null);
    setSearch((current) => { current.delete(SET_UP_PARAM); return current; }, { replace: true });
  }, [asked]);
  const refresh = () => { refreshProjects(queryClient); };
  const onSetUp = useCallback((projectId: string) => { setSettingUp((open) => (open?.id === projectId ? null : open)); }, []);
  useSetupActions({ waiting, say: setNotice, onSetUp });

  useAction(
    () => ({
      descriptor: {
        key: "project.add",
        kind: ACTION_KINDS.write,
        description:
          `Add a folder to the person's projects by its whole path; ~ is their home. A folder that holds Nightshift joins ready; one without it joins as not set up, and project.setup starts its setup. The answer's outcome says what came of it: ${ADD_OUTCOMES.added}; ${ADD_OUTCOMES.already} when the folder is a project on the list before, under this folder or another; or ${ADD_OUTCOMES.inside} when it is inside a project that has records, and nothing was added. Its project is the one the folder is, or is inside of.`,
        arguments: {
          type: "object",
          properties: {
            path: { type: "string", description: "The folder's whole path, such as ~/Developer/api." },
            own: { type: "boolean", description: "Add a folder that is inside a project as a project of its own. Only when the person wants that." },
          },
          required: ["path"],
          additionalProperties: false,
        },
      },
      run: async (args): Promise<AddProjectResponse> => {
        const added = await addProject({ path: String(args.path), ...(args.own === true ? { own: true } : {}) });
        refresh();
        return added;
      },
    }),
    [],
  );

  const { call, error } = useClick();
  const { click: add } = useClick();
  /** Adds the folders one after the other, and names the ones that could not be added. */
  const addFound = async (found: readonly FoundProject[]) => {
    setNotice(null);
    const left: string[] = [];
    for (const project of found) if (!(await add("project.add", { path: project.path }))) left.push(project.name);
    if (left.length > 0) setNotice({ kind: "notAdded", name: format.list(left) });
  };
  const now = useProjectsNow({ live: true });
  const readyIds = ready.map((project) => project.id);
  const bytesOf = useStorageOf(readyIds);
  const highestOf = useLastHighestOf(readyIds);
  const tools = useMemo<ProjectTools>(() => ({ setUp: setSettingUp, remove: setRemoving }), []);
  const home = useHome();
  const written = usePathInWords();
  const apart = useMemo(() => foldersApart(projects.data?.projects ?? [], home), [projects.data, home]);
  const shared = useListColumns();
  const projectsColumns = useMemo(() => projectsColumnsOf({ t, nextHeader: tCommon("columns.actions"), shared, tools, nowOf: now.of, bytesOf, highestOf, apart }), [t, tCommon, shared, tools, now.of, bytesOf, highestOf, apart]);
  const projectCard = useCallback((project: ProjectSummary) => <ProjectCard project={project} above={apart.get(project.id)} tools={tools} />, [tools, apart]);
  const openReady = useCallback((project: ProjectSummary) => { if (project.state === PROJECT_STATES.ready) void open(project.id); }, [open]);

  useAction(
    () => ({
      descriptor: {
        key: "project.open",
        kind: ACTION_KINDS.navigate,
        description: "Open a project's page: its shifts, plans, decisions and history.",
        projectArgument: "projectId",
        arguments: {
          type: "object",
          properties: { projectId: { type: "string", enum: enumOf(ready.map((project) => project.id)), description: "The project to open." } },
          required: ["projectId"],
          additionalProperties: false,
        },
      },
      isAvailable: () => ready.length > 0,
      run: async (args) => open(String(args.projectId)),
    }),
    [ready.map((project) => project.id).join("|"), navigate],
  );

  const info = projects.data === undefined ? undefined : (
    <Stack gap={2}>
      <Text size="xs">{t("listFile", { path: written(projects.data.listPath) })}</Text>
      <PluginVersion />
    </Stack>
  );

  return (
    <Stack gap="lg">
      <PageHeading name={t("title")} info={info} />
      <PagePrimary label={t("add.open")} onClick={() => { setAdding(true); }} />
      {notice !== null && <ProjectsNotice key={`${notice.kind} ${notice.name}`} notice={notice} onClose={() => { setNotice(null); }} />}
      {error !== null && <StateView state={{ kind: "failed", message: error }} />}
      {now.failed && projects.error === null && <StateView state={{ kind: "failed", message: t("now.failed"), onRetry: now.retry }} />}
      <QueryState isPending={projects.isPending} error={projects.error} hasData={projects.data !== undefined} onRetry={() => void projects.refetch()}>
        <Stack gap="xs">
          {projects.data?.projects.length === 0 ? (
            <Stack gap="md">
              <FoundProjects onAdd={addFound} />
              <StateView state={{ kind: "empty", icon: IconFolderPlus, title: t("emptyTitle"), message: t("empty"), action: { label: t("add.open"), onClick: () => { setAdding(true); } } }} />
            </Stack>
          ) : (
            <div className={classes.cards}>
            <CatalogTable<ProjectSummary>
              tableId="projects"
              label={t("title")}
              rows={projects.data?.projects ?? []}
              rowKey={(project) => project.id}
              onRowClick={openReady}
              columns={projectsColumns}
              card={projectCard}
              highestFirst={HIGHEST_FIRST}
            />
            </div>
          )}
        </Stack>
      </QueryState>
      <PluginMissing />
      <AddProjectDialog
        opened={adding}
        onClose={() => { setAdding(false); }}
        onAdded={(project) => {
          if (project.state === PROJECT_STATES.notSetUp) setSettingUp(project);
          else setNotice({ kind: "added", name: project.name });
        }}
        onOpen={(projectId) => {
          setAdding(false);
          void open(projectId);
        }}
      />
      <RemoveProjectDialog
        project={removing}
        onClose={() => { setRemoving(null); }}
        onRemoved={(gone) => {
          setRemoving(null);
          setNotice(removedNotice(gone));
        }}
      />
      <SetupDialog
        key={settingUp?.id ?? "none"}
        project={settingUp}
        onClose={() => { setSettingUp(null); }}
        onChat={(project) => { call("project.setup", { projectId: project.id }); }}
      />
    </Stack>
  );
};

/** The person's projects, with the dialog that changes where one keeps its records. */
export const ProjectsPage = () => <RecordsFolder><ProjectsList /></RecordsFolder>;
