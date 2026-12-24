import { PLUGIN_INSTALL_URL } from "@contracts/plugin";
import type { AddProjectResponse, FoundProject, ProjectOverview, ProjectState, ProjectSummary, SetupRequest } from "@contracts/projects";
import { ADD_OUTCOMES, PROJECT_STATES, SETUP_CHOICES } from "@contracts/projects";
import { ACTION_KINDS } from "@contracts/catalog";
import { NAMESPACES } from "@core/constants";
import { Alert, Anchor, Badge, Button, Checkbox, Group, Skeleton, Stack, Text } from "@mantine/core";
import { SESSION_PURPOSES } from "@contracts/chat";
import { pluginHost, useAgents } from "@shared/agents/use-agents";
import { useChatPanel } from "@shared/chat/panel";
import { sendMessage, startSession } from "@shared/chat/api";
import { useAction } from "@shared/catalog/context";
import { useClick } from "@shared/catalog/use-click";
import { useFormat } from "@shared/format";
import { type ReactNode, useCallback, useEffect, useMemo, useState } from "react";
import { CatalogTable } from "@shared/table/CatalogTable";
import { CardTitle } from "@shared/table/CardTitle";
import { PathText } from "@shared/ui/PathText";
import type { ColumnInput } from "@adapttable/mantine";
import type { TFunction } from "i18next";
import { AddProjectDialog } from "./AddProjectDialog";
import { fillPath } from "@shared/api/paths";
import { useReason } from "@shared/api/reason";
import { useQueryClient } from "@tanstack/react-query";
import { PageHeading, PagePrimary } from "@shared/ui/PageActions";
import { IconFolder } from "@tabler/icons-react";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import { useTranslation } from "react-i18next";
import { SET_UP_PARAM } from "@shared/project-tabs";
import { Link, useLocation, useNavigate, useSearchParams } from "react-router";
import { isToSetUp, projectById, readyProjects, recordsOf, useHome, useProjects } from "@shared/projects/use-projects";
import { usePathInWords } from "@shared/projects/use-shown-path";
import { addProject, setUpProject, useFoundProjects, usePlugin } from "./api";
import { OlderProject } from "@shared/projects/OlderProject";
import { refreshProjects } from "@shared/projects/records";
import { RecordsFolder } from "@shared/projects/RecordsFolder";
import { RecordsTrouble } from "@shared/projects/RecordsTrouble";
import { ProjectMenu } from "./ProjectMenu";
import { type Removed, removedOf } from "./removed";
import { RemoveProjectDialog } from "./RemoveProjectDialog";
import { SetupDialog } from "./SetupDialog";
import classes from "./projects.module.css";
import { ProjectComputer, ProjectDecisions, ProjectDrafts, ProjectFindings, ProjectNow, ProjectPlans, ProjectShifts, useProjectsNow, waitingDrafts } from "./ProjectNow";
import { PROJECTS_PATHS } from "./paths";
import { foldersApart } from "./same-name";
import { enumOf } from "@shared/catalog/arguments";
import { AGENTS_PAGE_PATHS } from "@shared/agents/paths";

const STATE_COLORS: Readonly<Record<ProjectState, string>> = {
  [PROJECT_STATES.ready]: "teal",
  [PROJECT_STATES.older]: "orange",
  [PROJECT_STATES.missing]: "red",
  [PROJECT_STATES.notSetUp]: "gray",
  [PROJECT_STATES.recordsGone]: "red",
  [PROJECT_STATES.linkWaits]: "orange",
};

/** On the page itself, because nothing works without it: the plugin is not installed, or the copy there cannot run. */
const PluginMissing = () => {
  const { t } = useTranslation(NAMESPACES.projects);
  const reason = useReason();
  const plugin = usePlugin();
  if (plugin.data === undefined || plugin.data.installed) return null;
  const { detail, words } = plugin.data;
  return (
    <Alert color="yellow" variant="light">
      <Group gap="xs">
        <Text size="sm" style={{ overflowWrap: "anywhere" }}>{detail == null ? t("plugin.missing") : reason(detail, words ?? undefined)}</Text>
        <Anchor href={PLUGIN_INSTALL_URL} target="_blank" rel="noreferrer" size="sm">
          {t("plugin.install")}
        </Anchor>
      </Group>
    </Alert>
  );
};

