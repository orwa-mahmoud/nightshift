import { ACTION_KINDS, NO_ARGUMENTS } from "@contracts/catalog";
import { DecisionsPanel } from "@features/decisions/DecisionsPanel";
import { DraftsPanel } from "@features/drafts/DraftsPanel";
import { ProjectCatalogs } from "@features/catalogs/ProjectCatalogs";
import { FindingsPanel } from "@features/findings/FindingsPanel";
import { HealthPanel } from "@features/health/HealthPanel";
import { WithArchiving } from "@features/shifts/use-archiving";
import { HistoryCleanup } from "@features/history/HistoryCleanup";
import { HistoryPanel } from "@features/history/HistoryPanel";
import { readProjectComputerUse } from "@shared/computer-use/project-use";
import { UsagePanel } from "@features/usage/UsagePanel";
import { PlansPanel } from "@features/plans/PlansPanel";
import { useProjectsNow } from "@features/projects/ProjectNow";
import { ArchivePanel } from "@features/shifts/ArchivePanel";
import { ShiftsPanel } from "@features/shifts/ShiftsPanel";
import { Alert, Anchor, Button, Group, Stack, Text } from "@mantine/core";
import { SESSION_PURPOSES, type SessionPurpose } from "@contracts/chat";
import { NAMESPACES } from "@core/constants";
import { useChatPanel } from "@shared/chat/panel";
import { clickCall, useAction, useCatalog } from "@shared/catalog/context";
import { reportError } from "@shared/api/report-error";
import { InPageBar, PageAction, PageHeading } from "@shared/ui/PageActions";
import { FORMER_SHARING_PART, HISTORY_VIEW_PARAM, isHistoryUsageView, isProjectTab, PROJECT_PART_PARAM, PROJECT_TAB_PARAM, PROJECT_TABS, projectComputerPath, projectSetUpPath, projectTabPath, PROJECTS_LIST_PATH, SETTING_PARAM, SETTINGS_PARTS, type ProjectTab } from "@shared/project-tabs";
import { IconAdjustments, IconArchive, IconBooks, IconBug, IconChartBar, IconStethoscope, IconClipboardList, IconGavel, IconHistory, IconListCheck, IconMessagePlus, IconNotes, IconRocket } from "@tabler/icons-react";
import { ViewSwitch } from "@shared/ui/ViewSwitch";
import { Section } from "@shared/ui/Section";
import { NotFound } from "../errors/NotFound";
import { freshPage } from "@shared/ui/fresh-page";
import { QueryState } from "@shared/ui/QueryState";
import { StateView } from "@shared/ui/StateView";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Link, Navigate, useNavigate, useParams } from "react-router";
import { useAddressParams } from "@shared/hooks/use-address-params";
import { PROJECT_STATES } from "@contracts/projects";
import { OlderProject } from "@shared/projects/OlderProject";
import { RecordsFolder } from "@shared/projects/RecordsFolder";
import { RecordsTrouble } from "@shared/projects/RecordsTrouble";
import { ProjectSettingsTab } from "./ProjectSettingsTab";
import { useProjectNames } from "@shared/project-names";
import { projectById, useProjects } from "@shared/projects/use-projects";

const TAB_ICONS: Readonly<Record<ProjectTab, ReactNode>> = {
  shifts: <IconListCheck size={16} />,
  plans: <IconClipboardList size={16} />,
  drafts: <IconNotes size={16} />,
  decisions: <IconGavel size={16} />,
  findings: <IconBug size={16} />,
  archive: <IconArchive size={16} />,
  history: <IconHistory size={16} />,
  usage: <IconChartBar size={16} />,
  catalogs: <IconBooks size={16} />,
  health: <IconStethoscope size={16} />,
  settings: <IconAdjustments size={16} />,
};

/** What a new conversation about a project can be for. */
const PURPOSES = [SESSION_PURPOSES.plan, SESSION_PURPOSES.shift, SESSION_PURPOSES.review] as const;

/** The conversations each part of a project starts from its menu; a part left out starts none. */
const TAB_PURPOSES: Readonly<Partial<Record<ProjectTab, readonly (typeof PURPOSES)[number][]>>> = {
  plans: [SESSION_PURPOSES.plan, SESSION_PURPOSES.shift],
  shifts: [SESSION_PURPOSES.review],
};

/** The conversations the open part of a project starts, as entries of its menu. */
const SessionActions = ({ tab }: Readonly<{ tab: ProjectTab }>) => {
  const { t } = useTranslation(NAMESPACES.chat);
  const catalog = useCatalog();
  return (TAB_PURPOSES[tab] ?? []).map((purpose) => (
    <PageAction
      key={purpose}
      group={t("projectSession.start")}
      label={t(`projectSession.${purpose}`)}
      icon={<IconMessagePlus size={16} />}
      onClick={() => { void catalog.execute(clickCall("project.session", { purpose })).catch((error: unknown) => { reportError(error, "project.session"); }); }}
    />
  ));
};