/** The plugin version the app found, beside where the list is read from. */
const PluginVersion = () => {
  const { t } = useTranslation(NAMESPACES.projects);
  const plugin = usePlugin();
  if (!plugin.data?.installed) return null;
  return (
    <Text size="xs">
      {plugin.data.version === null ? t("plugin.installedNoVersion") : t("plugin.installed", { version: plugin.data.version })}
    </Text>
  );
};

/** What the list does to a project: opens its setup, or its removal. */
interface ProjectTools {
  readonly setUp: (project: ProjectSummary) => void;
  readonly remove: (project: ProjectSummary) => void;
}

/** The one thing a project that is not ready needs: setting up, migrating, its records folder put right, or removing. */
const NextStep = ({ project, tools }: Readonly<{ project: ProjectSummary; tools: ProjectTools }>) => {
  const { t } = useTranslation(NAMESPACES.projects);
  if (project.state === PROJECT_STATES.notSetUp) {
    return (
      <Button size="compact-xs" variant="light" onClick={(event) => {
          event.stopPropagation();
          tools.setUp(project);
        }}>
        {t("add.setUp", { name: project.name })}
      </Button>
    );
  }
  if (project.state === PROJECT_STATES.older) return <OlderProject project={project} />;
  if (project.state === PROJECT_STATES.recordsGone || project.state === PROJECT_STATES.linkWaits) return <RecordsTrouble project={project} />;
  if (project.state !== PROJECT_STATES.missing) return null;
  return (
    <Button size="compact-xs" variant="subtle" color="red" onClick={(event) => {
        event.stopPropagation();
        tools.remove(project);
      }}>
      {t("removal.open")}
    </Button>
  );
};

/** The hint's shape while the agents' records are read, so the wait shows. */
const FoundProjectsSkeleton = () => {
  const { t } = useTranslation();
  return (
    <Alert color="blue" variant="light" aria-busy="true" aria-label={t("states.loading")} data-testid="found-projects-loading">
      <Stack gap="sm">
        <Skeleton height={14} width="30%" />
        <Skeleton height={12} width="65%" />
        {[0, 1, 2].map((row) => (
          <Skeleton key={row} height={18} width="45%" />
        ))}
        <Skeleton height={30} width={120} radius="sm" />
      </Stack>
    </Alert>
  );
};

/** On an empty list: the Nightshift projects the agents already worked in, all ticked, added in one go. */
const FoundProjects = ({ onAdd }: Readonly<{ onAdd: (projects: readonly FoundProject[]) => Promise<void> }>) => {
  const { t } = useTranslation(NAMESPACES.projects);
  const found = useFoundProjects(true);
  const [skipped, setSkipped] = useState<ReadonlySet<string>>(new Set());
  const [adding, setAdding] = useState(false);
  const projects = found.data?.projects ?? [];
  const chosen = projects.filter((project) => !skipped.has(project.path));
  const toggle = (path: string) => {
    setSkipped((previous) => {
      const next = new Set(previous);
      if (next.has(path)) next.delete(path);
      else next.add(path);
      return next;
    });
  };
  const addChosen = async () => {
    setAdding(true);
    try {
      await onAdd(chosen);
    } finally {
      setAdding(false);
    }
  };
  return (
    <QueryState
      isPending={found.isPending}
      error={found.error}
      hasData={found.data !== undefined}
      onRetry={() => void found.refetch()}
      skeleton={<FoundProjectsSkeleton />}
      failureMessage={t("found.failed")}
    >
      {projects.length > 0 && (
        <Alert color="blue" variant="light" title={t("found.title")} data-testid="found-projects">
          <Stack gap="xs">
            <Text size="sm">{t("found.body")}</Text>
            {projects.map((project) => (
              <Checkbox
                key={project.path}
                checked={!skipped.has(project.path)}
                onChange={() => { toggle(project.path); }}
                label={
                  <Group gap="xs" wrap="nowrap">
                    <Text span size="sm" fw={500}>{project.name}</Text>
                    <PathText path={project.path} size="xs" c="dimmed" />
                  </Group>
                }
              />
            ))}
            <Group>
              <Button size="xs" loading={adding} disabled={chosen.length === 0} onClick={() => void addChosen()}>
                {t("found.add")}
              </Button>
            </Group>
          </Stack>
        </Alert>
      )}
    </QueryState>
  );
};

/** A project's name; `above` names the folder it is in, when another project has the same name. */
const ProjectName = ({ name, above }: Readonly<{ name: string; above: string | undefined }>) => (
  <>
    {above !== undefined && <Text span inherit c="dimmed" fw={400}>{`${above}/`}</Text>}
    {name}
  </>
);

/** A cell about what goes on in a project; empty for one that is not ready. */
const NowCell = ({ now, children }: Readonly<{ now: ProjectOverview | undefined; children: (now: ProjectOverview) => ReactNode }>) => (now === undefined ? null : <>{children(now)}</>);

/** What a project's running shifts use of the computer, sorted by memory: what a computer runs short of first. */
const COMPUTER_COLUMN = "computer";
const HIGHEST_FIRST = [COMPUTER_COLUMN];

/** The projects table's columns. */
const projectsColumnsOf = (t: TFunction<typeof NAMESPACES.projects>, nextHeader: string, tools: ProjectTools, nowOf: (projectId: string) => ProjectOverview | undefined, apart: ReadonlyMap<string, string>): ColumnInput<ProjectSummary>[] => [
  { key: "name", header: t("columns.name"), sortable: true, sortValue: (project) => project.name, accessor: (project) => <Text size="sm" fw={500} style={{ whiteSpace: "nowrap" }}><ProjectName name={project.name} above={apart.get(project.id)} /></Text> },
  { key: "path", header: t("columns.path"), accessor: (project) => <PathText path={project.path} size="xs" c="dimmed" maw={220} /> },
  {
    key: "shifts",
    header: t("columns.shifts"),
    sortable: true,
    sortValue: (project) => nowOf(project.id)?.running[0]?.lastActivityAt ?? nowOf(project.id)?.lastShift?.lastActivityAt ?? "",
    accessor: (project) => <NowCell now={nowOf(project.id)}>{(now) => <ProjectShifts now={now} />}</NowCell>,
  },
  { key: COMPUTER_COLUMN, header: t("columns.computer"), sortable: true, sortValue: (project) => nowOf(project.id)?.computer?.memory ?? null, accessor: (project) => <NowCell now={nowOf(project.id)}>{(now) => <ProjectComputer now={now} />}</NowCell> },
  { key: "waiting", header: t("columns.waiting"), sortable: true, sortValue: (project) => nowOf(project.id)?.openDecisions.total ?? 0, accessor: (project) => <NowCell now={nowOf(project.id)}>{(now) => <><ProjectDecisions now={now} /><ProjectFindings now={now} /></>}</NowCell> },
  { key: "plans", header: t("columns.plans"), sortable: true, sortValue: (project) => nowOf(project.id)?.plansWaiting.length ?? 0, accessor: (project) => <NowCell now={nowOf(project.id)}>{(now) => <ProjectPlans now={now} />}</NowCell> },
  { key: "drafts", header: t("columns.drafts"), sortable: true, sortValue: (project) => waitingDrafts(nowOf(project.id)), accessor: (project) => <NowCell now={nowOf(project.id)}>{(now) => <ProjectDrafts now={now} />}</NowCell> },
  {
    key: "state",
    header: t("columns.state"),
    sortable: true,
    filter: { type: "select", external: true, options: Object.values(PROJECT_STATES).map((state) => ({ value: state, label: t(`state.${state}`) })) },
    accessor: (project) => (
      <Badge color={STATE_COLORS[project.state]} variant="light" data-testid="project-state">
        {t(`state.${project.state}`)}
      </Badge>
    ),
  },
  { key: "next", header: nextHeader, accessor: (project) => <Group gap="xs" wrap="nowrap" justify="flex-end"><NextStep project={project} tools={tools} />{project.state !== PROJECT_STATES.missing && <ProjectMenu project={project} onRemove={tools.remove} />}</Group> },
];

/** One project's card: its name, folder and state; a ready one opens its page, any other offers its next step. */
const ProjectCard = ({ project, above, tools }: Readonly<{ project: ProjectSummary; above: string | undefined; tools: ProjectTools }>) => {
  const { t } = useTranslation(NAMESPACES.projects);
  const ready = project.state === PROJECT_STATES.ready;
  return (
    <Stack gap="xs" data-testid="project-card">
      <Group justify="space-between" wrap="nowrap">
        <Group gap={8} wrap="nowrap" style={{ flex: 1, minWidth: 0 }}>
          <IconFolder size={18} color="var(--mantine-primary-color-filled)" style={{ flex: "none" }} />
          <CardTitle opens={ready} fw={600} truncate>
            <ProjectName name={project.name} above={above} />
          </CardTitle>
        </Group>
        {/* A ready project says what goes on in it; only another state needs a word of its own. */}
        {!ready && (
          <Badge color={STATE_COLORS[project.state]} variant="light" style={{ flex: "none" }} data-testid="project-state">
            {t(`state.${project.state}`)}
          </Badge>
        )}
        {project.state !== PROJECT_STATES.missing && <ProjectMenu project={project} onRemove={tools.remove} />}
      </Group>
      <PathText path={project.path} size="xs" c="dimmed" />
      {ready ? (
        <ProjectNow projectId={project.id} />
      ) : (
        <Group justify="flex-end" mih={22}>
          <NextStep project={project} tools={tools} />
        </Group>
      )}
    </Stack>
  );
};