/** What stands above every part of a project whose settings file cannot be used, but its Health, which says how to put it right. */
const SettingsDamaged = ({ projectId }: Readonly<{ projectId: string }>) => {
  const { t } = useTranslation(NAMESPACES.projects);
  const now = useProjectsNow().of(projectId);
  if (!now?.settingsDamaged) return null;
  return (
    <Alert color="orange" variant="light" data-testid="settings-damaged">
      <Group gap="xs">
        <Text size="sm">{t("damaged")}</Text>
        <Anchor component={Link} to={projectTabPath(projectId, "health")} size="sm">
          {t("damagedGo")}
        </Anchor>
      </Group>
    </Alert>
  );
};

/** A project's usage, which follows what its shifts use of the computer for as long as one is running. */
const ProjectUsage = ({ projectId }: Readonly<{ projectId: string }>) => {
  const now = useProjectsNow().of(projectId);
  return <UsagePanel projectId={projectId} running={now !== undefined && now.running.length > 0} />;
};

/** One project: its shifts, plans, drafts, decisions, open findings, archive, history, usage, what it keeps of the catalogs, health and settings, one view at a time. */
const OpenProject = () => {
  const { t } = useTranslation();
  const { projectId = "" } = useParams();
  const navigate = useNavigate();
  const [search, setSearch] = useAddressParams();
  const requested = search.get(PROJECT_TAB_PARAM);
  const tab: ProjectTab = isProjectTab(requested) ? requested : "shifts";
  const projects = useProjects();
  const project = projectById(projects.data, projectId);
  const names = useProjectNames();
  const name = project === undefined ? "" : (names.get(project.id) ?? project.name);
  // A project added a moment ago is on the list only once it is read again.
  const isLookedFor = project === undefined && projects.isFetching;
  const show = (next: ProjectTab) => {
    setSearch(
      (current) => {
        const updated = new URLSearchParams(current);
        updated.set(PROJECT_TAB_PARAM, next);
        updated.delete(SETTING_PARAM);
        return updated;
      },
      { replace: true },
    );
  };
  const now = useProjectsNow().of(projectId);
  /** The parts that say how many in them wait for the person. */
  const openIn: Readonly<Partial<Record<ProjectTab, number>>> = { decisions: now?.openDecisions.total ?? 0, findings: now?.openFindings.total ?? 0 };
  const { t: tHealth } = useTranslation(NAMESPACES.health);
  const { t: tProjects } = useTranslation(NAMESPACES.projects);
  const panel = useChatPanel();

  useAction(
    () => ({
      descriptor: {
        key: "project.session",
        kind: ACTION_KINDS.navigate,
        description: "Open a new session about the open project in the panel: to plan work, run a plan, or review a finished shift.",
        arguments: {
          type: "object",
          properties: { purpose: { type: "string", enum: [...PURPOSES], description: "What the session is for." } },
          required: ["purpose"],
          additionalProperties: false,
        },
      },
      isAvailable: () => project !== undefined,
      run: (args) => { panel.open({ sessionId: null, purpose: args.purpose as SessionPurpose, projectId }); },
    }),
    [projectId, project !== undefined, panel.open],
  );

  useAction(
    () => ({
      descriptor: {
        key: "project.tab",
        kind: ACTION_KINDS.navigate,
        description: "Show one part of the open project: its shifts (those not filed yet), plans, drafts, decisions, open findings, archive of filed shifts, history (summaries and the decisions still in force), usage (time, tokens, models and computer use), catalogs (what it keeps for itself of them), health or settings.",
        arguments: {
          type: "object",
          properties: { tab: { type: "string", enum: [...PROJECT_TABS], description: "The part to show." } },
          required: ["tab"],
          additionalProperties: false,
        },
      },
      run: (args) => { show(args.tab as ProjectTab); },
    }),
    [setSearch],
  );

  const ready = project?.state === PROJECT_STATES.ready;
  useAction(
    () => ({
      descriptor: {
        key: "project.computer-use",
        kind: ACTION_KINDS.navigate,
        description: "Show what the open project uses of the computer: its running shifts together now, the disk of all its shifts, and each shift's highest figures. Memory and disk are in bytes, processor is cores in use, times are in epoch milliseconds. A figure that could not be read is null.",
        arguments: NO_ARGUMENTS,
      },
      isAvailable: () => ready,
      run: async () => {
        const use = await readProjectComputerUse(projectId);
        if (use === null) throw new Error("this core does not tell what a project uses of the computer; update Nightshift");
        await navigate(projectComputerPath(projectId));
        return use;
      },
    }),
    [ready, projectId, navigate],
  );

  const heading = project !== undefined && (
    <PageHeading
      name={name}
      trail={[{ label: t("nav.projects"), to: PROJECTS_LIST_PATH }]}
      info={<span dir="ltr" style={{ fontFamily: "var(--mantine-font-family-monospace)" }}>{project.path}</span>}
    />
  );
  if (project?.state === PROJECT_STATES.older) {
    return (
      <Stack gap="lg">
        {heading}
        <Section>
          <OlderProject project={project} />
        </Section>
      </Stack>
    );
  }
  if (project?.state === PROJECT_STATES.recordsGone || project?.state === PROJECT_STATES.linkWaits) {
    return (
      <Stack gap="lg">
        {heading}
        <Section>
          <RecordsTrouble project={project} />
        </Section>
      </Stack>
    );
  }
  if (project?.state === PROJECT_STATES.notSetUp) {
    return (
      <Stack gap="lg">
        {heading}
        <div data-testid="project-not-set-up">
          <StateView state={{ kind: "empty", icon: IconRocket, title: tHealth("notSetUpTitle"), message: tHealth("notSetUp"), action: { label: tHealth("setUp"), to: projectSetUpPath(projectId) } }} />
        </div>
      </Stack>
    );
  }
  if (project?.state === PROJECT_STATES.missing) {
    return (
      <Stack gap="lg">
        {heading}
        <Stack gap="sm" align="center" data-testid="project-gone">
          <StateView state={{ kind: "empty", message: tProjects("gone", { path: project.path }) }} />
          <Button component={Link} to={PROJECTS_LIST_PATH}>
            {tProjects("goneGo")}
          </Button>
        </Stack>
      </Stack>
    );
  }
  // A saved link to what the project shares, once a part of Health, opens it in Settings.
  if (requested === "health" && search.get(PROJECT_PART_PARAM) === FORMER_SHARING_PART) {
    return <Navigate to={{ search: `?${new URLSearchParams({ [PROJECT_TAB_PARAM]: "settings", [PROJECT_PART_PARAM]: SETTINGS_PARTS.team }).toString()}` }} replace />;
  }
  // A saved link that opened a usage view on History opens that view on Usage.
  if (requested === "history" && isHistoryUsageView(search.get(HISTORY_VIEW_PARAM))) {
    const next = new URLSearchParams(search);
    next.set(PROJECT_TAB_PARAM, "usage");
    return <Navigate to={{ search: `?${next.toString()}` }} replace />;
  }
  return (
    <QueryState isPending={projects.isPending || isLookedFor} error={projects.error} hasData={projects.data !== undefined && !isLookedFor} onRetry={() => void projects.refetch()}>
      {project === undefined ? (
        <NotFound message={t("project.missing")} />
      ) : (
        <Stack gap="lg">
          {heading}
          <InPageBar slot="sections">
            <ViewSwitch inBar label={name} value={tab} onChange={show} options={PROJECT_TABS.map((value) => ({ value, label: t(`project.tabs.${value}`), icon: TAB_ICONS[value], open: openIn[value] }))} />
          </InPageBar>
          <SessionActions tab={tab} />
          {tab !== "health" && <SettingsDamaged projectId={projectId} />}
          {tab === "shifts" && <ShiftsPanel projectId={projectId} />}
          {tab === "plans" && <PlansPanel projectId={projectId} />}
          {tab === "drafts" && <DraftsPanel projectId={projectId} />}
          {tab === "decisions" && <DecisionsPanel projectId={projectId} />}
          {tab === "findings" && <FindingsPanel projectId={projectId} />}
          {tab === "archive" && (
            <>
              <ArchivePanel projectId={projectId} />
              <HistoryCleanup projectId={projectId} />
            </>
          )}
          {tab === "history" && <HistoryPanel projectId={projectId} />}
          {tab === "usage" && <ProjectUsage projectId={projectId} />}
          {tab === "catalogs" && <ProjectCatalogs projectId={projectId} />}
          {tab === "health" && <HealthPanel projectId={projectId} withArchiving={WithArchiving} />}
          {tab === "settings" && <ProjectSettingsTab projectId={projectId} opensAt={search.get(SETTING_PARAM)} />}
        </Stack>
      )}
    </QueryState>
  );
};

const FreshProject = freshPage(OpenProject);

/** One project's page, with the dialog that changes where it keeps its records. */
export const ProjectPage = () => <RecordsFolder><FreshProject /></RecordsFolder>;