/** What the page says after something was done: in green that it was, in yellow what it still needs, in red what was not. */
const NOTICES = {
  added: { color: "teal", words: "add.added" },
  settingUp: { color: "teal", words: "add.settingUp" },
  setUpDone: { color: "teal", words: "add.setUpDone" },
  needsPlugin: { color: "yellow", words: "add.needsPlugin" },
  notAdded: { color: "red", words: "add.notAdded" },
  removed: { color: "teal", words: "removal.removed" },
  purged: { color: "teal", words: "removal.purged" },
} as const;

interface Notice {
  readonly kind: keyof typeof NOTICES;
  readonly name: string;
  /** The folder that was deleted. */
  readonly folder?: string;
}

const removedNotice = ({ name, deleted }: Removed): Notice => (deleted === null ? { kind: "removed", name } : { kind: "purged", name, folder: deleted });

/** Given as the `ref` of a notice: what was done to a project far down the list is said where the person looks. */
const bringIntoView = (notice: HTMLElement | null): void => { notice?.scrollIntoView({ block: "center" }); };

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
  const panel = useChatPanel();
  const { agents } = useAgents();
  const [adding, setAdding] = useState(false);
  const [notice, setNotice] = useState<Notice | null>(null);
  const [settingUp, setSettingUp] = useState<ProjectSummary | null>(null);
  const [removing, setRemoving] = useState<ProjectSummary | null>(null);
  // The page of a project that was removed leads here; what it did is said once.
  const removed = removedOf(useLocation().state);
  useEffect(() => {
    if (removed === null) return;
    setNotice(removedNotice(removed));
    void navigate(PROJECTS_PATHS.list, { replace: true, state: null });
  }, [removed]);
  // A link elsewhere in the app opens a project's setup here, once.
  const [search, setSearch] = useSearchParams();
  const asked = projects.data === undefined ? null : search.get(SET_UP_PARAM);
  useEffect(() => {
    if (asked === null) return;
    const project = projectById(projects.data, asked);
    setSettingUp(project !== undefined && isToSetUp(project) ? project : null);
    setSearch((current) => { current.delete(SET_UP_PARAM); return current; }, { replace: true });
  }, [asked]);
  const setupHost = pluginHost(agents);
  const refresh = () => { refreshProjects(queryClient); };
  const idEnum = (values: readonly ProjectSummary[]) => enumOf(values.map((project) => project.id));

  /** A setup session for a project not set up yet, on an agent that has the plugin, opened in the panel. */
  const setUp = async (project: Pick<ProjectSummary, "id" | "name">) => {
    if (setupHost === null) {
      setNotice({ kind: "needsPlugin", name: project.name });
      return { started: false, reason: "no agent has the Nightshift plugin; install it from the agents screen" };
    }
    const session = await startSession({ host: setupHost, purpose: SESSION_PURPOSES.setup, projectId: project.id });
    await sendMessage(session.id, t("add.setUp", { name: project.name }));
    panel.open({ sessionId: session.id });
    setNotice({ kind: "settingUp", name: project.name });
    return { started: true, sessionId: session.id };
  };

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

  useAction(
    () => ({
      descriptor: {
        key: "project.setup",
        kind: ACTION_KINDS.write,
        description: "Set Nightshift up in a project on the list that is not set up yet: a setup session opens in the panel and asks the person its questions.",
        arguments: {
          type: "object",
          properties: { projectId: { type: "string", enum: idEnum(waiting), description: "The project." } },
          required: ["projectId"],
          additionalProperties: false,
        },
      },
      isAvailable: () => waiting.length > 0,
      run: async (args) => {
        const project = waiting.find((candidate) => candidate.id === args.projectId);
        if (project === undefined) throw new Error(`no project ${String(args.projectId)} is waiting for its setup`);
        return setUp(project);
      },
    }),
    [waiting.map((project) => project.id).join("|"), setupHost],
  );

  useAction(
    () => ({
      descriptor: {
        key: "project.setupWithChoices",
        kind: ACTION_KINDS.write,
        description:
          "Set Nightshift up in a project on the list that is not set up yet, at once, by ns setup-project. Every choice left out keeps its shipped value; the answer carries the command's own lines, and done is false when a step refused.",
        arguments: {
          type: "object",
          properties: {
            projectId: { type: "string", enum: idEnum(waiting), description: "The project." },
            mode: { type: "string", enum: [...SETUP_CHOICES.mode], description: "How the folder is worked. Left out, the folder decides: a Git repository as one, a folder of notes as artifacts." },
            verificationProfile: { type: "string", enum: [...SETUP_CHOICES.verificationProfile], description: "How often a shift runs the project's checks." },
            execution: { type: "string", enum: [...SETUP_CHOICES.execution], description: "Whether a composed shift starts at once or waits for a review." },
            toolingPolicy: { type: "string", enum: [...SETUP_CHOICES.toolingPolicy], description: "What a shift does about tooling the project does not have." },
            hours: { type: "number", minimum: 1, description: "The hours a composed shift runs. Left out, a shift ends with its list." },
            worktree: { type: "boolean", description: "Each shift works in a Git worktree of its own." },
            autoRemoveMergedWorktrees: { type: "boolean", description: "Whether a Builder's worktree goes by itself once its work is merged and nobody uses it. Left out, it does." },
            recordsFolder: { type: "string", description: "The project's storage location, the folder for its records: a name is a folder in the project, a whole path or one from ~ is anywhere. Left out, it is .nightshift, or the folder already chosen for this project." },
          },
          required: ["projectId"],
          additionalProperties: false,
        },
      },
      isAvailable: () => waiting.length > 0,
      run: async (args) => {
        const project = waiting.find((candidate) => candidate.id === args.projectId);
        if (project === undefined) throw new Error(`no project ${String(args.projectId)} is waiting for its setup`);
        if (args.recordsFolder !== undefined && recordsOf(project) === null) throw new Error("the version of Nightshift behind these screens cannot choose the storage location yet; update it first");
        const request: SetupRequest = { ...args, projectId: project.id };
        const answer = await setUpProject(request);
        refresh();
        if (answer.done) {
          setNotice({ kind: "setUpDone", name: project.name });
          setSettingUp((open) => (open?.id === project.id ? null : open));
        }
        return answer;
      },
    }),
    [waiting.map((project) => project.id).join("|")],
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
  const tools = useMemo<ProjectTools>(() => ({ setUp: setSettingUp, remove: setRemoving }), []);
  const home = useHome();
  const written = usePathInWords();
  const apart = useMemo(() => foldersApart(projects.data?.projects ?? [], home), [projects.data, home]);
  const projectsColumns = useMemo(() => projectsColumnsOf(t, tCommon("columns.actions"), tools, now.of, apart), [t, tCommon, tools, now.of, apart]);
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
          properties: { projectId: { type: "string", enum: idEnum(ready), description: "The project to open." } },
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
      {notice !== null && (
        <Alert key={`${notice.kind} ${notice.name}`} ref={bringIntoView} color={NOTICES[notice.kind].color} role="status" variant="light" withCloseButton onClose={() => { setNotice(null); }} data-testid="projects-notice">
          <Group gap="xs">
            <Text size="sm" style={{ overflowWrap: "anywhere" }}>{t(NOTICES[notice.kind].words, { name: notice.name, folder: notice.folder === undefined ? undefined : written(notice.folder) })}</Text>
            {notice.kind === "needsPlugin" && (
              <Anchor component={Link} to={AGENTS_PAGE_PATHS.all} size="sm">
                {t("add.toAgents")}
              </Anchor>
            )}
          </Group>
        </Alert>
      )}
      {error !== null && <StateView state={{ kind: "failed", message: error }} />}
      {now.failed && projects.error === null && <StateView state={{ kind: "failed", message: t("now.failed"), onRetry: now.retry }} />}
      <QueryState isPending={projects.isPending} error={projects.error} hasData={projects.data !== undefined} onRetry={() => void projects.refetch()}>
        <Stack gap="xs">
          {projects.data?.projects.length === 0 ? (
            <Stack gap="md">
              <FoundProjects onAdd={addFound} />
              <StateView state={{ kind: "empty", message: t("empty"), action: { label: t("add.open"), onClick: () => { setAdding(true); } } }} />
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
